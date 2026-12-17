use eardrop_native_prototype::settings::default_root;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::{Path, PathBuf}, sync::Mutex};
use tauri::State;

#[derive(Default)]
pub struct LocationLock(Mutex<()>);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Locations {
    recordings: Option<PathBuf>,
    output: Option<PathBuf>,
    firmware: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Folders {
    pub recordings: PathBuf,
    pub output: PathBuf,
    pub firmware: PathBuf,
    pub default_recordings: bool,
}

fn defaults(root: &Path) -> Folders {
    Folders {
        recordings: root.join("save").join("inbox"),
        output: root.join("output"),
        firmware: root.join("firmware"),
        default_recordings: true,
    }
}

fn prepare(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("폴더를 만들 수 없습니다. {} · {e}", path.display()))
}

fn resolve(root: &Path, saved: Locations) -> Result<Folders, String> {
    let fallback = defaults(root);
    let folders = Folders {
        default_recordings: saved.recordings.is_none(),
        recordings: saved.recordings.unwrap_or(fallback.recordings),
        output: saved.output.unwrap_or(fallback.output),
        firmware: saved.firmware.unwrap_or(fallback.firmware),
    };
    if folders.default_recordings {
        // The receiver must create its private inbox itself.
        prepare(&root.join("save"))?;
    }
    prepare(&folders.output)?;
    prepare(&folders.firmware)?;
    Ok(folders)
}

fn app_root() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())?.parent()
        .map(Path::to_path_buf).ok_or_else(|| "프로그램 폴더를 찾을 수 없습니다.".into())
}

fn settings_path() -> Result<PathBuf, String> {
    default_root().map(|p| p.join("tauri-folders.json")).map_err(|e| e.to_string())
}

pub fn load() -> Result<Folders, String> {
    let saved = match fs::read(settings_path()?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("폴더 설정을 읽을 수 없습니다. {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Locations::default(),
        Err(e) => return Err(e.to_string()),
    };
    resolve(&app_root()?, saved)
}

#[tauri::command]
pub fn folders(lock: State<'_, LocationLock>) -> Result<Folders, String> {
    let _guard = lock.0.lock().map_err(|e| e.to_string())?;
    load()
}

#[tauri::command]
pub fn set_folders(lock: State<'_, LocationLock>, choices: Locations) -> Result<Folders, String> {
    let _guard = lock.0.lock().map_err(|e| e.to_string())?;
    for folder in [&choices.recordings, &choices.output, &choices.firmware].into_iter().flatten() {
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(format!("사용할 수 있는 폴더를 선택하세요. {}", folder.display()));
        }
    }
    let bytes = serde_json::to_vec_pretty(&choices).map_err(|e| e.to_string())?;
    let resolved = resolve(&app_root()?, choices)?;
    let path = settings_path()?;
    let parent = path.parent().ok_or("설정 폴더를 확인하세요.")?;
    prepare(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(&path).map_err(|e| e.to_string())?;
    Ok(resolved)
}

#[tauri::command]
pub fn engine_folder() -> Result<PathBuf, String> {
    let path = default_root().map_err(|e| e.to_string())?.join("tauri-engines.json");
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound =>
            eardrop_native_prototype::local_preview::engine_directory().map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub fn set_engine_folder(folder: PathBuf) -> Result<(), String> {
    if !folder.is_absolute() || !folder.is_dir() { return Err("엔진 폴더를 선택하세요.".into()); }
    let root = default_root().map_err(|e| e.to_string())?;
    prepare(&root)?;
    let mut file = tempfile::NamedTempFile::new_in(&root).map_err(|e| e.to_string())?;
    serde_json::to_writer(file.as_file_mut(), &folder).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(root.join("tauri-engines.json")).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_portable_defaults_without_precreating_the_private_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let paths = resolve(dir.path(), Locations::default()).unwrap();
        assert!(paths.recordings.parent().unwrap().is_dir());
        assert!(!paths.recordings.exists());
        assert!(paths.output.is_dir() && paths.firmware.is_dir());
    }

    #[test]
    fn custom_paths_take_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let external = dir.path().join("chosen");
        let paths = resolve(dir.path(), Locations { output: Some(external.clone()), ..Locations::default() }).unwrap();
        assert_eq!(paths.output, external);
        assert!(external.is_dir());
        assert!(!dir.path().join("output").exists());
    }
}
