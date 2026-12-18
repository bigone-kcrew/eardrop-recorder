use serde::Serialize;
use std::{
    io::Write,
    net::SocketAddrV4,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
};
use tauri::State;

#[derive(Default)]
pub struct WifiReceiver(Mutex<Option<Child>>);

impl Drop for WifiReceiver {
    fn drop(&mut self) {
        if let Ok(child) = self.0.get_mut() {
            if let Some(mut child) = child.take() {
                drop(child.stdin.take());
                let _ = child.wait();
            }
        }
    }
}

#[derive(Serialize)]
pub struct Status {
    running: bool,
    error: Option<String>,
}

fn tool() -> Result<Command, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let base = exe.parent().ok_or("앱 폴더를 찾을 수 없습니다.")?;
    let path = base.join("지원").join("pc").join(if cfg!(windows) { "eardrop-receive.exe" } else { "eardrop-receive" });
    if !path.is_file() { return Err("통합 키트의 지원/pc 폴더에 Wi-Fi 수신기가 필요합니다.".into()); }
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    Ok(command)
}

fn binding(address: &str) -> Result<SocketAddrV4, String> {
    address.parse::<SocketAddrV4>().ok().filter(|a| a.port() >= 1024
        && (a.ip().is_private() || a.ip().is_link_local()))
        .ok_or_else(|| "PC의 내부망 IPv4 주소와 포트를 입력하세요. 예: 192.168.1.20:8766".into())
}

#[tauri::command]
pub async fn initialize_wifi_receiver(address: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let address = binding(&address)?;
        let root = super::locations::load()?.recordings;
        if root.try_exists().map_err(|e| e.to_string())? { return Err("초기화에는 아직 존재하지 않는 전용 수신 폴더가 필요합니다.".into()); }
        let result = tool()?.arg("init").arg(root).arg(address.ip().to_string()).output().map_err(|e| e.to_string())?;
        if !result.status.success() { return Err("수신 폴더를 초기화하지 못했습니다. 경로와 쓰기 권한을 확인하세요.".into()); }
        Ok(())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_wifi_pairing(address: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let address = binding(&address)?;
        let root = super::locations::load()?.recordings;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
        let file: PathBuf = root.join(format!("pair-{stamp}.json"));
        let result = tool()?.arg("pair").arg(&root).arg(&file).output().map_err(|e| e.to_string())?;
        if !result.status.success() { return Err("기기 등록값을 만들지 못했습니다. 수신기를 중지하고 폴더를 확인하세요.".into()); }
        let mut pair: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).map_err(|e| e.to_string())?)
            .map_err(|_| "기기 등록 파일을 읽을 수 없습니다.")?;
        std::fs::remove_file(&file).map_err(|_| "등록 파일을 정리할 수 없습니다. 수신 폴더에서 pair 파일을 확인하세요.")?;
        pair["url"] = serde_json::Value::String(format!("https://{address}"));
        Ok(pair)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn wifi_receiver_devices() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = super::locations::load()?.recordings;
        let result = tool()?.arg("devices").arg(root).output().map_err(|error| error.to_string())?;
        if !result.status.success() { return Err("등록 목록을 읽지 못했습니다. 수신기를 중지하고 수신 폴더를 확인하세요.".into()); }
        serde_json::from_slice(&result.stdout).map_err(|error| error.to_string())
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn revoke_wifi_device(device: String) -> Result<(), String> {
    if device.len() != 43 || !device.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
        return Err("등록 기기를 선택하세요.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let root = super::locations::load()?.recordings;
        let result = tool()?.arg("revoke").arg(root).arg(device).output().map_err(|error| error.to_string())?;
        if !result.status.success() { return Err("기기 등록을 폐기하지 못했습니다. 수신기를 중지하고 다시 시도하세요.".into()); }
        Ok(())
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn wifi_receiver_status(state: State<'_, WifiReceiver>) -> Result<Status, String> {
    let mut process = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(child) = process.as_mut() {
        if let Some(result) = child.try_wait().map_err(|e| e.to_string())? {
            *process = None;
            return Ok(Status { running: false, error: (!result.success()).then(|| "수신기가 시작되지 않았습니다. 기기 등록, 주소, 포트, 다른 수신기 실행 여부를 확인하세요.".into()) });
        }
    }
    Ok(Status { running: process.is_some(), error: None })
}

#[tauri::command]
pub fn start_wifi_receiver(state: State<'_, WifiReceiver>, address: String) -> Result<(), String> {
    let address = binding(&address)?;
    let root = super::locations::load()?.recordings;
    let mut process = state.0.lock().map_err(|e| e.to_string())?;
    if process.is_some() { return Err("이미 수신기가 실행 중입니다.".into()); }
    *process = Some(tool()?.arg("listen").arg(root).arg(address.to_string())
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?);
    Ok(())
}

#[tauri::command]
pub fn stop_wifi_receiver(state: State<'_, WifiReceiver>) -> Result<(), String> {
    let mut process = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(child) = process.as_mut() {
        if let Some(mut stdin) = child.stdin.take() { let _ = stdin.write_all(b"\n"); }
    }
    Ok(())
}
