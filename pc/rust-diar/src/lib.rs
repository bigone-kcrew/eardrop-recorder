//! Experimental local NeMo-Speech.cpp CPU wrapper. Not connected to the PC app.
//! The caller explicitly provides a trusted executable, GGUF model and WAV.
use serde_json::Value;
use std::{
    fmt,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
const MAX_JSON: usize = 8 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub struct Turn {
    pub start: f64,
    pub end: f64,
    pub speaker: u8,
}
#[derive(Debug, PartialEq, Eq)]
pub struct DiarError(&'static str);
impl fmt::Display for DiarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for DiarError {}

/// Parse NeMo JSON without returning its source path; speaker IDs become 0-based.
pub fn parse_output(bytes: &[u8]) -> Result<Vec<Turn>, DiarError> {
    if bytes.len() > MAX_JSON {
        return Err(DiarError("화자 구분 결과가 너무 큽니다."));
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| DiarError("화자 구분 결과를 읽지 못했습니다."))?;
    let items = value
        .get("segments")
        .and_then(Value::as_array)
        .ok_or(DiarError("화자 구분 결과 형식이 올바르지 않습니다."))?;
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let start = item
            .get("start")
            .and_then(Value::as_f64)
            .ok_or(DiarError("화자 구간 시각이 올바르지 않습니다."))?;
        let end = item
            .get("end")
            .and_then(Value::as_f64)
            .ok_or(DiarError("화자 구간 시각이 올바르지 않습니다."))?;
        let speaker = item
            .get("speaker")
            .and_then(Value::as_u64)
            .filter(|s| (1..=8).contains(s))
            .ok_or(DiarError("화자 번호가 올바르지 않습니다."))?;
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
            return Err(DiarError("화자 구간 시각이 올바르지 않습니다."));
        }
        result.push(Turn {
            start,
            end,
            speaker: (speaker - 1) as u8,
        });
    }
    Ok(result)
}
fn regular(path: &Path, message: &'static str) -> Result<std::path::PathBuf, DiarError> {
    let resolved = path.canonicalize().map_err(|_| DiarError(message))?;
    if !resolved.is_file() {
        return Err(DiarError(message));
    }
    Ok(resolved)
}
fn run_process(
    mut command: Command,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, DiarError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(DiarError("화자 구분이 취소되었습니다."));
    }
    if timeout.is_zero() {
        return Err(DiarError("화자 구분 제한 시간이 초과되었습니다."));
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| DiarError("화자 구분 프로그램을 시작하지 못했습니다."))?;
    let stdout = child
        .stdout
        .take()
        .ok_or(DiarError("화자 구분 결과를 읽지 못했습니다."))?;
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut result = Vec::new();
        let outcome = stdout
            .take(MAX_JSON as u64 + 1)
            .read_to_end(&mut result)
            .map(|_| result);
        let _ = sender.send(outcome);
    });
    let start = Instant::now();
    let mut status = None;
    let mut output = None;
    loop {
        if cancel.load(Ordering::Relaxed) || start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancel.load(Ordering::Relaxed) {
                DiarError("화자 구분이 취소되었습니다.")
            } else {
                DiarError("화자 구분 제한 시간이 초과되었습니다.")
            });
        }
        if output.is_none() {
            match receiver.try_recv() {
                Ok(Ok(bytes)) if bytes.len() > MAX_JSON => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DiarError("화자 구분 결과가 너무 큽니다."));
                }
                Ok(Ok(bytes)) => output = Some(bytes),
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DiarError("화자 구분 결과를 읽지 못했습니다."));
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if status.is_none() {
            status = match child.try_wait() {
                Ok(value) => value,
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DiarError("화자 구분 프로그램 상태를 확인하지 못했습니다."));
                }
            };
        }
        if let Some(exit) = status {
            if let Some(bytes) = output.take() {
                if !exit.success() {
                    return Err(DiarError("화자 구분 프로그램이 실패했습니다."));
                }
                return Ok(bytes);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Run a trusted local executable with an existing GGUF and WAV, never via a shell.
/// Captured output is limited and never logged. Use `diarize_controlled` for cancellation.
pub fn diarize(engine: &Path, model: &Path, wav: &Path) -> Result<Vec<Turn>, DiarError> {
    diarize_controlled(
        engine,
        model,
        wav,
        Duration::from_secs(3600),
        &AtomicBool::new(false),
    )
}
pub fn diarize_controlled(
    engine: &Path,
    model: &Path,
    wav: &Path,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Vec<Turn>, DiarError> {
    diarize_on_device(engine, model, wav, "cpu", timeout, cancel)
}

pub fn diarize_on_device(
    engine: &Path,
    model: &Path,
    wav: &Path,
    device: &str,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Vec<Turn>, DiarError> {
    let engine = regular(engine, "화자 구분 실행 파일을 찾지 못했습니다.")?;
    let model = regular(model, "화자 구분 GGUF 모델을 찾지 못했습니다.")?;
    let wav = regular(wav, "음성 파일을 찾지 못했습니다.")?;
    let working_dir = engine
        .parent()
        .ok_or(DiarError("화자 구분 실행 경로가 올바르지 않습니다."))?
        .to_owned();
    let mut command = Command::new(engine);
    command.env_clear().current_dir(working_dir);
    // Windows loader/runtime needs SystemRoot, but no API keys or proxy values.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
    }
    command
        .arg("diarize")
        .arg(wav)
        .arg("--model")
        .arg(model)
        .args(["--device", device, "--format", "json"])
        .env("NO_COLOR", "1");
    let output = run_process(command, timeout, cancel)?;
    parse_output(&output)
}

/// Run sherpa-onnx's pinned CPU CLI and parse its timestamped speaker rows.
pub fn sherpa_diarize(
    engine: &Path,
    segmentation: &Path,
    embedding: &Path,
    wav: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<Turn>, DiarError> {
    let engine = regular(engine, "sherpa-onnx 실행 파일을 찾지 못했습니다.")?;
    let segmentation = regular(segmentation, "sherpa-onnx 구간 모델을 찾지 못했습니다.")?;
    let embedding = regular(embedding, "sherpa-onnx 화자 모델을 찾지 못했습니다.")?;
    let wav = regular(wav, "음성 파일을 찾지 못했습니다.")?;
    let mut command = Command::new(&engine);
    command.env_clear().current_dir(
        engine
            .parent()
            .ok_or(DiarError("sherpa-onnx 실행 경로가 올바르지 않습니다."))?,
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
    }
    command.args([
        "--segmentation.provider=cpu",
        "--embedding.provider=cpu",
        "--segmentation.num-threads=4",
        "--embedding.num-threads=4",
    ]);
    for (prefix, path) in [
        ("--segmentation.pyannote-model=", segmentation),
        ("--embedding.model=", embedding),
    ] {
        let mut argument = std::ffi::OsString::from(prefix);
        argument.push(path);
        command.arg(argument);
    }
    command.arg(wav);
    parse_sherpa_output(&run_process(command, Duration::from_secs(3600), cancel)?)
}

fn parse_sherpa_output(bytes: &[u8]) -> Result<Vec<Turn>, DiarError> {
    let error = DiarError("sherpa-onnx 화자 구간을 읽지 못했습니다.");
    let text = std::str::from_utf8(bytes)
        .map_err(|_| DiarError("sherpa-onnx 출력 인코딩을 읽지 못했습니다."))?;
    let mut lines = text.lines().skip_while(|line| line.trim() != "Started");
    lines
        .next()
        .ok_or(DiarError("sherpa-onnx 출력에 시작 표시가 없습니다."))?;
    let mut turns = Vec::new();
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let start: f64 = fields
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| DiarError(error.0))?;
        let separator = fields.next();
        let end: f64 = fields
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| DiarError(error.0))?;
        let speaker = fields
            .next()
            .and_then(|v| v.strip_prefix("speaker_"))
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| DiarError(error.0))?;
        if separator != Some("--")
            || !start.is_finite()
            || !end.is_finite()
            || start < 0.0
            || end <= start
        {
            return Err(error);
        }
        turns.push(Turn {
            start,
            end,
            speaker,
        });
    }
    Ok(turns)
}

