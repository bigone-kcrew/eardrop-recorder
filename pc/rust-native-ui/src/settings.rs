//! Separate settings for the Rust application. Never reads or writes legacy settings.json.
use crate::state::Draft;
use serde::{Deserialize, Serialize};
use std::{env, fmt, fs, io::{self, Write}, path::{Path, PathBuf}};

pub const SETTINGS_FILENAME: &str = "eardrop-native-settings.json";

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub draft: Draft,
    pub output_dir: String,
    pub stt_model: String,
    pub stt_device: String,
    pub diar_device: String,
    pub meeting_diar: String,
    pub memo_diar: String,
    pub memo_style: String,
    pub llm_timeout: u16,
    pub ingest_port: u16,
    pub copy_audio: bool,
    pub auto_process: bool,
    pub header_name: String,
    pub header_value: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { draft: Draft::default(), output_dir: String::new(), stt_model: "whisper-tiny".into(),
            stt_device: "cpu".into(), diar_device: "cpu".into(),
            meeting_diar: "none".into(), memo_diar: "none".into(), memo_style: "memo".into(),
            llm_timeout: 180, ingest_port: 8443, copy_audio: true, auto_process: false,
            header_name: String::new(), header_value: String::new() }
    }
}

impl Settings {
    fn validate(&self) -> Result<(), SettingsError> {
        if !(30..=600).contains(&self.llm_timeout) || self.ingest_port < 1024 {
            return Err(SettingsError("제한 시간은 30~600초, 수신 포트는 1024~65535여야 합니다."));
        }
        if crate::local_preview::SpeechModel::from_id(&self.stt_model).is_none()
            || (self.stt_device != "auto" && self.stt_device.parse::<crate::device::Device>().is_err())
            || (self.diar_device != "auto" && self.diar_device.parse::<crate::device::Device>().is_err())
            || crate::local_preview::Diarization::from_id(&self.meeting_diar).is_none()
            || !["none", "nemotron"].contains(&self.memo_diar.as_str())
            || !["memo", "lecture"].contains(&self.memo_style.as_str()) {
            return Err(SettingsError("지원하지 않는 설정값이 있어 저장하지 않았습니다."));
        }
        eardrop_compat::llm::validate_header(&self.header_name, &self.header_value)
            .map_err(|_| SettingsError("추가 인증 헤더의 이름 또는 값이 올바르지 않습니다."))?;
        Ok(())
    }
}

#[derive(Debug)]
pub struct SettingsError(&'static str);
impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.0) }
}
impl std::error::Error for SettingsError {}

pub struct SettingsStore { root: PathBuf, original: Option<Vec<u8>>, pub data: Settings }

struct WriteLock { file: Option<fs::File>, path: PathBuf }
impl Drop for WriteLock {
    fn drop(&mut self) { drop(self.file.take()); let _ = fs::remove_file(&self.path); }
}

fn read_existing(path: &Path) -> Result<Option<Vec<u8>>, SettingsError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(SettingsError("설정 파일을 읽을 수 없습니다.")),
    }
}

/// A separate Rust-app data directory, never the existing eardrop-pc directory.
pub fn default_root() -> Result<PathBuf, SettingsError> {
    if cfg!(windows) {
        if let Some(base) = env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
            return Ok(PathBuf::from(base).join("eardrop-native"));
        }
        let home = env::var_os("USERPROFILE").filter(|s| !s.is_empty())
            .ok_or(SettingsError("사용자 데이터 폴더를 찾을 수 없습니다."))?;
        Ok(PathBuf::from(home).join("AppData/Local/eardrop-native"))
    } else {
        let home = env::var_os("HOME").filter(|s| !s.is_empty())
            .ok_or(SettingsError("사용자 데이터 폴더를 찾을 수 없습니다."))?;
        Ok(PathBuf::from(home).join(".local/share/eardrop-native"))
    }
}

impl SettingsStore {
    pub fn has_saved(&self) -> bool { self.original.is_some() }
    pub fn open(root: &Path) -> Result<Self, SettingsError> {
        let original = read_existing(&root.join(SETTINGS_FILENAME))?;
        let data = match &original {
            Some(bytes) => serde_json::from_slice(bytes)
                .map_err(|_| SettingsError("설정 파일 형식을 확인할 수 없어 저장을 중지했습니다."))?,
            None => Settings::default(),
        };
        let mut data: Settings = data;
        // The old settings screen could save base, although the UI only ran tiny.
        if data.stt_model == "base" {
            data.stt_model = "whisper-tiny".into();
        }
        data.validate()?;
        Ok(Self { root: root.to_owned(), original, data })
    }

    pub fn save(&mut self) -> Result<(), SettingsError> {
        self.data.validate()?;
        fs::create_dir_all(&self.root).map_err(|_| SettingsError("설정 폴더를 만들 수 없습니다."))?;
        let lock_path = self.root.join(".settings-write.lock");
        let lock_file = fs::OpenOptions::new().write(true).create_new(true).open(&lock_path)
            .map_err(|_| SettingsError("다른 설정 저장이 진행 중이거나 잠금 파일을 확인해야 합니다."))?;
        let _lock = WriteLock { file: Some(lock_file), path: lock_path };
        let path = self.root.join(SETTINGS_FILENAME);
        if read_existing(&path)? != self.original {
            return Err(SettingsError("설정이 다른 곳에서 변경되어 저장하지 않았습니다. 다시 실행해 주세요."));
        }
        let bytes = serde_json::to_vec(&self.data).map_err(|_| SettingsError("설정을 만들 수 없습니다."))?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.root).map_err(|_| SettingsError("임시 설정 파일을 만들 수 없습니다."))?;
        tmp.write_all(&bytes).and_then(|_| tmp.as_file().sync_all())
            .map_err(|_| SettingsError("설정 파일을 기록할 수 없습니다."))?;
        tmp.persist(&path).map_err(|_| SettingsError("설정 파일을 교체하지 못했습니다."))?;
        self.original = Some(bytes);
        Ok(())
    }
}
