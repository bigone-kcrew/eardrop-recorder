//! Offline transcription via the optional CrispASR executable.
use crate::device::Device;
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
    let temp = builder
        .tempdir()
        .map_err(|_| "전사 임시 폴더를 만들지 못했습니다.")?;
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
    whisper: bool,
    device: Device,
    cancel: &AtomicBool,
) -> Result<Vec<Segment>, &'static str> {
    let engine = engine
        .canonicalize()
        .map_err(|_| "CrispASR 실행 파일을 설치해 주세요.")?;
    let model = model
        .canonicalize()
        .map_err(|_| "전사 모델 파일을 확인해 주세요.")?;
    let temp = temp
        .canonicalize()
        .map_err(|_| "전사 임시 폴더를 확인해 주세요.")?;
    if device.gpu().is_some() {
        let probe = probe_engine(&engine, &temp, &["--diagnostics"], cancel)?;
        if !device.in_crisp_diagnostics(&probe) {
            return Err("CrispASR에서 선택한 GPU를 찾지 못했습니다. 엔진과 드라이버를 확인하거나 CPU로 다시 시도하세요.");
        }
    }
    let mut command = engine_command(&engine, &temp);
    if whisper {
        command.args(["--backend", "whisper"]);
    } else {
        command.args(["--backend", "cohere_v2"]);
    }
    if let Some((backend, index)) = device.gpu() {
        command.args(["--gpu-backend", backend, "--device", &index.to_string()]);
        command.stderr(Stdio::from(
            std::fs::File::create(temp.join("backend.log"))
                .map_err(|_| "엔진 진단 파일을 만들지 못했습니다.")?,
        ));
    } else {
        command.arg("-ng");
    }
    command
        .args(["-l", language, "-t", "4", "-m"])
        .arg(model)
        .args(["-f", "audio.wav", "-of", "result"])
        .args(if use_words && !whisper {
            &["-ojf", "--require-word-timestamps"][..]
        } else {
            &["-oj"][..]
        });
    let mut child = command
        .spawn()
        .map_err(|_| "CrispASR를 실행하지 못했습니다.")?;
    wait_engine(&mut child, Duration::from_secs(3600), cancel)?;
    if device.gpu().is_some() {
        let diagnostics = read_result(&temp.join("backend.log"))?;
        let diagnostics = String::from_utf8_lossy(&diagnostics);
        if !backend_confirmed(&diagnostics, device, whisper) {
            return Err("전사 엔진이 선택한 GPU에서 실행됐는지 확인하지 못했습니다. GPU 설정을 확인하거나 CPU로 다시 시도하세요.");
        }
    }
    let bytes = read_result(&temp.join("result.json"))?;
    parse_transcription(&bytes, use_words && !whisper)
        .map_err(|_| "전사 엔진의 결과 형식이 올바르지 않습니다.")
}

fn backend_confirmed(diagnostics: &str, device: Device, whisper: bool) -> bool {
    if whisper && diagnostics.lines().any(|line| line.starts_with("whisper_backend_init_gpu: failed to initialize ")) {
        return false;
    }
    diagnostics.lines().any(|line| {
        let name = if whisper {
            line.strip_prefix("whisper_backend_init_gpu: using ")
                .and_then(|rest| rest.strip_suffix(" backend"))
        } else {
            line.strip_prefix("cohere_v2: encoder ")
                .and_then(|rest| rest.rsplit_once(", backend ").map(|(_, name)| name))
        };
        name.is_some_and(|name| device.matches_backend_name(name))
    })
}

fn engine_command(engine: &Path, temp: &Path) -> Command {
    let mut command = Command::new(engine);
    command
        .env_clear()
        .current_dir(temp)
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
    command
}

fn wait_engine(
    child: &mut std::process::Child,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<(), &'static str> {
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("엔진 실행이 취소되었거나 제한 시간을 넘었습니다.");
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                return Err("엔진 실행에 실패했습니다. 모델과 엔진 및 장치 설정을 확인해 주세요.")
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("엔진 실행 상태를 확인하지 못했습니다.");
            }
        }
    }
}

fn read_result(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_RESULT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "엔진 결과를 읽지 못했습니다.")?;
    if bytes.len() > MAX_RESULT {
        return Err("엔진 결과가 너무 큽니다.");
    }
    Ok(bytes)
}

pub(crate) fn probe_engine(
    engine: &Path,
    temp: &Path,
    args: &[&str],
    cancel: &AtomicBool,
) -> Result<String, &'static str> {
    let engine = engine
        .canonicalize()
        .map_err(|_| "GPU 실행 엔진을 찾지 못했습니다.")?;
    let path = temp.join("diagnostics.txt");
    let out = std::fs::File::create(&path).map_err(|_| "엔진 진단 파일을 만들지 못했습니다.")?;
    let mut child = engine_command(&engine, temp)
        .args(args)
        .stdout(Stdio::from(out))
        .spawn()
        .map_err(|_| "GPU 장치 진단을 실행하지 못했습니다.")?;
    wait_engine(&mut child, Duration::from_secs(15), cancel)?;
    String::from_utf8(read_result(&path)?).map_err(|_| "GPU 장치 진단을 읽지 못했습니다.")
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
    fn verifies_actual_backend_instead_of_diagnostics_or_cpu_fallback() {
        assert!(backend_confirmed(
            "cohere_v2: encoder 24 x d=768, backend CUDA0",
            Device::Cuda(0),
            false
        ));
        assert!(!backend_confirmed(
            "cohere_v2: encoder 24 x d=768, backend CPU",
            Device::Cuda(0),
            false
        ));
        assert!(backend_confirmed(
            "whisper_backend_init_gpu: using Vulkan1 backend",
            Device::Vulkan(1),
            true
        ));
        assert!(!backend_confirmed(
            "whisper_backend_init_gpu: using Vulkan0 backend",
            Device::Vulkan(1),
            true
        ));
    }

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
