use eardrop_process_experiment::{
    save::{save, SaveError},
    Processed,
};
use serde_json::json;
use std::{fs, sync::atomic::AtomicBool};
fn result() -> Processed {
    Processed {
        transcript: json!({"text":"합성 내용"}),
        markdown: "합성 md".into(),
        csv: "합성 csv".into(),
        warnings: vec![],
    }
}
#[test]
fn writes_three_documents_and_refuses_existing_target() {
    let d = tempfile::tempdir().unwrap();
    let c = AtomicBool::new(false);
    let path = save(&result(), d.path(), "recording-1", &c).unwrap();
    assert_eq!(
        fs::read_to_string(path.join("minutes.md")).unwrap(),
        "합성 md"
    );
    assert_eq!(
        fs::read_to_string(path.join("minutes.csv")).unwrap(),
        "합성 csv"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &fs::read(path.join("transcript.json")).unwrap()
        )
        .unwrap(),
        json!({"text":"합성 내용"})
    );
    assert_eq!(
        save(&result(), d.path(), "recording-1", &c).unwrap_err(),
        SaveError::Exists
    );
    assert_eq!(
        fs::read_to_string(path.join("minutes.md")).unwrap(),
        "합성 md"
    );
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}
#[test]
fn cancelled_and_invalid_names_do_not_change_existing_data() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("old"), b"preserve").unwrap();
    assert_eq!(
        save(&result(), d.path(), "new", &AtomicBool::new(true)).unwrap_err(),
        SaveError::Cancelled
    );
    for name in ["", ".", "..", "../old", "a/b", "/old"] {
        assert_eq!(
            save(&result(), d.path(), name, &AtomicBool::new(false)).unwrap_err(),
            SaveError::InvalidName
        );
    }
    assert_eq!(fs::read(d.path().join("old")).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}
#[test]
fn save_failure_preserves_existing_files() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("old"), b"preserve").unwrap();
    assert_eq!(
        save(
            &result(),
            &d.path().join("absent"),
            "new",
            &AtomicBool::new(false)
        )
        .unwrap_err(),
        SaveError::Io
    );
    assert_eq!(fs::read(d.path().join("old")).unwrap(), b"preserve");
}
