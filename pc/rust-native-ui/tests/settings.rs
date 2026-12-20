use eardrop_native_prototype::{settings::{SettingsStore, SETTINGS_FILENAME}, state::Provider};
use std::fs;

#[test]
fn separate_atomic_settings_roundtrip_preserves_other_files_and_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let old = temp.path().join("settings.json");
    fs::write(&old, b"old-data-must-not-change").unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    assert!(!temp.path().join(SETTINGS_FILENAME).exists());
    store.data.output_dir = "fictional-output".into();
    store.data.draft.select_provider(Provider::Exaone);
    store.data.draft.key = "test-secret".into();
    store.data.header_name = "X-Api-Key".into();
    store.data.header_value = "test-header-secret".into();
    store.save().unwrap();
    assert_eq!(fs::read(&old).unwrap(), b"old-data-must-not-change");
    let loaded = SettingsStore::open(temp.path()).unwrap();
    assert_eq!(loaded.data.output_dir, "fictional-output");
    assert_eq!(loaded.data.draft.key, "test-secret");
    assert_eq!(loaded.data.header_value, "test-header-secret");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
}

#[test]
fn invalid_or_changed_settings_are_never_overwritten() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(SETTINGS_FILENAME);
    fs::write(&path, b"bad-json").unwrap();
    assert!(SettingsStore::open(temp.path()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"bad-json");
    fs::remove_file(&path).unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    fs::write(&path, b"external-change").unwrap();
    assert!(store.save().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"external-change");
}

#[test]
fn invalid_timeout_and_port_cannot_be_saved() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    store.data.llm_timeout = 0;
    assert!(store.save().is_err());
    assert!(!temp.path().join(SETTINGS_FILENAME).exists());
    store.data.llm_timeout = 180;
    store.data.ingest_port = 22;
    assert!(store.save().is_err());
    assert!(!temp.path().join(SETTINGS_FILENAME).exists());
}

#[test]
fn concurrent_save_lock_prevents_overwriting_another_writer() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    fs::write(temp.path().join(".settings-write.lock"), b"").unwrap();
    assert!(store.save().is_err());
    assert!(!temp.path().join(SETTINGS_FILENAME).exists());
}

#[test]
fn unsupported_existing_values_block_load_instead_of_being_reset() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(SETTINGS_FILENAME);
    let bytes = br#"{"stt_model":"future-model"}"#;
    fs::write(&path, bytes).unwrap();
    assert!(SettingsStore::open(temp.path()).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn stale_writer_cannot_overwrite_newer_settings() {
    let temp = tempfile::tempdir().unwrap();
    let mut first = SettingsStore::open(temp.path()).unwrap();
    let mut second = SettingsStore::open(temp.path()).unwrap();
    first.data.output_dir = "first".into();
    first.save().unwrap();
    second.data.output_dir = "second".into();
    assert!(second.save().is_err());
    assert_eq!(SettingsStore::open(temp.path()).unwrap().data.output_dir, "first");
}

#[test]
fn invalid_nested_setting_does_not_leak_secret_or_change_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(SETTINGS_FILENAME);
    let bytes = br#"{"draft":{"future_key":"example-secret"}}"#;
    fs::write(&path, bytes).unwrap();
    let error = match SettingsStore::open(temp.path()) { Err(e) => e, Ok(_) => panic!("must reject") };
    assert!(!error.to_string().contains("example-secret"));
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn provider_credentials_survive_a_reload_and_remain_separate() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    store.data.draft.key = "local-secret".into();
    store.data.draft.select_provider(Provider::Exaone);
    store.data.draft.key = "exaone-secret".into();
    store.save().unwrap();
    let mut loaded = SettingsStore::open(temp.path()).unwrap();
    assert_eq!(loaded.data.draft.key, "exaone-secret");
    loaded.data.draft.select_provider(Provider::Custom);
    assert_eq!(loaded.data.draft.key, "local-secret");
}

#[test]
fn openrouter_uses_the_supported_provider_id() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    store.data.draft.select_provider(Provider::OpenRouter);
    store.save().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&fs::read(temp.path().join(SETTINGS_FILENAME)).unwrap()).unwrap();
    assert_eq!(json["draft"]["provider"], "openrouter");
}

#[test]
fn rejects_reserved_header_without_exposing_values() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(temp.path()).unwrap();
    store.data.header_name = "Authorization".into();
    store.data.header_value = "synthetic-secret".into();
    let error = store.save().unwrap_err().to_string();
    assert!(!error.contains("synthetic-secret"));
    assert!(!temp.path().join(SETTINGS_FILENAME).exists());
}
