use eardrop_compat::inspect;
use rusqlite::Connection;
use std::fs;
use tempfile::tempdir;

#[test]
fn reads_existing_layout_without_modifying_files() {
    let root = tempdir().unwrap();
    let p = root.path();
    fs::create_dir(p.join("tls")).unwrap();
    fs::write(p.join("settings.json"), br#"{"llm_key":"secret","ui_port":8765}"#).unwrap();
    fs::write(p.join("tokens.json"), br#"[{"label":"device","mode":"meeting","sha256":"hash"}]"#).unwrap();
    fs::write(p.join("tls/server.crt"), b"-----BEGIN CERTIFICATE-----\nYWJj\n-----END CERTIFICATE-----\n").unwrap();
    fs::write(p.join("tls/server.key"), b"private-key").unwrap();
    let db = Connection::open(p.join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY, mode TEXT, start_iso TEXT, duration_s REAL, wav_path TEXT, status TEXT, error TEXT, meta TEXT, out_dir TEXT DEFAULT ''); INSERT INTO recordings VALUES ('test','meeting','2026-01-01',1,'file.wav','received','','{}','');").unwrap();
    drop(db);
    let files = ["settings.json", "tokens.json", "tls/server.crt", "tls/server.key", "library.db"];
    let before: Vec<_> = files.iter().map(|f| fs::read(p.join(f)).unwrap()).collect();
    let info = inspect(p).unwrap();
    assert_eq!(info.recordings, 1);
    assert_eq!(info.tokens, 1);
    assert_eq!(info.ui_port, 8765);
    assert_eq!(info.certificate_sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    for (i, file) in files.iter().enumerate() { assert_eq!(before[i], fs::read(p.join(file)).unwrap()); }
    assert!(!format!("{info:?}").contains("secret"));
}

#[test]
fn missing_pair_or_corrupt_json_fails_closed() {
    let root = tempdir().unwrap();
    let p = root.path();
    fs::create_dir(p.join("tls")).unwrap();
    fs::write(p.join("settings.json"), b"{}").unwrap();
    fs::write(p.join("tokens.json"), b"bad-json").unwrap();
    assert!(inspect(p).is_err());
    assert_eq!(fs::read(p.join("tokens.json")).unwrap(), b"bad-json");
    fs::write(p.join("tokens.json"), b"[]").unwrap();
    fs::write(p.join("tls/server.crt"), b"-----BEGIN CERTIFICATE-----\nYWJj\n-----END CERTIFICATE-----\n").unwrap();
    assert!(inspect(p).is_err());
    assert!(!p.join("tls/server.key").exists());
    assert!(!p.join("library.db").exists());
}