#[cfg(test)]
#[test]
fn sherpa_parser_accepts_speaker_ids_above_nemotron_limit() {
    let turns = parse_sherpa_output(
        b"config
Started
0.100 -- 2.500 speaker_11
",
    )
    .unwrap();
    assert_eq!(
        turns[0],
        Turn {
            start: 0.1,
            end: 2.5,
            speaker: 11
        }
    );
    assert!(parse_sherpa_output(
        b"Started
NaN -- 2.500 speaker_11
"
    )
    .is_err());
}

#[cfg(test)]
mod process_tests {
    use super::*;
    use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

    #[test]
    fn subprocess_fixture() {
        match std::env::var("EARDROP_DIAR_TEST_CHILD").as_deref() {
            Ok("slow") => std::thread::sleep(Duration::from_secs(8)),
            Ok("large") => {
                let mut out = std::io::stdout().lock();
                let block = vec![b'x'; 65536];
                for _ in 0..130 {
                    if out.write_all(&block).is_err() {
                        break;
                    }
                }
            }
            _ => (),
        }
    }
    fn child(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "process_tests::subprocess_fixture",
                "--nocapture",
            ])
            .env("EARDROP_DIAR_TEST_CHILD", mode);
        command
    }
    #[test]
    fn child_is_terminated_on_timeout_or_cancellation() {
        let cancel = AtomicBool::new(false);
        let error = run_process(child("slow"), Duration::from_millis(30), &cancel)
            .unwrap_err()
            .to_string();
        assert!(error.contains("시간"));
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let error = run_process(child("slow"), Duration::from_secs(2), &cancel)
            .unwrap_err()
            .to_string();
        assert!(error.contains("취소"));
    }
    #[test]
    fn running_child_is_terminated_when_cancelled() {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let copy = cancel.clone();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            copy.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let error = run_process(child("slow"), Duration::from_secs(6), &cancel)
            .unwrap_err()
            .to_string();
        worker.join().unwrap();
        assert!(error.contains("취소"));
        assert!(started.elapsed() < Duration::from_secs(4));
    }
    #[test]
    fn child_output_is_bounded() {
        let cancel = AtomicBool::new(false);
        let error = run_process(child("large"), Duration::from_secs(10), &cancel)
            .unwrap_err()
            .to_string();
        assert!(error.contains("너무 큽니다"));
    }
}
