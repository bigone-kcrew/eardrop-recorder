use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, io::{Read, Write}, path::PathBuf, time::Duration};
use tauri::{Manager, State};

#[derive(Default)]
pub struct DeviceFiles(std::sync::Mutex<HashMap<(Connection, String, String), PathBuf>>);

#[derive(Clone, Deserialize, Eq, Hash, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Connection {
    Usb { port: String },
    Wifi,
}

struct Wifi {
    client: reqwest::blocking::Client,
    token: String,
}

impl Wifi {
    fn open() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(6))
            .build().map_err(|_| "Wi-Fi 연결을 준비하지 못했습니다.")?;
        let page = client.get("http://192.168.4.1/").send()
            .and_then(|res| res.error_for_status()).map_err(|_| "PC를 녹음기의 임시 EARDROP Wi-Fi에 연결하세요.")?;
        let mut html = String::new();
        page.take(16384).read_to_string(&mut html).map_err(|_| "녹음기 응답을 읽지 못했습니다.")?;
        let token = html.split_once("'X-Eardrop-Setup': '")
            .and_then(|(_, text)| text.split_once('\'').map(|(token, _)| token))
            .filter(|token| token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("녹음기의 Wi-Fi 설정 모드를 확인하세요.")?;
        Ok(Self { client, token: token.to_owned() })
    }

    fn request(&self, command: &Value) -> Result<Value, String> {
        let response = self.client.post("http://192.168.4.1/files")
            .header("X-Eardrop-Setup", &self.token)
            .json(command).send().map_err(|_| "녹음기 Wi-Fi 연결이 끊겼습니다.")?;
        if !response.status().is_success() {
            return Err("녹음기가 파일 요청을 처리하지 못했습니다. 펌웨어와 설정 모드를 확인하세요.".into());
        }
        serde_json::from_reader(response.take(16384)).map_err(|_| "녹음기 응답 형식을 확인하세요.".into())
    }
}

fn request(connection: &Connection, wifi: Option<&Wifi>, command: Value) -> Result<Value, String> {
    match connection {
        Connection::Usb { port } => Ok(super::management::storage(port, command)?["data"].clone()),
        Connection::Wifi => wifi.ok_or("Wi-Fi 연결을 먼저 열어 주세요.")?.request(&command),
    }
}

