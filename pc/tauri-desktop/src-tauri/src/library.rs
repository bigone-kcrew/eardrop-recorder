use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::{Path, PathBuf}};
use tauri::{Manager, State};

#[derive(Default)]
pub struct Library(std::sync::Mutex<()>);

#[derive(Clone, Deserialize, Serialize)]
pub struct Audio {
    pub path: PathBuf,
    pub title: String,
    pub source_id: Option<String>,
    pub mode: String,
    pub date: String,
    pub duration: f64,
    pub bytes: Option<u64>,
}

fn directory() -> Result<PathBuf, String> {
    let folder = eardrop_native_prototype::settings::default_root()
        .map_err(|e| e.to_string())?.join("desktop-recordings");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

fn load(folder: &Path) -> Result<Vec<Audio>, String> {
    match fs::read(folder.join("library.json")) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

fn remember(folder: &Path, audio: Audio) -> Result<(), String> {
    let mut entries = load(folder)?;
    entries.retain(|entry| entry.path != audio.path);
    entries.insert(0, audio);
    let bytes = serde_json::to_vec(&entries).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(folder.join("library.json")).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn local_recordings(state: State<'_, Library>) -> Result<Vec<Audio>, String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(load(&directory()?)?.into_iter().filter(|entry| entry.path.is_file()).collect())
}

#[tauri::command]
pub fn remember_audio(state: State<'_, Library>, path: PathBuf, mode: String) -> Result<(), String> {
    if !matches!(mode.as_str(), "memo" | "lecture" | "meeting") {
        return Err("녹음 구분을 확인하세요.".into());
    }
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let title = path.file_stem().and_then(|value| value.to_str()).unwrap_or("음성 파일").to_owned();
    if !path.is_file() || !path.extension().and_then(|value| value.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("m4a")) {
        return Err("WAV 또는 M4A 파일을 선택하세요.".into());
    }
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    remember(&directory()?, Audio { path, title, mode, source_id: None, date: String::new(), duration: 0., bytes: None })
}

#[tauri::command]
pub async fn import_device_recording(
    app: tauri::AppHandle, connection: serde_json::Value, item: serde_json::Value,
) -> Result<(), String> {
    let id = item["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 64
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
        .ok_or("녹음 ID를 확인하세요.")?.to_owned();
    let mode = item["mode"].as_str().filter(|mode| matches!(*mode, "personal" | "meeting"))
        .ok_or("녹음 구분을 확인하세요.")?;
    let bytes = item["bytes"].as_u64().ok_or("녹음 크기를 확인하세요.")?;
    let folder = directory()?;
    let path = folder.join(format!("{mode}-{id}.wav"));
    {
        let state = app.state::<Library>();
        let _guard = state.0.lock().map_err(|e| e.to_string())?;
        if load(&folder)?.iter().any(|entry| entry.path == path && entry.bytes == Some(bytes)
            && fs::metadata(&path).is_ok_and(|info| info.is_file() && info.len() == bytes)) {
            return Ok(());
        }
    }
    super::device_files::copy_device_recording(app.clone(), connection, item.clone(), path.clone()).await?;
    let state = app.state::<Library>();
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    remember(&folder, Audio {
        path, title: item["title"].as_str().filter(|title| !title.is_empty()).unwrap_or(&id).to_owned(),
        source_id: Some(id), mode: mode.to_owned(), date: item["date"].as_str().unwrap_or_default().to_owned(),
        duration: item["duration"].as_f64().unwrap_or_default(), bytes: Some(bytes),
    })
}


fn document_path(id: &str) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    if id.is_empty() { return Err("녹음을 선택하세요.".into()); }
    Ok(directory()?.join(format!("{:x}.json", Sha256::digest(id.as_bytes()))))
}

pub fn store_document(id: &str, document: &serde_json::Value) -> Result<(), String> {
    let path = document_path(id)?;
    let bytes = serde_json::to_vec(document).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("저장 폴더를 확인하세요.")?)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn open_document(id: String) -> Result<serde_json::Value, String> {
    let bytes = fs::read(document_path(&id)?).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn available_documents(ids: Vec<String>) -> Result<Vec<String>, String> {
    let mut available = Vec::new();
    for id in ids {
        if document_path(&id)?.is_file() { available.push(id); }
    }
    Ok(available)
}
