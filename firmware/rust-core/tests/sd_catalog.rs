#[allow(dead_code)]
#[path = "../../rust-device/src/queue.rs"]
mod queue;
#[path = "../../rust-device/src/sd_catalog.rs"]
mod sd_catalog;

#[test]
fn old_and_sent_recordings_are_visible_and_read_without_mutation() {
    let root = std::env::temp_dir().join(format!("eardrop-sd-catalog-{}", std::process::id()));
    let folder = root.join("rec/2025/12");
    std::fs::create_dir_all(&folder).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    let _cleanup = Cleanup(root.clone());
    for n in 0..13 {
        std::fs::write(folder.join(format!("{n:02}-p.wav")), [11, 22, 33]).unwrap();
        std::fs::write(folder.join(format!("{n:02}-p.json")), format!(
            r#"{{"recording_id":"id{n}","mode":"personal","start":"2025-12-01T01:00:00+09:00","duration_s":2}}"#
        )).unwrap();
    }
    std::fs::write(folder.join("00-p.sent"), "1").unwrap();
    let first = sd_catalog::list(&root, "").unwrap();
    assert_eq!(first["recordings"].as_array().unwrap().len(), 12);
    assert_eq!(first["recordings"][0]["state"], "sent");
    let rest = sd_catalog::list(&root, first["next"].as_str().unwrap()).unwrap();
    assert_eq!(rest["recordings"][0]["id"], "id12");
    assert_eq!(rest["next"], serde_json::Value::Null);
    assert_eq!(sd_catalog::chunk(&root, "rec/2025/12/00-p", "id0", 3, 1).unwrap()["hex"], "1621");
    assert!(sd_catalog::chunk(&root, "rec/2025/12/00-p", "wrong", 3, 1).is_err());
    assert!(sd_catalog::chunk(&root, "../config", "id0", 3, 1).is_err());
    assert_eq!(std::fs::read(folder.join("00-p.wav")).unwrap(), [11, 22, 33]);
    assert!(folder.join("00-p.sent").exists());
    let original = std::fs::read(folder.join("00-p.json")).unwrap();
    assert!(sd_catalog::rename(&root, "rec/2025/12/00-p", "wrong", "새 제목").is_err());
    sd_catalog::rename(&root, "rec/2025/12/00-p", "id0", "첫 녹음").unwrap();
    std::fs::rename(folder.join("00-p.title"), folder.join("00-p.title.bak")).unwrap();
    assert_eq!(sd_catalog::list(&root, "").unwrap()["recordings"][0]["title"], "첫 녹음");
    sd_catalog::rename(&root, "rec/2025/12/00-p", "id0", "새 제목").unwrap();
    assert_eq!(sd_catalog::list(&root, "").unwrap()["recordings"][0]["title"], "새 제목");
    assert_eq!(std::fs::read(folder.join("00-p.json")).unwrap(), original);
    assert!(sd_catalog::delete(&root, "rec/2025/12/00-p", "wrong").is_err());
    let base = "rec/2025/12/00-p";
    std::fs::write(root.join(format!("{base}.wav")), [0u8; 44]).unwrap();
    assert!(sd_catalog::complete_usb_copy(&root, base, "wrong", 44).is_err());
    assert!(sd_catalog::complete_usb_copy(&root, base, "id0", 43).is_err());
    assert!(root.join(format!("{base}.wav")).exists());
    sd_catalog::complete_usb_copy(&root, base, "id0", 44).unwrap();
    assert!(!folder.join("00-p.wav").exists());
    assert!(!folder.join("00-p.sent").exists());
    assert_eq!(sd_catalog::list(&root, "").unwrap()["recordings"][0]["id"], "id1");
}
