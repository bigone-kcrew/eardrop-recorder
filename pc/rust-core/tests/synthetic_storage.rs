#![cfg(feature = "synthetic-receiver-tests")]
use eardrop_compat::synthetic_storage::SyntheticStorage;
use std::{fs, path::Path, process::Command};

#[test]
fn storage_child() {
    let Ok(root) = std::env::var("EARDROP_SYNTHETIC_STORAGE_ROOT") else { return; };
    let mode = std::env::var("EARDROP_SYNTHETIC_STORAGE_MODE").unwrap();
    if mode == "bypass" {
        let external = rusqlite::Connection::open(Path::new(&root).join("catalog.sqlite3")).unwrap();
        external.execute("INSERT INTO item VALUES (99)", []).unwrap();
        return;
    }
    let result = SyntheticStorage::open(Path::new(&root));
    if mode == "blocked" { assert!(result.is_err()); return; }
    let storage = result.unwrap();
    storage.connection().execute_batch("CREATE TABLE item (id INTEGER PRIMARY KEY); INSERT INTO item VALUES (42);").unwrap();
    // Deliberately exit without destructors: WAL must survive a process crash.
    std::process::exit(0);
}

fn child(root: &Path, mode: &str) -> bool {
    Command::new(std::env::current_exe().unwrap()).args(["--exact", "storage_child"])
        .env("EARDROP_SYNTHETIC_STORAGE_ROOT", root)
        .env("EARDROP_SYNTHETIC_STORAGE_MODE", mode).status().unwrap().success()
}

#[test]
fn same_storage_has_one_cooperating_owner_across_processes() {
    let temp = tempfile::tempdir().unwrap();
    let owner = SyntheticStorage::open(temp.path()).unwrap();
    assert!(child(temp.path(), "blocked"));
    drop(owner);
    assert!(SyntheticStorage::open(temp.path()).is_ok());
}

#[test]
fn committed_wal_recovers_after_process_exit() {
    let temp = tempfile::tempdir().unwrap();
    assert!(child(temp.path(), "crash"));
    let owner = SyntheticStorage::open(temp.path()).unwrap();
    let value: i64 = owner.connection().query_row("SELECT id FROM item", [], |row| row.get(0)).unwrap();
    assert_eq!(value, 42);
}

#[test]
fn nonregular_sidecar_is_rejected_without_touching_it() {
    let temp = tempfile::tempdir().unwrap();
    let sidecar = temp.path().join("catalog.sqlite3-wal");
    fs::create_dir(&sidecar).unwrap();
    assert!(SyntheticStorage::open(temp.path()).is_err());
    assert!(sidecar.is_dir());
    assert!(!temp.path().join("catalog.sqlite3").exists());
}

#[test]
fn cooperative_lock_does_not_exclude_uncooperative_sqlite_writers() {
    let temp = tempfile::tempdir().unwrap();
    let owner = SyntheticStorage::open(temp.path()).unwrap();
    owner.connection().execute_batch("CREATE TABLE item (id INTEGER PRIMARY KEY);").unwrap();
    // Demonstrates the unsupported threat: another same-user process or library
    // can ignore our directory lock and write using SQLite's own locking.
    assert!(child(temp.path(), "bypass"));
    let value: i64 = owner.connection().query_row("SELECT id FROM item", [], |row| row.get(0)).unwrap();
    assert_eq!(value, 99);
}

#[test]
fn original_is_hash_checked_and_never_replaced() {
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let owner = SyntheticStorage::open(temp.path()).unwrap();
    let original = b"synthetic original";
    let hash = format!("{:x}", Sha256::digest(original));
    assert!(owner.store_original("sample", original, &"0".repeat(64)).is_err());
    assert!(!temp.path().join("sample.wav").exists());
    owner.store_original("sample", original, &hash).unwrap();
    owner.store_original("sample", original, &hash).unwrap();
    let replacement = b"different contents";
    let replacement_hash = format!("{:x}", Sha256::digest(replacement));
    assert!(owner.store_original("sample", replacement, &replacement_hash).is_err());
    assert!(owner.store_original("../escape", original, &hash).is_err());
    assert_eq!(fs::read(temp.path().join("sample.wav")).unwrap(), original);
}

#[test]
fn staged_original_can_resume_and_incomplete_stage_is_preserved() {
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let bytes = b"synthetic original";
    let hash = format!("{:x}", Sha256::digest(bytes));
    fs::write(temp.path().join("complete.wav.pending"), bytes).unwrap();
    fs::write(temp.path().join("incomplete.wav.pending"), b"partial").unwrap();
    let owner = SyntheticStorage::open(temp.path()).unwrap();
    owner.store_original("complete", bytes, &hash).unwrap();
    assert_eq!(fs::read(temp.path().join("complete.wav")).unwrap(), bytes);
    assert!(owner.store_original("incomplete", bytes, &hash).is_err());
    assert_eq!(fs::read(temp.path().join("incomplete.wav.pending")).unwrap(), b"partial");
    assert!(!temp.path().join("incomplete.wav").exists());
}
