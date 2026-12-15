//! Shared client for the recorder's explicitly enabled USB settings session.
use serde_json::{json, Value};
use std::{io::Write, path::Path, time::{SystemTime, UNIX_EPOCH}};

pub fn apply(port: &str, synchronize: bool, settings: Option<Value>) -> Result<bool, String> {
    if !synchronize && settings.is_none() { return Err("보낼 설정을 선택하세요.".into()); }
    let clock = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| "PC 시각을 확인하세요.")?;
    let id = clock.subsec_micros();
    let frame = format!("EAR1 {}\n", json!({
        "id": id, "time": synchronize.then_some(clock.as_secs()), "settings": settings
    }));
    if frame.len() > 8192 { return Err("보낼 설정이 너무 큽니다.".into()); }
    let received = exchange(port, &frame, id)?;
    let response: Value = serde_json::from_str(&received).map_err(|_| "기기 응답 형식이 올바르지 않습니다.")?;
    if response["id"].as_u64() != Some(u64::from(id)) || response["ok"] != true {
        return Err(response["error"].as_str().unwrap_or("기기가 설정을 적용하지 못했습니다.").into());
    }
    Ok(response["restart"] == true)
}

#[cfg(windows)]
fn exchange(port: &str, frame: &str, id: u32) -> Result<String, String> {
    use std::{os::windows::process::CommandExt, process::{Command, Stdio}};
    if !port.strip_prefix("COM").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return Err("COM 포트를 선택하세요.".into());
    }
    let system = std::env::var_os("SystemRoot").ok_or("Windows 시스템 경로를 찾지 못했습니다.")?;
    let script = r#"
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding=[Text.Encoding]::UTF8
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$port = [System.IO.Ports.SerialPort]::new($env:EARDROP_SETUP_PORT,115200)
$port.Encoding=[Text.Encoding]::UTF8
$port.ReadTimeout=500
$port.WriteTimeout=2500
$port.DtrEnable=$false
$port.RtsEnable=$false
try {
  try { $port.Open() } catch { exit 10 }
  try {
    $port.DiscardInBuffer()
    $port.Write("`n" + [Console]::ReadLine() + "`n")
  } catch { exit 11 }
  $limit=[DateTime]::UtcNow.AddSeconds(7)
  while ([DateTime]::UtcNow -lt $limit) {
    try { $line=$port.ReadLine() } catch [TimeoutException] { continue }
    if ($line.StartsWith('EAR1 ')) {
      $reply=$line.Substring(5)
      try { $parsed = $reply | ConvertFrom-Json } catch { continue }
      if ($parsed.id -eq [uint32]$env:EARDROP_SETUP_ID) { [Console]::WriteLine($reply); exit 0 }
    }
  }
  exit 12
} finally { $port.Dispose() }
"#;
    let mut child = Command::new(Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("EARDROP_SETUP_PORT", port).env("EARDROP_SETUP_ID", id.to_string())
        .creation_flags(0x08000000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_| "USB 설정을 시작할 수 없습니다.")?;
    let sent = child.stdin.take().ok_or("USB 입력을 열지 못했습니다.")?.write_all(frame.as_bytes());
    let output = child.wait_with_output().map_err(|_| "USB 설정을 마치지 못했습니다.")?;
    match output.status.code() {
        Some(10) => return Err(format!("{port} 포트를 열지 못했습니다. ESPHome Web이나 시리얼 모니터를 끄고, 녹음기를 뽑았다 연결해 포트 번호를 확인하세요.")),
        Some(11) => return Err(format!("{port} 포트는 열렸지만 기기로 설정을 보내지 못했습니다.")),
        Some(12) => return Err(no_reply()),
        Some(0) if sent.is_ok() && !output.stdout.is_empty() => {}
        _ => return Err("Windows USB 통신을 시작하지 못했습니다.".into()),
    }
    String::from_utf8(output.stdout).map_err(|_| "기기 응답을 읽지 못했습니다.".into())
}

#[cfg(target_os = "linux")]
fn exchange(port: &str, frame: &str, id: u32) -> Result<String, String> {
    use std::{fs::OpenOptions, io::Read, process::Command, time::{Duration, Instant}};
    let path = Path::new(port);
    if !path.starts_with("/dev") { return Err("/dev/ttyACM0 같은 기기 포트를 지정하세요.".into()); }
    let configured = Command::new("stty").args(["-F", port, "115200", "raw", "-echo", "-hupcl", "min", "0", "time", "2"])
        .output().map_err(|_| "stty 실행 또는 USB 포트 접근에 실패했습니다.")?;
    if !configured.status.success() { return Err("USB 포트 설정에 실패했습니다. 포트와 접근 권한을 확인하세요.".into()); }
    let mut serial = OpenOptions::new().read(true).write(true).open(path).map_err(|_| "USB 포트를 열지 못했습니다.")?;
    serial.write_all(b"\n").and_then(|_| serial.write_all(frame.as_bytes())).map_err(|_| "기기에 설정을 보내지 못했습니다.")?;
    let start = Instant::now();
    let mut line = Vec::new();
    let mut buffer = [0; 128];
    while start.elapsed() < Duration::from_secs(8) {
        let count = serial.read(&mut buffer).map_err(|_| no_reply())?;
        for &byte in &buffer[..count] {
            if byte == b'\n' {
                if let Some(reply) = line.strip_prefix(b"EAR1 ").and_then(|b| std::str::from_utf8(b).ok()) {
                    if serde_json::from_str::<Value>(reply).ok().and_then(|r| r["id"].as_u64()) == Some(u64::from(id)) {
                        return Ok(reply.to_owned());
                    }
                }
                line.clear();
            } else if line.len() < 4096 { line.push(byte); }
        }
    }
    Err(no_reply())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn exchange(_: &str, _: &str, _: u32) -> Result<String, String> {
    Err("USB 기기 관리는 Windows와 Linux에서 지원합니다.".into())
}

fn no_reply() -> String {
    "USB 포트를 열고 설정을 보냈으나 기기 응답을 받지 못했습니다. 녹음기 화면에 “설정 모드”가 표시되는지 확인하고 60초 안에 적용하세요.".into()
}
