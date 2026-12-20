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
    #[serde(default)]
    pub markers: Vec<f64>,
    #[serde(default)]
    pub markers_truncated: bool,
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
    write_library(folder, &entries)
}

fn write_library(folder: &Path, entries: &[Audio]) -> Result<(), String> {
    let bytes = serde_json::to_vec(entries).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(folder.join("library.json")).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn local_recordings(state: State<'_, Library>) -> Result<Vec<Audio>, String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(load(&directory()?)?.into_iter().filter(|entry| fs::metadata(&entry.path).is_ok_and(|info| {
        info.is_file() && entry.bytes.is_none_or(|bytes| bytes == info.len())
    })).collect())
}

pub fn has_device_copy(state: State<'_, Library>, id: &str, mode: &str, bytes: u64) -> Result<bool, String> {
    Ok(local_recordings(state)?.iter().any(|entry| {
        entry.source_id.as_deref() == Some(id) && entry.mode == mode && entry.bytes == Some(bytes)
    }))
}

#[tauri::command]
pub fn remember_audio(state: State<'_, Library>, path: PathBuf, mode: String) -> Result<(), String> {
    if !matches!(mode.as_str(), "memo" | "meeting") {
        return Err("녹음 구분을 확인하세요.".into());
    }
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let title = path.file_stem().and_then(|value| value.to_str()).unwrap_or("음성 파일").to_owned();
    if !path.is_file() || !path.extension().and_then(|value| value.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("m4a")) {
        return Err("WAV 또는 M4A 파일을 선택하세요.".into());
    }
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    remember(&directory()?, Audio { path, title, mode, source_id: None, date: String::new(), duration: 0., bytes: None, markers: Vec::new(), markers_truncated: false })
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
        if path.try_exists().map_err(|e| e.to_string())? {
            return Err("같은 이름의 PC 파일이 있습니다. 녹음 파일을 확인하세요.".into());
        }
        remember(&folder, Audio {
            path: path.clone(),
            title: item["title"].as_str().filter(|title| !title.is_empty()).unwrap_or(&id).to_owned(),
            source_id: Some(id), mode: mode.to_owned(), date: item["date"].as_str().unwrap_or_default().to_owned(),
            duration: item["duration"].as_f64().unwrap_or_default(), bytes: Some(bytes),
            markers: item["markers"].as_array().into_iter().flatten().filter_map(serde_json::Value::as_f64)
                .filter(|value| *value >= 0.).collect(),
            markers_truncated: item["markers_truncated"] == true,
        })?;
    }
    super::device_files::copy_device_recording(app, connection, item, path).await
}


pub(crate) fn document_token(id: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    if id.is_empty() { return Err("녹음을 선택하세요.".into()); }
    Ok(format!("{:x}", Sha256::digest(id.as_bytes())))
}

fn document_path(id: &str) -> Result<PathBuf, String> {
    Ok(directory()?.join(format!("{}.json", document_token(id)?)))
}

pub const REPORT_ORIGIN: &str = if cfg!(windows) {
    "http://eardrop-report.localhost"
} else {
    "eardrop-report://localhost"
};

#[tauri::command]
pub fn document_preview(id: String) -> Result<String, String> {
    open_document(id.clone())?;
    Ok(format!("{REPORT_ORIGIN}/{}", document_token(&id)?))
}

pub fn preview_document(token: &str) -> Result<serde_json::Value, String> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("문서 주소가 올바르지 않습니다.".into());
    }
    let path = directory()?.join(format!("{token}.json"));
    edited_document(read_document(path)?, token)
}

fn edits_path(token: &str) -> Result<PathBuf, String> {
    Ok(directory()?.join(format!("{token}.edits.json")))
}

fn edited_document(mut document: serde_json::Value, token: &str) -> Result<serde_json::Value, String> {
    let edits: serde_json::Value = match fs::read(edits_path(token)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(document),
        Err(error) => return Err(error.to_string()),
    };
    apply_document_edits(&mut document, &edits);
    Ok(document)
}

fn apply_document_edits(document: &mut serde_json::Value, edits: &serde_json::Value) {
    use serde_json::Value;
    for (source, target) in [("names", "speaker_names"), ("info", "info"), ("groups", "groups"), ("speakers", "roles")] {
        if let Some(value) = edits.get(source) { document[target] = value.clone(); }
    }
    if let Some(utterances) = document["utterances"].as_array_mut() {
        for (index, turn) in utterances.iter_mut().enumerate() {
            let key = index.to_string();
            if let Some(speaker) = edits["moves"].get(&key).and_then(Value::as_i64).filter(|speaker| *speaker >= 0) {
                turn["speaker"] = Value::from(speaker);
            }
            if let Some(text) = edits["texts"].get(&key).and_then(Value::as_str) {
                turn["text"] = Value::from(text);
            }
        }
    }
}

