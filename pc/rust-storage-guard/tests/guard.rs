use eardrop_storage_guard::{AuthFile, Guard};
use std::{fs, path::Path, process::Command};

#[test]
fn new_files_never_replace_existing_files_or_escape() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().to_path_buf();
    let guard = Guard::acquire(&root).unwrap();
    guard.create("saved.bin", b"original").unwrap();
    assert!(guard.create("saved.bin", b"replacement").is_err());
    assert!(guard.create("../escape", b"no").is_err());
    assert!(guard.read("../escape").is_err());
    assert_eq!(guard.read("saved.bin").unwrap(), b"original");
}

#[test]
fn auth_file_rejects_oversize_and_nonregular_files() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("tokens");
    fs::write(&file, b"12345").unwrap();
    let auth = AuthFile::open(&file).unwrap();
    assert_eq!(auth.read(5).unwrap(), b"12345");
    assert!(auth.read(4).is_err());
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(auth.read(10).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_symlink_root_and_leaf_without_touching_target() {
    use std::os::unix::fs::symlink;
    let outer = tempfile::tempdir().unwrap();
    let outer = outer.path().canonicalize().unwrap();
    let root = outer.join("root"); let outside = outer.join("outside");
    fs::create_dir(&root).unwrap(); fs::write(&outside, b"do not alter").unwrap();
    symlink(&root, outer.join("root-link")).unwrap();
    assert!(Guard::acquire(&outer.join("root-link")).is_err());
    symlink(&outside, root.join("leaf")).unwrap();
    let guard = Guard::acquire(&root).unwrap();
    assert!(guard.read("leaf").is_err());
    assert!(guard.create("leaf", b"overwrite").is_err());
    assert_eq!(fs::read(outside).unwrap(), b"do not alter");
}

#[cfg(windows)]
#[test]
fn rejects_junction_root() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("root");
    let link = outer.path().join("junction");
    fs::create_dir(&root).unwrap();
    let output = Command::new("cmd").args(["/C", "mklink", "/J"])
        .arg(&link).arg(&root).output().unwrap();
    assert!(output.status.success(), "could not create test junction");
    assert!(Guard::acquire(&link).is_err());
}

#[test]
fn child_lock() {
    let Ok(root) = std::env::var("EARDROP_GUARD_CHILD_ROOT") else { return; };
    let expected = std::env::var("EARDROP_GUARD_CHILD_EXPECT").unwrap();
    let acquired = Guard::acquire(Path::new(&root)).is_ok();
    assert_eq!(acquired, expected == "ok");
}

#[test]
fn root_lock_is_enforced_across_processes_and_released_on_drop() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().to_path_buf();
    let guard = Guard::acquire(&root).unwrap();
    let child = |expected| Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_lock"]).env("EARDROP_GUARD_CHILD_ROOT", &root)
        .env("EARDROP_GUARD_CHILD_EXPECT", expected).status().unwrap().success();
    assert!(child("blocked"));
    drop(guard);
    assert!(child("ok"));
}
