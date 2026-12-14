use eardrop_firmware_install::{esptool, windows_tools};
use serde::{Deserialize, Serialize};
use std::{ffi::OsStr, path::PathBuf, sync::{Arc, Mutex}};
use tauri::{Manager, State};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    operation: Option<&'static str>,
    state: &'static str,
    step: String,
    backup_file: Option<PathBuf>,
}

#[derive(Default)]
pub struct Firmware(Arc<Mutex<Progress>>);

impl Firmware {
    pub fn busy(&self) -> bool {
        self.0.lock().is_ok_and(|progress| progress.state == "running")
    }
}

#[derive(Serialize)]
pub struct Devices {
    ports: Vec<String>,
    image: Option<PathBuf>,
}

#[tauri::command]
pub async fn firmware_devices() -> Devices {
    Devices { ports: windows_tools::ports(), image: windows_tools::bundled_image() }
}

#[tauri::command]
pub fn firmware_progress(state: State<'_, Firmware>) -> Result<Progress, String> {
    state.0.lock().map(|p| p.clone()).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Operation {
    Backup { folder: PathBuf },
    Install { image: PathBuf },
}

#[tauri::command]
pub fn start_firmware(app: tauri::AppHandle, port: String, operation: Operation) -> Result<(), String> {
    if !port.strip_prefix("COM").is_some_and(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())) {
        return Err("목록에서 COM 포트를 선택하세요.".into());
    }
    let state = Arc::clone(&app.state::<Firmware>().0);
    let mut progress = state.lock().map_err(|e| e.to_string())?;
    if progress.state == "running" {
        return Err("이미 펌웨어 작업이 진행 중입니다.".into());
    }
    let name = match &operation {
        Operation::Backup { .. } => "backup",
        Operation::Install { .. } => "install",
    };
    *progress = Progress {
        operation: Some(name),
        state: "running",
        step: "USB 작업 도구 준비 중".into(),
        backup_file: None,
    };
    drop(progress);

    let worker = Arc::clone(&state);
    if let Err(error) = std::thread::Builder::new().spawn(move || {
        let update = |step: &str| {
            if let Ok(mut progress) = worker.lock() {
                progress.step = step.into();
            }
        };
        let result = (|| {
            let tool_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let tool = windows_tools::download_tool(tool_dir.path())?;
            let port = OsStr::new(&port);
            match operation {
                Operation::Backup { folder } => esptool::backup_only(&tool, port, &folder, update).map(|file| (Some(file), None)),
                Operation::Install { image } => esptool::install_only(&tool, port, &image, update).map(|warning| (None, warning)),
            }
        })();
        if let Ok(mut progress) = worker.lock() {
            match result {
                Ok((backup, restart_warning)) => {
                    progress.state = "complete";
                    progress.backup_file = backup;
                    progress.step = if name == "backup" {
                        "8MB 백업과 기기 대조를 완료했습니다. SHA-256 파일을 함께 저장했습니다."
                    } else {
                        "펌웨어 쓰기와 검증을 완료했습니다. 일반 부팅으로 재시작을 요청했습니다. 기기 화면의 녹음 대기 표시를 확인하세요."
                    }.into();
                    if let Some(warning) = restart_warning {
                        progress.step = format!("펌웨어 쓰기와 검증을 완료했습니다. 자동 재시작을 확인하지 못했습니다. FAT32 microSD가 들어 있는지 확인하고, BOOT를 누르지 않은 채 USB를 다시 연결하세요.\n{warning}");
                    }
                }
                Err(error) => {
                    progress.state = "failed";
                    progress.step = error;
                }
            }
        }
    }) {
        if let Ok(mut progress) = state.lock() {
            progress.state = "failed";
            progress.step = error.to_string();
        }
        return Err(error.to_string());
    }
    Ok(())
}
