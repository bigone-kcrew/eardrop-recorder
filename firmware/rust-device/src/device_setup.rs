//! USB settings require approval. File access is available over USB while idle.
use crate::{board_status::Clock, runtime_config::Settings};
use esp_idf_svc::hal::{delay::TickType, i2c::I2cDriver, usb_serial::UsbSerialDriver};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs::{self, OpenOptions}, io::{self, Write}, path::Path};

const PREFIX: &[u8] = b"EAR1 ";
const LIMIT: usize = 8192;

pub enum ResultAction { None, ClockSet, Restart, Format(u32), StorageUsed, CopiesCompleted, Approval }

#[derive(Default)]
pub struct Setup {
    input: Vec<u8>,
    discard: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: u32,
    #[serde(default)]
    time: Option<u64>,
    #[serde(default)]
    settings: Option<Value>,
    #[serde(default)]
    open: bool,
    #[serde(default)]
    storage: Option<StorageRequest>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum StorageRequest {
    List { after: String },
    Read { path: String, recording_id: String, total: u64, offset: u64 },
    Rename { path: String, recording_id: String, title: String },
    Delete { path: String, recording_id: String },
    CompleteUsbCopy { path: String, recording_id: String, total: u64 },
    Format,
}

pub fn clear_input(usb: &mut UsbSerialDriver<'_>) {
    let mut stale = [0; 256];
    for _ in 0..8 {
        if usb.read(&mut stale, 0).unwrap_or_default() == 0 { break; }
    }
}

impl Setup {
    fn read_request(&mut self, usb: &mut UsbSerialDriver<'_>) -> Option<Request> {
        let mut buffer = [0; 256];
        let size = usb.read(&mut buffer, 0).unwrap_or_default().min(buffer.len());
        for &byte in &buffer[..size] {
            if byte == b'\n' {
                let frame = std::mem::take(&mut self.input);
                if std::mem::take(&mut self.discard) { continue; }
                let Some(payload) = frame.strip_prefix(PREFIX) else { continue; };
                if let Ok(request) = serde_json::from_slice(payload) { return Some(request); }
            } else if !self.discard {
                if self.input.len() == LIMIT {
                    self.input.clear();
                    self.discard = true;
                } else {
                    self.input.push(byte);
                }
            }
        }
        None
    }

    pub fn poll_idle(&mut self, usb: &mut UsbSerialDriver<'_>, root: &Path, gate: &crate::queue::SdGate, usb_only: bool) -> ResultAction {
        let Some(request) = self.read_request(usb) else { return ResultAction::None; };
        if request.time.is_some() || request.settings.is_some() { return ResultAction::None; }
        if request.open && request.storage.is_none() {
            write_reply(usb, &json!({"id":request.id,"ok":false,"approval":true}));
            return ResultAction::Approval;
        }
        if let Some(storage) = request.storage.filter(|_| !request.open) {
            let _sd = gate.recording();
            return handle_storage(usb, root, request.id, storage, usb_only);
        }
        ResultAction::None
    }