#[tauri::command]
pub fn save_document_edits(state: State<'_, Library>, id: String, edits: serde_json::Value) -> Result<(), String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    if !edits.is_object() || ["names", "moves", "info", "speakers", "texts"].iter().any(|key| {
        edits.get(*key).is_some_and(|value| !value.is_object())
    }) || edits.get("groups").is_some_and(|value| !value.is_array()) {
        return Err("회의록 수정 내용의 형식이 올바르지 않습니다.".into());
    }
    let path = edits_path(&document_token(&id)?)?;
    let mut document = open_document(id)?;
    apply_document_edits(&mut document, &edits);
    super::report::validate_document(&document)?;
    let mut edits = edits;
    let previous = match fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    if let Some(previous) = previous {
        let previous: serde_json::Value = serde_json::from_slice(&previous).map_err(|e| e.to_string())?;
        for key in ["moves", "texts"] {
            if let Some(existing) = previous[key].as_object() {
                let mut items = existing.clone();
                if let Some(new) = edits[key].as_object() { items.extend(new.clone()); }
                edits[key] = serde_json::Value::Object(items);
            }
        }
    }
    let bytes = serde_json::to_vec(&edits).map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 { return Err("수정 내용이 너무 큽니다.".into()); }
    write_document(&path, &bytes)
}

pub fn document_audio(app: &tauri::AppHandle, token: &str) -> Result<Option<PathBuf>, String> {
    let desktop = app.state::<std::sync::Mutex<super::Desktop>>();
    let desktop = desktop.lock().map_err(|e| e.to_string())?;
    if let Some((root, rows)) = &desktop.inbox {
        for row in rows {
            let id = row.source_id.as_ref().map(|id| format!("{}:{id}", row.mode))
                .or_else(|| row.local_id().map(str::to_owned));
            if id.as_deref().and_then(|id| document_token(id).ok()).as_deref() == Some(token) {
                if let Ok(path) = row.audio_path(root) {
                    if path.is_file() { return Ok(Some(path)); }
                }
            }
        }
    }
    drop(desktop);
    let entry = local_recordings(app.state())?.into_iter().find(|row| {
        let id = row.source_id.as_ref().map(|id| format!("{}:{id}", row.mode))
            .unwrap_or_else(|| row.path.to_string_lossy().into_owned());
        document_token(&id).is_ok_and(|hash| hash == token)
    });
    Ok(entry.map(|entry| entry.path))
}

pub fn store_document(id: &str, document: &serde_json::Value) -> Result<(), String> {
    let path = document_path(id)?;
    let bytes = serde_json::to_vec(document).map_err(|e| e.to_string())?;
    write_document(&path, &bytes)
}

fn write_document(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("저장 폴더를 확인하세요.")?)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn open_document(id: String) -> Result<serde_json::Value, String> {
    read_document(document_path(&id)?)
}

fn read_document(path: PathBuf) -> Result<serde_json::Value, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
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

#[tauri::command]
pub fn rename_local_audio(state: State<'_, Library>, path: PathBuf, title: String) -> Result<(), String> {
    if title.is_empty() || title.len() > 160 || title.chars().any(char::is_control) {
        return Err("녹음 이름은 비어 있지 않은 160바이트 이하의 텍스트여야 합니다.".into());
    }
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    let folder = directory()?;
    let mut entry = load(&folder)?.into_iter().find(|audio| audio.path == path)
        .ok_or("녹음을 다시 선택하세요.")?;
    entry.title = title;
    remember(&folder, entry)
}

#[tauri::command]
pub fn forget_local_audio(state: State<'_, Library>, path: PathBuf) -> Result<(), String> {
    let _guard = state.0.lock().map_err(|e| e.to_string())?;
    let folder = directory()?;
    let mut entries = load(&folder)?;
    let Some(index) = entries.iter().position(|audio| audio.path == path) else { return Ok(()); };
    if entries[index].source_id.is_some() {
        if path.parent() != Some(folder.as_path()) { return Err("가져온 파일의 위치를 확인하세요.".into()); }
        let recover = folder.join(".deleted");
        fs::create_dir_all(&recover).map_err(|e| e.to_string())?;
        let target = recover.join(path.file_name().ok_or("파일 이름을 확인하세요.")?);
        fs::hard_link(&path, &target).map_err(|e| e.to_string())?;
        if let Err(error) = fs::remove_file(&path) {
            let _ = fs::remove_file(target);
            return Err(error.to_string());
        }
    }
    entries.remove(index);
    write_library(&folder, &entries)
}

#[cfg(test)]
mod document_edit_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn edited_exports_keep_the_transcription_timing_and_change_display_data() {
        let mut document = json!({"mode":"meeting","utterances":[
            {"start":1.0,"end":4.0,"speaker":1,"text":"original"}
        ]});
        apply_document_edits(&mut document, &json!({
            "names":{"2":"진행자"}, "moves":{"0":2}, "texts":{"0":"교정"},
            "info":{"title":"편집 제목"}, "groups":[],
            "speakers":{"2":{"facilitator":true}}
        }));
        assert_eq!(document["utterances"][0], json!({"start":1.0,"end":4.0,"speaker":2,"text":"교정"}));
        let data = eardrop_compat::minutes::Minutes::from_json(&document).unwrap();
        assert!(eardrop_compat::minutes::render_md(&data).contains("편집 제목"));
        assert!(eardrop_compat::minutes::render_csv(&data).contains("진행자"));
    }
}
