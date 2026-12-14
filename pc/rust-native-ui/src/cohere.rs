//! Offline Cohere GGUF transcription via the optional CrispASR executable.
use eardrop_compat::{
    audio::{decode_file_bounded, DecodeLimits},
    merge::Segment,
};
use serde::Deserialize;
use std::{
    io::{BufWriter, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tempfile::TempDir;

const MAX_RESULT: usize = 8 * 1024 * 1024;

/// Both local engines receive the same 16 kHz mono audio, including for M4A input.
pub(crate) fn prepare_audio(
    input: &Path,
    limits: DecodeLimits,
    cancel: &AtomicBool,
) -> Result<TempDir, &'static str> {
    let audio = decode_file_bounded(input, limits, cancel)
        .map_err(|_| "음성 파일을 읽지 못했습니다. 파일 형식과 길이를 확인해 주세요.")?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let temp = builder.tempdir().map_err(|_| "전사 임시 폴더를 만들지 못했습니다.")?;
    let write = || -> std::io::Result<()> {
        let mut file = BufWriter::new(std::fs::File::create(temp.path().join("audio.wav"))?);
        let bytes = audio.samples.len() as u32 * 2;
        file.write_all(b"RIFF")?;
        file.write_all(&(36 + bytes).to_le_bytes())?;
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
        file.write_all(&audio.sample_rate.to_le_bytes())?;
        file.write_all(&(audio.sample_rate * 2).to_le_bytes())?;
        file.write_all(b"\x02\0\x10\0data")?;
        file.write_all(&bytes.to_le_bytes())?;
        for chunk in audio.samples.chunks(4096) {
            if cancel.load(Ordering::Relaxed) {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            for &sample in chunk {
                let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
                file.write_all(&pcm.to_le_bytes())?;
            }
        }
        file.flush()
    };
    write().map_err(|_| "전사 임시 WAV를 준비하지 못했습니다.")?;
    Ok(temp)
}

pub(crate) fn transcribe(
    engine: &Path,
    model: &Path,
    temp: &Path,
    language: &str,
    use_words: bool,
    cancel: &AtomicBool,
) -> Result<Vec<Segment>, &'static str> {
    let engine = engine
        .canonicalize()
        .map_err(|_| "CrispASR 실행 파일을 설치해 주세요.")?;
    let model = model
        .canonicalize()
        .map_err(|_| "Cohere 모델 파일을 확인해 주세요.")?;
    let temp = temp
        .canonicalize()
        .map_err(|_| "전사 임시 폴더를 확인해 주세요.")?;
    let mut command = Command::new(engine);
    command
        .env_clear()
        .current_dir(&temp)
        .args([
            "--backend",
            "cohere_v2",
            "-ng",
            "-l",
            language,
            "-t",
            "4",
            "-m",
        ])
        .arg(model)
        .args(["-f", "audio.wav", "-of", "result"])
        .args(if use_words {
            &["-ojf", "--require-word-timestamps"][..]
        } else {
            &["-oj"][..]
        })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
    }
    let mut child = command
        .spawn()
        .map_err(|_| "CrispASR를 실행하지 못했습니다.")?;
    let deadline = Instant::now() + Duration::from_secs(3600);
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cohere 전사가 취소되었거나 제한 시간을 넘었습니다.");
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => {
                return Err("Cohere 전사에 실패했습니다. 엔진 버전과 모델을 확인해 주세요.")
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("CrispASR 실행 상태를 확인하지 못했습니다.");
            }
        }
    }
    let mut bytes = Vec::new();
    std::fs::File::open(temp.join("result.json"))
        .and_then(|f| f.take(MAX_RESULT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cohere 전사 결과를 읽지 못했습니다.")?;
    parse_transcription(&bytes, use_words)
        .map_err(|_| "Cohere 전사 결과의 형식이 올바르지 않습니다.")
}

#[derive(Deserialize)]
struct TimedText {
    text: String,
    offsets: Offsets,
    #[serde(default)]
    words: Vec<TimedText>,
}

#[derive(Deserialize)]
struct Offsets {
    from: u64,
    to: u64,
}

#[derive(Deserialize)]
struct Output {
    transcription: Vec<TimedText>,
}

fn parse_transcription(bytes: &[u8], use_words: bool) -> Result<Vec<Segment>, ()> {
    if bytes.len() > MAX_RESULT {
        return Err(());
    }
    let output: Output = serde_json::from_slice(bytes).map_err(|_| ())?;
    let mut segments = Vec::new();
    let convert = |timed: TimedText| -> Result<Segment, ()> {
        if timed.offsets.to < timed.offsets.from {
            return Err(());
        }
        Ok(Segment {
            start: timed.offsets.from as f64 / 1000.0,
            end: timed.offsets.to as f64 / 1000.0,
            text: timed.text.trim().to_owned(),
        })
    };
    for entry in output.transcription {
        if entry.text.trim().is_empty() {
            continue;
        }
        if use_words {
            if entry.words.is_empty() {
                return Err(());
            }
            for word in entry.words {
                let segment = convert(word)?;
                if !segment.text.is_empty() {
                    segments.push(segment);
                }
            }
        } else {
            segments.push(convert(entry)?);
        }
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_words_for_speaker_matching_and_segment_text_for_plain_transcription() {
        let json = br#"{"transcription":[{"offsets":{"from":0,"to":2000},"text":"Hello world!","words":[{"offsets":{"from":80,"to":800},"text":"Hello"},{"offsets":{"from":1040,"to":1920},"text":"world!"}]}]}"#;
        let plain = parse_transcription(json, false).unwrap();
        assert_eq!(plain[0].text, "Hello world!");
        let words = parse_transcription(json, true).unwrap();
        assert_eq!(words.len(), 2);
        assert_eq!((words[1].start, words[1].end), (1.04, 1.92));
        assert_eq!(words[1].text, "world!");
        assert!(parse_transcription(br#"{"transcription":[{"text":"Hello"}]}"#, true).is_err());
        assert!(
            parse_transcription(br#"{"transcription":[{"text":"Hello","words":[]}]}"#, true)
                .is_err()
        );
    }
}