    pub fn poll(&mut self, usb: &mut UsbSerialDriver<'_>, bus: &mut I2cDriver<'_>, root: &Path, usb_only: bool) -> ResultAction {
        let Some(request) = self.read_request(usb) else { return ResultAction::None; };
        if request.open && (request.time.is_some() || request.settings.is_some()) {
            return ResultAction::None;
        }
        if let Some(storage) = request.storage {
            if request.open || request.time.is_some() || request.settings.is_some() {
                return ResultAction::None;
            }
            return handle_storage(usb, root, request.id, storage, usb_only);
        }
        let result = apply(request.time, request.settings.as_ref(), bus, root);
        let restart = result.is_ok() && request.settings.is_some();
        let response = match result {
            Ok(()) => json!({"id":request.id,"ok":true,"restart":restart}),
            Err(error) => json!({"id":request.id,"ok":false,"error":error}),
        };
        if write_reply(usb, &response) && restart {
            let flushed = unsafe {
                esp_idf_svc::sys::usb_serial_jtag_wait_tx_done(TickType::new_millis(500).ticks())
            };
            if flushed == esp_idf_svc::sys::ESP_OK {
                return ResultAction::Restart;
            }
        }
        if response["ok"] == true && request.time.is_some() { return ResultAction::ClockSet; }
        ResultAction::None
    }
}

fn handle_storage(usb: &mut UsbSerialDriver<'_>, root: &Path, id: u32, storage: StorageRequest, usb_only: bool) -> ResultAction {
    let completed = matches!(&storage, StorageRequest::CompleteUsbCopy { .. });
    let result = match storage {
        StorageRequest::List { after } => crate::sd_catalog::list(root, &after).map(|mut page| { page["usb_only"] = json!(usb_only); page }),
        StorageRequest::Read { path, recording_id, total, offset } =>
            crate::sd_catalog::chunk(root, &path, &recording_id, total, offset),
        StorageRequest::Rename { path, recording_id, title } =>
            crate::sd_catalog::rename(root, &path, &recording_id, &title),
        StorageRequest::Delete { path, recording_id } =>
            crate::sd_catalog::delete(root, &path, &recording_id),
        StorageRequest::CompleteUsbCopy { path, recording_id, total } => {
            if !usb_only { Err(io::ErrorKind::PermissionDenied.into()) }
            else { crate::sd_catalog::complete_usb_copy(root, &path, &recording_id, total) }
        }
        StorageRequest::Format => return ResultAction::Format(id),
    };
    let response = match result {
        Ok(data) => json!({"id":id,"ok":true,"data":data}),
        Err(_) => json!({"id":id,"ok":false,"error":"SD 파일 작업을 처리하지 못했습니다."}),
    };
    write_reply(usb, &response);
    if completed && response["ok"] == true { ResultAction::CopiesCompleted } else { ResultAction::StorageUsed }
}

pub fn write_reply(usb: &mut UsbSerialDriver<'_>, response: &Value) -> bool {
    let reply = format!("\nEAR1 {response}\n");
    for block in reply.as_bytes().chunks(192) {
        if usb.write(block, TickType::new_millis(350).ticks()).ok() != Some(block.len()) {
            return false;
        }
    }
    true
}

pub fn apply(time: Option<u64>, settings: Option<&Value>, bus: &mut I2cDriver<'_>, root: &Path) -> Result<(), &'static str> {
    let clock = time.map(|seconds| Clock::from_unix_kst(seconds).ok_or("시각 범위를 확인하세요.")).transpose()?;
    let candidate = settings.map(|patch| merge_settings(root, patch)).transpose()?;
    if let Some(clock) = clock {
        bus.write(0x51, &clock.write_registers(), TickType::new_millis(50).ticks())
            .map_err(|_| "기기 시계에 시각을 쓰지 못했습니다.")?;
    }
    if let Some(bytes) = candidate {
        replace_config(root, &bytes).map_err(|_| "SD 카드 설정을 저장하지 못했습니다.")?;
    }
    Ok(())
}

fn merge_settings(root: &Path, patch: &Value) -> Result<Vec<u8>, &'static str> {
    let patch = patch.as_object().filter(|p| !p.is_empty()).ok_or("설정 형식을 확인하세요.")?;
    let file = root.join("config.json");
    let old = match fs::read(file) {
        Ok(data) => serde_json::from_slice::<Value>(&data).map_err(|_| "기존 설정 파일 형식을 확인하세요.")?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => json!({"dual_server_buttons": false}),
        Err(_) => return Err("기존 설정을 읽지 못했습니다."),
    };
    let mut merged = old.as_object().ok_or("기존 설정 파일 형식을 확인하세요.")?.clone();
    for (key, value) in patch {
        if !matches!(key.as_str(), "wifi" | "personal" | "meeting" | "dual_server_buttons" | "usb_only" | "device_id" | "mic_gain_db" | "sample_rate" | "agc" | "play_volume") {
            return Err("지원하지 않는 설정 항목입니다.");
        }
        if matches!(key.as_str(), "personal" | "meeting") {
            let update = value.as_object().ok_or("서버 설정을 확인하세요.")?;
            if update.keys().any(|field| !matches!(field.as_str(), "url" | "token" | "pin")) {
                return Err("지원하지 않는 서버 설정 항목입니다.");
            }
            let mut server = merged.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
            if update.get("url").is_some_and(|url| server.get("url") != Some(url)) && !update["url"].as_str().is_some_and(str::is_empty) {
                if !update["token"].as_str().is_some_and(|token| !token.is_empty()) {
                    return Err("서버 주소를 바꾸려면 새 토큰도 입력하세요.");
                }
                if !update.contains_key("pin") { server.remove("pin"); }
            }
            server.extend(update.clone());
            merged.insert(key.clone(), Value::Object(server));
        } else {
            merged.insert(key.clone(), value.clone());
        }
    }
    let merged = Value::Object(merged);
    let cfg: Settings = serde_json::from_value(merged.clone()).map_err(|_| "설정 값을 확인하세요.")?;
    if !matches!(cfg.sample_rate, 16000 | 32000 | 48000)
        || !matches!(cfg.mic_gain_db, 0 | 6 | 12 | 18 | 24 | 30 | 36 | 42)
        || !(10..=100).contains(&cfg.play_volume)
        || cfg.device_id.is_empty() || cfg.device_id.len() > 64 || cfg.wifi.len() > 8
        || cfg.wifi.iter().any(|network| network.ssid.is_empty() || network.ssid.len() > 32
            || (!network.pass.is_empty() && !(8..=63).contains(&network.pass.len())))
        || [&cfg.personal, &cfg.meeting].iter().any(|server| !server.url.is_empty() && server.endpoint().is_none()) {
        return Err("Wi-Fi, 서버 주소·토큰 또는 오디오 설정 범위를 확인하세요.");
    }
    serde_json::to_vec_pretty(&merged).map_err(|_| "설정 파일을 만들지 못했습니다.")
}

pub fn recover_config(root: &Path) -> io::Result<()> {
    let backup = root.join("config.usb.bak");
    let current = root.join("config.json");
    if backup.try_exists()? && !current.try_exists()? {
        fs::rename(backup, current)?;
    }
    Ok(())
}

fn replace_config(root: &Path, bytes: &[u8]) -> io::Result<()> {
    recover_config(root)?;
    let current = root.join("config.json");
    let backup = root.join("config.usb.bak");
    let pending = root.join("config.usb.tmp");
    let mut file = OpenOptions::new().write(true).truncate(true).create(true).open(&pending)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if current.try_exists()? {
        if backup.try_exists()? { fs::remove_file(&backup)?; }
        fs::rename(&current, &backup)?;
    }
    if let Err(error) = fs::rename(pending, current) {
        recover_config(root)?;
        return Err(error);
    }
    Ok(())
}
