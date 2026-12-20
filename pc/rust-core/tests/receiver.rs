#![cfg(feature = "synthetic-receiver-tests")]
use eardrop_compat::receiver::Receiver;
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use tempfile::tempdir;

#[test]
fn synthetic_receivers_cannot_share_one_storage_root() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("recordings");
    let token = dir.path().join("tokens.json");
    let db = dir.path().join("library.db");
    let first = Receiver::new_for_synthetic_fixtures(root.clone(), token.clone(), db.clone()).unwrap();
    assert!(Receiver::new_for_synthetic_fixtures(root.clone(), token.clone(), db.clone()).is_err());
    drop(first);
    assert!(Receiver::new_for_synthetic_fixtures(root, token, db).is_ok());
}

fn fixture(p: &Path) -> Receiver {
    fs::write(p.join("tokens.json"), json!([
        {"mode":"personal","sha256":format!("{:x}", Sha256::digest(b"secret"))},
        {"mode":"meeting","sha256":format!("{:x}", Sha256::digest(b"other"))}
    ]).to_string()).unwrap();
    let db = Connection::open(p.join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY, mode TEXT, start_iso TEXT, duration_s REAL, wav_path TEXT, status TEXT, error TEXT, meta TEXT, out_dir TEXT DEFAULT '');").unwrap();
    drop(db);
    Receiver::new_for_synthetic_fixtures(p.join("recordings"), p.join("tokens.json"), p.join("library.db")).unwrap()
}
fn meta() -> Value {
    json!({"recording_id":"abc", "sha256": format!("{:x}", Sha256::digest(b"test audio")), "total_bytes":10,
           "mode":"personal", "start":"2026-12-01T10:00:00+09:00", "duration_s":2.0, "time_valid":true})
}

#[test]
fn upload_size_and_reserved_capacity_are_limited_without_deleting_existing_parts() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let mut m = meta();
    m["total_bytes"] = json!(1_u64 << 30 | 1);
    assert_eq!(recv.start("personal", "secret", &m).status, 413);
    for i in 0..4 {
        m["recording_id"] = json!(format!("reserved-{i}"));
        m["total_bytes"] = json!(1_u64 << 30);
        assert_eq!(recv.start("personal", "secret", &m).status, 200);
    }
    m["recording_id"] = json!("excess");
    m["total_bytes"] = json!(1);
    assert_eq!(recv.start("personal", "secret", &m).status, 507);
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(), 8);
}

#[test]
fn orphan_partial_refuses_new_upload_without_deleting_it() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let orphan = dir.path().join("recordings/.partial/orphan.part");
    fs::write(&orphan, b"keep").unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read(orphan).unwrap(), b"keep");
}

#[test]
fn stale_partial_is_preserved_and_can_be_resumed() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test ").status, 200);
    let state_path = dir.path().join(format!("recordings/.partial/{uid}.json"));
    let mut state: Value = serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
    state["updated_at"] = json!("2000-01-01T00:00:00Z");
    fs::write(&state_path, state.to_string()).unwrap();
    let mut fresh = meta(); fresh["recording_id"] = json!("fresh");
    assert_eq!(recv.start("personal", "secret", &fresh).status, 200);
    assert_eq!(recv.start("personal", "secret", &meta()).body["offset"], 5);
    assert_eq!(fs::read(dir.path().join(format!("recordings/.partial/{uid}.part"))).unwrap(), b"test ");
}

