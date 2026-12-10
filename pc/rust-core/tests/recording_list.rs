use eardrop_compat::list_recordings;
use rusqlite::Connection;
use std::fs;
use tempfile::tempdir;

#[test]
fn list_reads_synthetic_records_without_writing_or_exposing_private_columns() {
    let root = tempdir().unwrap();
    let path = root.path().join("library.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT, mode TEXT, start_iso TEXT, duration_s REAL, wav_path TEXT, status TEXT, error TEXT, meta TEXT, out_dir TEXT); INSERT INTO recordings VALUES ('a','meeting','2026-01-01',61,'secret-path','failed','secret-error','{}','secret-output'); INSERT INTO recordings VALUES ('b','personal','2026-01-02',2,'secret-path','received','','{}','');").unwrap();
    drop(db);
    let before = fs::read(&path).unwrap();
    let result = list_recordings(root.path()).unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].mode, "personal");
    assert_eq!(result[1].duration_s, 61.0);
    assert!(!format!("{result:?}").contains("secret"));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn missing_database_and_wal_are_not_created_or_ignored() {
    let root = tempdir().unwrap();
    assert!(list_recordings(root.path()).is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    fs::write(root.path().join("library.db-wal"), b"pending").unwrap();
    assert!(list_recordings(root.path()).is_err());
    assert!(!root.path().join("library.db").exists());
}

#[test]
fn refuses_a_database_with_pending_wal_without_modifying_any_file() {
    let root = tempdir().unwrap();
    let path = root.path().join("library.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT, mode TEXT, start_iso TEXT, duration_s REAL, status TEXT);").unwrap();
    drop(db);
    let before = fs::read(&path).unwrap();
    let wal = root.path().join("library.db-wal");
    fs::write(&wal, b"pending-private-content").unwrap();
    assert!(list_recordings(root.path()).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read(wal).unwrap(), b"pending-private-content");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}