fn check_usb(app: &tauri::AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    if app.state::<super::firmware::Firmware>().busy() {
        return Err("펌웨어 백업이나 설치를 먼저 마쳐 주세요.".into());
    }
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn device_catalog(app: tauri::AppHandle, connection: Value, after: String) -> Result<Value, String> {
    check_usb(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<DeviceFiles>();
        let _guard = lock.0.try_lock().map_err(|_| "다른 기기 작업을 마쳐 주세요.")?;
        let connection: Connection = serde_json::from_value(connection).map_err(|_| "연결을 선택하세요.")?;
        let wifi = matches!(connection, Connection::Wifi).then(Wifi::open).transpose()?;
        request(&connection, wifi.as_ref(), json!({"action":"list","after":after}))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn format_device_sd(app: tauri::AppHandle, port: String) -> Result<(), String> {
    check_usb(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<DeviceFiles>();
        let _guard = lock.0.try_lock().map_err(|_| "다른 기기 작업을 마쳐 주세요.")?;
        super::management::storage(&port, json!({"action":"format"})).map(|_| ())
    }).await.map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
struct Item {
    path: String,
    id: String,
    bytes: u64,
    mode: String,
}

#[tauri::command]
pub async fn copy_device_recording(
    app: tauri::AppHandle, connection: Value, item: Value, destination: PathBuf,
) -> Result<(), String> {
    check_usb(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<DeviceFiles>();
        let mut copies = lock.0.try_lock().map_err(|_| "다른 기기 작업을 마쳐 주세요.")?;
        let connection: Connection = serde_json::from_value(connection).map_err(|_| "연결을 선택하세요.")?;
        let item: Item = serde_json::from_value(item).map_err(|_| "녹음을 다시 선택하세요.")?;
        if !(44..=1 << 32).contains(&item.bytes) || destination.extension().and_then(|v| v.to_str()) != Some("wav") {
            return Err("녹음 크기와 WAV 저장 위치를 확인하세요.".into());
        }
        let parent = destination.parent().filter(|path| path.is_absolute()).ok_or("저장 폴더를 선택하세요.")?;
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        let read = json!({"action":"read","path":item.path,"recording_id":item.id,"total":item.bytes,"offset":0});
        match &connection {
            #[cfg(windows)]
            Connection::Usb { port } => {
                let path = temp.into_temp_path();
                super::management::copy_recording(port, read, &path)?;
                temp = tempfile::NamedTempFile::from_parts(fs::OpenOptions::new().read(true).write(true)
                    .open(&path).map_err(|e| e.to_string())?, path);
            }
            #[cfg(not(windows))]
            Connection::Usb { .. } => return Err("이 환경에서는 USB 파일 복사를 지원하지 않습니다.".into()),
            Connection::Wifi => {
                let wifi = Wifi::open()?;
                let mut offset = 0;
                while offset < item.bytes {
                    let mut command = read.clone();
                    command["offset"] = json!(offset);
                    let response = wifi.request(&command)?;
                    let hex = response["hex"].as_str().ok_or("녹음 데이터가 비어 있습니다.")?;
                    let count = (item.bytes - offset).min(4096);
                    if response["offset"].as_u64() != Some(offset) || hex.len() as u64 != count * 2 {
                        return Err("녹음 데이터 길이가 맞지 않습니다.".into());
                    }
                    let bytes: Result<Vec<_>, _> = (0..hex.len()).step_by(2)
                        .map(|n| hex.get(n..n+2).and_then(|chunk| u8::from_str_radix(chunk, 16).ok()).ok_or("녹음 데이터 형식이 올바르지 않습니다."))
                        .collect();
                    temp.write_all(&bytes?).map_err(|e| e.to_string())?;
                    offset += count;
                }
            }
        }
        if temp.as_file().metadata().map_err(|e| e.to_string())?.len() != item.bytes {
            return Err("녹음이 모두 복사되지 않았습니다.".into());
        }
        temp.as_file().sync_all().map_err(|e| e.to_string())?;
        temp.persist_noclobber(&destination).map_err(|e| format!("녹음을 저장하지 못했습니다. {}", e.error))?;
        copies.insert((connection, item.path, item.id), destination);
        Ok(())
    }).await.map_err(|e| e.to_string())?
}


#[tauri::command]
pub async fn manage_device_recording(
    app: tauri::AppHandle, connection: Value, item: Value, title: Option<String>, usb_only: Option<bool>,
) -> Result<(), String> {
    check_usb(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<DeviceFiles>();
        let copies = lock.0.try_lock().map_err(|_| "다른 기기 작업을 마쳐 주세요.")?;
        let connection: Connection = serde_json::from_value(connection).map_err(|_| "연결을 선택하세요.")?;
        let item: Item = serde_json::from_value(item).map_err(|_| "녹음을 다시 선택하세요.")?;
        let command = if let Some(title) = title {
            json!({"action":"rename","path":item.path,"recording_id":item.id,"title":title})
        } else {
            let copy = copies.get(&(connection.clone(), item.path.clone(), item.id.clone()));
            let matches_copy = copy.and_then(|p| fs::symlink_metadata(p).ok())
                .is_some_and(|m| m.is_file() && m.len() == item.bytes);
            let desktop = app.state::<std::sync::Mutex<super::Desktop>>();
            let desktop = desktop.lock().map_err(|e| e.to_string())?;
            let received = desktop.inbox.as_ref().is_some_and(|(root, rows)| rows.iter().any(|row| {
                row.source_id.as_deref() == Some(item.id.as_str()) && row.mode == item.mode
                    && row.audio_path(root).and_then(fs::metadata).is_ok_and(|m| m.len() == item.bytes)
            }));
            drop(desktop);
            let imported = super::library::has_device_copy(app.state(), &item.id, &item.mode, item.bytes)?;
            if !matches_copy && !received && !imported {
                return Err("같은 녹음의 PC 복사본을 확인하지 못했습니다. 먼저 WAV를 복사하세요.".into());
            }
            if usb_only == Some(true) {
                if !matches!(&connection, Connection::Usb { .. }) || (!matches_copy && !imported) {
                    return Err("PC에 검증한 USB 복사본이 필요합니다.".into());
                }
                json!({"action":"complete_usb_copy","path":item.path,"recording_id":item.id,"total":item.bytes})
            } else {
                json!({"action":"delete","path":item.path,"recording_id":item.id})
            }
        };
        let wifi = matches!(connection, Connection::Wifi).then(Wifi::open).transpose()?;
        request(&connection, wifi.as_ref(), command)?;
        Ok(())
    }).await.map_err(|e| e.to_string())?
}