#[test]
fn quarantine_failure_keeps_part_and_can_retry() {
    let dir=tempdir().unwrap(); let recv=fixture(dir.path());
    let uid=recv.start("personal","secret",&meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal","secret",&uid,0,b"bad bytes!").status,200);
    let quarantine=dir.path().join("recordings/.quarantine"); fs::write(&quarantine,b"block").unwrap();
    assert_eq!(recv.finish("personal","secret",&uid,meta()["sha256"].as_str().unwrap()).status,503);
    assert_eq!(fs::read(dir.path().join(format!("recordings/.partial/{uid}.part"))).unwrap(),b"bad bytes!");
    fs::remove_file(quarantine).unwrap();
    assert_eq!(recv.start("personal","secret",&meta()).body["offset"],0);
    let badsha=format!("{:x}",Sha256::digest(b"bad bytes!"));
    assert_eq!(fs::read(dir.path().join(format!("recordings/.quarantine/{uid}-{badsha}.bad"))).unwrap(),b"bad bytes!");
}

#[test]
fn quarantine_recovers_interruption_after_link_and_after_part_removal() {
    for remove_part in [false,true] {
        let dir=tempdir().unwrap(); let recv=fixture(dir.path());
        let uid=recv.start("personal","secret",&meta()).body["upload_id"].as_str().unwrap().to_owned();
        assert_eq!(recv.put("personal","secret",&uid,0,b"bad bytes!").status,200);
        let state_path=dir.path().join(format!("recordings/.partial/{uid}.json"));
        let part=dir.path().join(format!("recordings/.partial/{uid}.part"));
        let badsha=format!("{:x}",Sha256::digest(b"bad bytes!"));
        let mut state: Value=serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
        state["quarantine_sha256"]=json!(badsha); fs::write(&state_path,state.to_string()).unwrap();
        let quarantine=dir.path().join("recordings/.quarantine"); fs::create_dir(&quarantine).unwrap();
        let target=quarantine.join(format!("{uid}-{badsha}.bad")); fs::hard_link(&part,&target).unwrap();
        if remove_part { fs::remove_file(part).unwrap(); }
        assert_eq!(recv.start("personal","secret",&meta()).body["offset"],0);
        assert_eq!(fs::read(target).unwrap(),b"bad bytes!");
    }
}

#[test]
fn quarantine_collision_never_deletes_a_different_partial() {
    let dir=tempdir().unwrap(); let recv=fixture(dir.path());
    let uid=recv.start("personal","secret",&meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal","secret",&uid,0,b"bad bytes!").status,200);
    let state_path=dir.path().join(format!("recordings/.partial/{uid}.json"));
    let part=dir.path().join(format!("recordings/.partial/{uid}.part"));
    let badsha=format!("{:x}",Sha256::digest(b"bad bytes!"));
    let mut state: Value=serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
    state["quarantine_sha256"]=json!(badsha); fs::write(&state_path,state.to_string()).unwrap();
    let quarantine=dir.path().join("recordings/.quarantine"); fs::create_dir(&quarantine).unwrap();
    let target=quarantine.join(format!("{uid}-{badsha}.bad")); fs::copy(&part,&target).unwrap();
    fs::write(&part,b"new bytes!").unwrap();
    assert_eq!(recv.start("personal","secret",&meta()).status,503);
    assert_eq!(fs::read(part).unwrap(),b"new bytes!");
    assert_eq!(fs::read(target).unwrap(),b"bad bytes!");
}

#[test]
fn partial_count_limit_preserves_resume_and_authenticates_first() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let original = recv.start("personal", "secret", &meta());
    assert_eq!(original.status, 200);
    let partial = dir.path().join("recordings/.partial");
    for i in 0..127 {
        let uid = format!("{i:032x}");
        fs::write(partial.join(format!("{uid}.json")), b"{\"total\":1}").unwrap();
        fs::write(partial.join(format!("{uid}.part")), b"").unwrap();
    }
    let mut m = meta(); m["recording_id"] = json!("new-recording");
    assert_eq!(recv.start("personal", "wrong", &m).status, 401);
    assert_eq!(recv.start("personal", "secret", &m).status, 507);
    assert_eq!(recv.start("personal", "secret", &meta()).body["upload_id"], original.body["upload_id"]);
    assert_eq!(fs::read_dir(partial).unwrap().count(), 256);
}

#[test]
fn oversized_token_file_fails_closed() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    fs::write(dir.path().join("tokens.json"), vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn symlinked_token_file_is_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let path = dir.path().join("tokens.json");
    let outside = dir.path().join("outside.json");
    fs::rename(&path, &outside).unwrap();
    symlink(&outside, &path).unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(), 0);
}

#[cfg(any(unix, windows))]
#[test]
fn symlinked_database_file_fails_without_losing_audio() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_file as symlink;
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    let db = dir.path().join("library.db");
    let outside = dir.path().join("outside.db");
    fs::rename(&db, &outside).unwrap();
    symlink(&outside, &db).unwrap();
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 503);
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
    let db = Connection::open(outside).unwrap();
    assert_eq!(db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn invalid_catalog_sidecars_are_preserved_until_registration_can_retry() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let start = recv.start("personal", "secret", &meta());
    let uid = start.body["upload_id"].as_str().unwrap();
    assert_eq!(recv.put("personal", "secret", uid, 0, b"test audio").status, 200);
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = dir.path().join(format!("library.db{suffix}"));
        fs::create_dir(&sidecar).unwrap();
        assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 503);
        assert!(sidecar.is_dir());
        assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
        fs::remove_dir(sidecar).unwrap();
    }
    assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 200);
}

