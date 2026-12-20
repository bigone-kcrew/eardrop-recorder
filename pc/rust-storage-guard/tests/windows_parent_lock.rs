#![cfg(windows)]

// Experiment only: this is not used to authorize production SQLite access.
use std::{fs::{self, File, OpenOptions}, io, os::windows::fs::{MetadataExt, OpenOptionsExt}, path::{Component, Path, PathBuf}, process::Command};

fn pin_components(path: &Path) -> io::Result<Vec<File>> {
    if !path.is_absolute() { return Err(io::ErrorKind::InvalidInput.into()); }
    let mut current = PathBuf::new();
    let mut handles = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::RootDir => current.push(part.as_os_str()),
            Component::Normal(name) => {
                current.push(name);
                let handle = OpenOptions::new().read(true)
                    .share_mode(0x1 | 0x2) // deny delete sharing
                    .custom_flags(0x02000000 | 0x00200000) // directory, open reparse point itself
                    .open(&current)?;
                let metadata = handle.metadata()?;
                if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "reparse point"));
                }
                handles.push(handle);
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
    }
    Ok(handles)
}

#[test]
fn windows_junction_swap_child() {
    let Ok(root) = std::env::var("EARDROP_LOCK_TEST_ROOT") else { return; };
    let outside = std::env::var("EARDROP_LOCK_TEST_OUTSIDE").unwrap();
    let expected = std::env::var("EARDROP_LOCK_TEST_EXPECT").unwrap();
    let moved = Path::new(&root).with_extension("moved");
    match fs::rename(&root, moved) {
        Err(_) if expected == "blocked" => (),
        Ok(()) if expected == "allowed" => {
            let result = Command::new("cmd").args(["/C", "mklink", "/J"])
                .arg(&root).arg(&outside).output().unwrap();
            assert!(result.status.success(), "junction creation failed");
        }
        other => panic!("unexpected replacement result: {other:?}"),
    }
}

#[test]
fn held_parent_handles_block_cross_process_junction_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("storage");
    let outside = temp.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    let handles = pin_components(&root).unwrap();
    let child = |expected| Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "windows_junction_swap_child"])
        .env("EARDROP_LOCK_TEST_ROOT", &root).env("EARDROP_LOCK_TEST_OUTSIDE", &outside)
        .env("EARDROP_LOCK_TEST_EXPECT", expected).status().unwrap().success();
    assert!(child("blocked"));
    drop(handles);
    assert!(child("allowed"));
    assert!(pin_components(&root).is_err());
}
