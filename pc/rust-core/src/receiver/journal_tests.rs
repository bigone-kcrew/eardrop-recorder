use super::*;
use std::{
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

const AUDIO: &[u8] = b"synthetic journal recording";

fn metadata() -> Value {
    json!({"recording_id":"sample", "sha256": format!("{:x}", Sha256::digest(AUDIO)),
           "total_bytes":AUDIO.len(), "time_valid":false})
}

#[test]
fn child_publishes_fixture() {
    let Some(root) = std::env::var_os("EARDROP_TEST_STORE") else {
        return;
    };
    let recv = Receiver::new_for_synthetic_store(Path::new(&root)).unwrap();
    let meta = metadata();
    let start = recv.start("personal", "fixture-token", &meta);
    let uid = start.body["upload_id"].as_str().unwrap();
    assert_eq!(
        recv.put("personal", "fixture-token", uid, 0, AUDIO).status,
        200
    );
    assert_eq!(
        recv.finish(
            "personal",
            "fixture-token",
            uid,
            meta["sha256"].as_str().unwrap()
        )
        .status,
        200
    );
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn killing_at_each_publish_boundary_recovers_exactly_one_catalog_row() {
    for phase in [
        "intent",
        "metadata",
        "wav",
        "registered",
        "part_removed",
        "journal_removed",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("tokens.json"),
            json!([{
                "mode":"personal", "sha256":format!("{:x}",Sha256::digest(b"fixture-token"))
            }])
            .to_string(),
        )
        .unwrap();
        let ready = root.join("ready");
        let mut child = ChildGuard(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "receiver::journal_tests::child_publishes_fixture",
                ])
                .env("EARDROP_TEST_STORE", root)
                .env("EARDROP_TEST_PHASE", phase)
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(30);
        while !ready.is_file() {
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "child missed phase {phase}"
            );
            assert!(Instant::now() < deadline, "timed out at {phase}");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(Receiver::new_for_synthetic_store(root).is_err());
        child.0.kill().unwrap();
        child.0.wait().unwrap();

        let published = root.join("personal/sample.json");
        if phase == "metadata" {
            let original = fs::read(&published).unwrap();
            fs::write(&published, b"unrelated metadata").unwrap();
            assert!(Receiver::new_for_synthetic_store(root).is_err());
            assert_eq!(fs::read(&published).unwrap(), b"unrelated metadata");
            assert!(root
                .join(".partial")
                .join(format!("{}.part", upload_id("personal", "sample")))
                .exists());
            fs::write(&published, original).unwrap();
        }
        if phase == "wav" {
            let path = root.join("personal/sample.wav");
            fs::remove_file(&path).unwrap();
            fs::write(&path, b"unrelated audio").unwrap();
            assert!(Receiver::new_for_synthetic_store(root).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"unrelated audio");
            assert_eq!(
                fs::read(
                    root.join(".partial")
                        .join(format!("{}.part", upload_id("personal", "sample")))
                )
                .unwrap(),
                AUDIO
            );
            fs::remove_file(&path).unwrap();
        }
        // Opening the dedicated store alone must complete a journaled upload.
        let _owner = Receiver::new_for_synthetic_store(root).unwrap();
        let db = Connection::open(root.join("catalog.sqlite3")).unwrap();
        let saved = fs::read(root.join("personal/sample.wav")).unwrap();
        assert_eq!(saved, AUDIO, "phase {phase}");
        let meta: Value =
            serde_json::from_slice(&fs::read(root.join("personal/sample.json")).unwrap()).unwrap();
        let (rows, stored): (i64, String) = db
            .query_row("SELECT count(*), meta FROM recordings", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(rows, 1, "phase {phase}");
        assert_eq!(serde_json::from_str::<Value>(&stored).unwrap(), meta);
        assert!(meta["received_at"].is_string());
        assert_eq!(fs::read_dir(root.join(".partial")).unwrap().count(), 0);
    }
}