#[cfg(windows)]
#[test]
fn symlinked_token_file_is_not_followed() {
    use std::os::windows::fs::symlink_file;
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let path = dir.path().join("tokens.json");
    let outside = dir.path().join("outside.json");
    fs::rename(&path, &outside).unwrap();
    symlink_file(&outside, &path).expect("test requires Windows symbolic-link permission");
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(), 0);
}
#[test]
fn resume_after_restart_and_repeat_completion_are_idempotent() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let start = recv.start("personal", "secret", &meta());
    assert_eq!(start.status, 200);
    let uid = start.body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test ").body["received"], 5);
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test ").body["received"], 5);
    drop(recv);
    let recv = Receiver::new_for_synthetic_fixtures(dir.path().join("recordings"), dir.path().join("tokens.json"), dir.path().join("library.db")).unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).body["offset"], 5);
    assert_eq!(recv.put("personal", "secret", &uid, 5, b"audio").body["received"], 10);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_eq!(recv.start("personal", "secret", &meta()).body["done"], true);
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
    let db = Connection::open(dir.path().join("library.db")).unwrap();
    assert_eq!(db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}
#[test]
fn wrong_auth_bad_ids_conflicting_offsets_and_hashes_fail_safely() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    assert_eq!(recv.start("personal", "wrong", &meta()).status, 401);
    assert_eq!(recv.start("personal", "other", &meta()).status, 403);
    let mut bad = meta(); bad["recording_id"] = json!("../outside");
    assert_eq!(recv.start("personal", "secret", &bad).status, 400);
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 2, b"x").status, 409);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 409);
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"bad bytes!").status, 200);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 422);
    assert!(!dir.path().join("recordings/personal/abc.wav").exists());
    let badsha = format!("{:x}",Sha256::digest(b"bad bytes!"));
    assert_eq!(fs::read(dir.path().join(format!("recordings/.quarantine/{uid}-{badsha}.bad"))).unwrap(), b"bad bytes!");
    assert_eq!(recv.start("personal", "secret", &meta()).body["offset"], 0);
}

#[test]
fn missing_device_clock_gets_receive_time() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let mut m = meta(); m["time_valid"] = json!(false);
    let uid = recv.start("personal", "secret", &m).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    assert_eq!(recv.finish("personal", "secret", &uid, m["sha256"].as_str().unwrap()).status, 200);
    let saved: Value = serde_json::from_slice(&fs::read(dir.path().join("recordings/personal/abc.json")).unwrap()).unwrap();
    assert!(!saved["received_at"].as_str().unwrap().is_empty());
}

#[test]
fn restart_recovers_wav_moved_before_done_state() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    fs::create_dir_all(dir.path().join("recordings/personal")).unwrap();
    fs::write(dir.path().join("recordings/personal/abc.json"), meta().to_string()).unwrap();
    fs::rename(dir.path().join(format!("recordings/.partial/{uid}.part")), dir.path().join("recordings/personal/abc.wav")).unwrap();
    drop(recv);
    let recv = Receiver::new_for_synthetic_fixtures(dir.path().join("recordings"), dir.path().join("tokens.json"), dir.path().join("library.db")).unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).body["done"], true);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
}

#[test]
fn corrupted_partial_state_is_not_overwritten() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test ").status, 200);
    let state = dir.path().join(format!("recordings/.partial/{uid}.json"));
    fs::write(&state, b"broken").unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read(state).unwrap(), b"broken");
    assert_eq!(fs::read(dir.path().join(format!("recordings/.partial/{uid}.part"))).unwrap(), b"test ");
}

#[test]
fn simultaneous_retries_on_one_receiver_do_not_duplicate_bytes() {
    let dir = tempdir().unwrap();
    let recv = std::sync::Arc::new(fixture(dir.path()));
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    let a = recv.clone(); let b = recv.clone(); let ua = uid.clone(); let ub = uid.clone();
    let first = std::thread::spawn(move || a.put("personal", "secret", &ua, 0, b"test "));
    let second = std::thread::spawn(move || b.put("personal", "secret", &ub, 0, b"test "));
    assert_eq!(first.join().unwrap().body["received"], 5);
    assert_eq!(second.join().unwrap().body["received"], 5);
    assert_eq!(fs::read(dir.path().join(format!("recordings/.partial/{uid}.part"))).unwrap(), b"test ");
}

#[test]
fn finish_retry_recovers_after_file_move_interruption() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    fs::create_dir_all(dir.path().join("recordings/personal")).unwrap();
    fs::write(dir.path().join("recordings/personal/abc.json"), meta().to_string()).unwrap();
    fs::rename(dir.path().join(format!("recordings/.partial/{uid}.part")), dir.path().join("recordings/personal/abc.wav")).unwrap();
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
}

