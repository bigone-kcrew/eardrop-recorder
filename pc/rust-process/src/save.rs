//! Prototype only: the directory must be trusted; crash durability is not guaranteed.
use crate::Processed;
use std::{
    fs::File,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    InvalidName,
    Exists,
    Cancelled,
    Io,
}

/// Stages three files, then creates a new destination. Never replaces an existing destination.
/// Not safe against malicious symlink/path replacement or process interference.
pub fn save(
    result: &Processed,
    root: &Path,
    name: &str,
    cancel: &AtomicBool,
) -> Result<PathBuf, SaveError> {
    let mut components = Path::new(name).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(SaveError::InvalidName);
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(SaveError::Cancelled);
    }
    let staging = tempfile::Builder::new()
        .prefix(".eardrop-stage-")
        .tempdir_in(root)
        .map_err(|_| SaveError::Io)?;
    let json = serde_json::to_vec_pretty(&result.transcript).map_err(|_| SaveError::Io)?;
    for (name, bytes) in [
        ("minutes.md", result.markdown.as_bytes()),
        ("minutes.csv", result.csv.as_bytes()),
        ("transcript.json", json.as_slice()),
    ] {
        if cancel.load(Ordering::SeqCst) {
            return Err(SaveError::Cancelled);
        }
        let mut file = File::create(staging.path().join(name)).map_err(|_| SaveError::Io)?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| SaveError::Io)?;
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(SaveError::Cancelled);
    }
    let target = root.join(name);
    #[cfg(test)]
    crash_at("before_publish");
    publish_noreplace(staging.path(), &target)?;
    #[cfg(test)]
    crash_at("after_publish");
    Ok(target)
}

#[cfg(target_os = "linux")]
fn publish_noreplace(source: &Path, target: &Path) -> Result<(), SaveError> {
    use rustix::fs::{renameat_with, RenameFlags, CWD};
    renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE).map_err(|e| {
        if e == rustix::io::Errno::EXIST {
            SaveError::Exists
        } else {
            SaveError::Io
        }
    })
}

#[cfg(windows)]
fn publish_noreplace(source: &Path, target: &Path) -> Result<(), SaveError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let src: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    // No replace or copy flags: only a same-volume move that fails if target exists.
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) } != 0 {
        return Ok(());
    }
    match std::io::Error::last_os_error().raw_os_error() {
        Some(80 | 183) => Err(SaveError::Exists),
        _ => Err(SaveError::Io),
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn publish_noreplace(_: &Path, _: &Path) -> Result<(), SaveError> {
    Err(SaveError::Io)
}

#[cfg(test)]
fn crash_at(phase: &str) {
    if std::env::var("EARDROP_TEST_CRASH_PHASE").ok().as_deref() == Some(phase) {
        std::process::exit(77);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn result() -> Processed {
        Processed {
            transcript: json!({"synthetic":true}),
            markdown: "md".into(),
            csv: "csv".into(),
            warnings: vec![],
        }
    }
    #[test]
    fn crash_child() {
        if let Ok(root) = std::env::var("EARDROP_TEST_CRASH_ROOT") {
            let _ = save(&result(), Path::new(&root), "done", &AtomicBool::new(false));
            panic!("expected forced child exit");
        }
    }
    #[test]
    fn interrupted_process_never_exposes_partial_target() {
        for phase in ["before_publish", "after_publish"] {
            let dir = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "save::tests::crash_child"])
                .env("EARDROP_TEST_CRASH_ROOT", dir.path())
                .env("EARDROP_TEST_CRASH_PHASE", phase)
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(77));
            let target = dir.path().join("done");
            if phase == "before_publish" {
                assert!(!target.exists());
            } else {
                assert_eq!(std::fs::read(target.join("minutes.md")).unwrap(), b"md");
                assert_eq!(std::fs::read(target.join("minutes.csv")).unwrap(), b"csv");
                assert!(target.join("transcript.json").is_file());
            }
        }
    }
    #[test]
    fn simultaneous_writers_never_replace_the_winner() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let root = root.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    save(&result(), &root, "done", &AtomicBool::new(false))
                })
            })
            .collect();
        let values: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
        assert_eq!(values.iter().filter(|v| v.is_ok()).count(), 1);
        assert_eq!(
            values
                .iter()
                .filter(|v| matches!(v, Err(SaveError::Exists)))
                .count(),
            1
        );
    }
}