#[test]
fn reads_python_partial_state_format() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = "0123456789abcdef0123456789abcdef";
    let state = json!({"mode":"personal", "rid":"abc", "sha256":meta()["sha256"], "total":10, "done":false, "meta":meta()});
    fs::write(dir.path().join(format!("recordings/.partial/{uid}.json")), state.to_string()).unwrap();
    fs::write(dir.path().join(format!("recordings/.partial/{uid}.part")), b"test ").unwrap();
    let resumed = recv.start("personal", "secret", &meta());
    assert_eq!(resumed.body["upload_id"], uid);
    assert_eq!(resumed.body["offset"], 5);
    assert_eq!(recv.put("personal", "secret", uid, 5, b"audio").status, 200);
    assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 200);
}

#[test]
fn conflicting_hash_is_rejected_but_same_id_in_other_mode_is_distinct() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let first = recv.start("personal", "secret", &meta());
    assert_eq!(first.status, 200);
    let mut conflicting = meta(); conflicting["sha256"] = json!("f".repeat(64));
    assert_eq!(recv.start("personal", "secret", &conflicting).status, 409);
    let second = recv.start("meeting", "other", &meta());
    assert_eq!(second.status, 200);
    assert_ne!(first.body["upload_id"], second.body["upload_id"]);
    for (mode, token, response) in [("personal", "secret", first), ("meeting", "other", second)] {
        let uid = response.body["upload_id"].as_str().unwrap();
        assert_eq!(recv.put(mode, token, uid, 0, b"test audio").status, 200);
        assert_eq!(recv.finish(mode, token, uid, meta()["sha256"].as_str().unwrap()).status, 200);
    }
    let db = Connection::open(dir.path().join("library.db")).unwrap();
    assert_eq!(db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
    assert_eq!(db.query_row("SELECT mode FROM recordings WHERE rid='meeting-abc'", [], |r| r.get::<_, String>(0)).unwrap(), "meeting");
}

#[test]
fn prefixed_recording_id_remains_distinct_from_another_recordings_list_key() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let db = Connection::open(dir.path().join("library.db")).unwrap();
    for (mode, token, rid) in [
        ("personal", "secret", "abc"),
        ("meeting", "other", "abc"),
        ("meeting", "other", "meeting-abc"),
    ] {
        let mut m = meta();
        m["recording_id"] = json!(rid);
        let start = recv.start(mode, token, &m);
        let uid = start.body["upload_id"].as_str().unwrap();
        assert_eq!(recv.put(mode, token, uid, 0, b"test audio").status, 200);
        assert_eq!(recv.finish(mode, token, uid, m["sha256"].as_str().unwrap()).status, 200);
        let path = dir.path().join("recordings").join(mode).join(format!("{rid}.wav"));
        let count: u64 = db.query_row("SELECT COUNT(*) FROM recordings WHERE wav_path=?1",
            [path.to_str().unwrap()], |row| row.get(0)).unwrap();
        assert_eq!(count, 1, "acknowledged recording should appear once");
    }
}

#[test]
fn a_conflicting_catalog_entry_survives_finish_without_a_false_ack() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let db = Connection::open(dir.path().join("library.db")).unwrap();
    db.execute("INSERT INTO recordings (rid,mode,status,wav_path,meta,out_dir)
        VALUES ('abc','personal','done','saved.wav',?1,'previous-result')", [meta().to_string()]).unwrap();
    let start = recv.start("personal", "secret", &meta());
    let uid = start.body["upload_id"].as_str().unwrap();
    assert_eq!(recv.put("personal", "secret", uid, 0, b"test audio").status, 200);
    assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 503);
    assert_eq!(recv.start("personal", "secret", &meta()).status, 503);
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(), b"test audio");
    let saved: String = db.query_row("SELECT out_dir FROM recordings WHERE rid='abc' AND status='done'",
        [], |row| row.get(0)).unwrap();
    assert_eq!(saved, "previous-result");
    let wav = dir.path().join("recordings/personal/abc.wav");
    let mut wrong = meta();
    wrong["sha256"] = json!("0".repeat(64));
    db.execute("UPDATE recordings SET wav_path=?1, meta=?2", [wav.to_str().unwrap(), &wrong.to_string()]).unwrap();
    assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 503);
    db.execute("UPDATE recordings SET meta=?1", [meta().to_string()]).unwrap();
    assert_eq!(recv.finish("personal", "secret", uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM recordings WHERE status='done' AND out_dir='previous-result'",
        [], |row| row.get::<_, u64>(0)).unwrap(), 1);
}

#[test]
fn preflight_authentication_does_not_mutate_uploads() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    assert_eq!(recv.check("personal", "bad").unwrap().status, 401);
    assert_eq!(recv.check("personal", "other").unwrap().status, 403);
    assert!(recv.check("personal", "secret").is_none());
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(), 0);
}

#[test]
fn recovery_rejects_truncated_or_corrupted_final_wav_without_discarding_state() {
    for damaged in [b"short".as_slice(), b"bad audio!".as_slice()] {
        let dir = tempdir().unwrap();
        let recv = fixture(dir.path());
        let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
        assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
        let folder = dir.path().join("recordings/personal");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("abc.json"), meta().to_string()).unwrap();
        fs::rename(dir.path().join(format!("recordings/.partial/{uid}.part")), folder.join("abc.wav")).unwrap();
        fs::write(folder.join("abc.wav"), damaged).unwrap();
        let state_path = dir.path().join(format!("recordings/.partial/{uid}.json"));
        let state_before = fs::read(&state_path).unwrap();
        let meta_before = fs::read(folder.join("abc.json")).unwrap();
        assert_ne!(recv.start("personal", "secret", &meta()).status, 200);
        assert_ne!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
        assert_eq!(fs::read(&state_path).unwrap(), state_before);
        assert_eq!(fs::read(folder.join("abc.json")).unwrap(), meta_before);
        assert_eq!(fs::read(folder.join("abc.wav")).unwrap(), damaged);
        let db = Connection::open(dir.path().join("library.db")).unwrap();
        assert_eq!(db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        drop(db);
        fs::write(folder.join("abc.wav"), b"test audio").unwrap();
        assert_eq!(recv.start("personal", "secret", &meta()).body["done"], true);
    }
}

#[test]
fn completed_retry_rejects_modified_wav_and_preserves_it() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    let wav = dir.path().join("recordings/personal/abc.wav");
    fs::write(&wav, b"bad audio!").unwrap();
    assert_ne!(recv.start("personal", "secret", &meta()).status, 200);
    assert_ne!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert_ne!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    assert_eq!(fs::read(wav).unwrap(), b"bad audio!");
}

#[test]
fn retry_acknowledges_a_recording_moved_to_pc_recovery() {
    let dir = tempdir().unwrap();
    let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    assert_eq!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    let mode = dir.path().join("recordings/personal");
    fs::create_dir(mode.join(".deleted")).unwrap();
    fs::rename(mode.join("abc.wav"), mode.join(".deleted/abc.wav")).unwrap();
    assert_eq!(recv.start("personal", "secret", &meta()).body["done"], true);
    assert!(!mode.join("abc.wav").exists());
}

#[test]
fn bad_finish_hash_does_not_delete_partial_recording() {
    let dir = tempdir().unwrap(); let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test ").status, 200);
    let state = dir.path().join(format!("recordings/.partial/{uid}.json"));
    let part = dir.path().join(format!("recordings/.partial/{uid}.part"));
    let before = fs::read(&state).unwrap();
    assert_eq!(recv.finish("personal", "secret", &uid, &"f".repeat(64)).status, 422);
    assert_eq!(fs::read(&state).unwrap(), before);
    assert_eq!(fs::read(part).unwrap(), b"test ");
}

#[test]
fn inconsistent_done_state_never_acknowledges_an_unverified_file() {
    let dir = tempdir().unwrap(); let recv = fixture(dir.path());
    let uid = recv.start("personal", "secret", &meta()).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    let state_path = dir.path().join(format!("recordings/.partial/{uid}.json"));
    let mut state: Value = serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
    state["done"] = json!(true);
    fs::write(&state_path, state.to_string()).unwrap();
    let part = dir.path().join(format!("recordings/.partial/{uid}.part"));
    assert_ne!(recv.start("personal", "secret", &meta()).status, 200);
    assert_ne!(recv.put("personal", "secret", &uid, 0, b"test audio").status, 200);
    assert_ne!(recv.finish("personal", "secret", &uid, meta()["sha256"].as_str().unwrap()).status, 200);
    assert!(state_path.exists());
    assert_eq!(fs::read(part).unwrap(), b"test audio");
}

#[test]
fn orphan_metadata_is_not_overwritten_by_a_new_upload() {
    let dir = tempdir().unwrap(); let recv = fixture(dir.path());
    let folder = dir.path().join("recordings/personal");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("abc.json");
    fs::write(&path, b"orphan metadata").unwrap();
    assert_ne!(recv.start("personal", "secret", &meta()).status, 200);
    assert_eq!(fs::read(path).unwrap(), b"orphan metadata");
}
