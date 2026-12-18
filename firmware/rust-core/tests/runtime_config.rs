#[path = "../../rust-device/src/runtime_config.rs"]
mod runtime_config;
use runtime_config::Settings;

#[test]
fn default_records_locally_and_keeps_servers_separate() {
    let config:Settings=serde_json::from_str(r#"{"device_id":"dev","meeting":{"url":"https://pc.example:8443/kit","token":"meeting"},"wifi":[{"ssid":"demo","pass":"pw"}],"dual_server_buttons":true}"#).unwrap();
    assert_eq!(config.device_id, "dev");
    assert!(config.dual_server_buttons);
    assert_eq!((config.sample_rate, config.mic_gain_db), (16000, 36));
    assert_eq!(
        (&config.wifi[0].ssid[..], &config.wifi[0].pass[..]),
        ("demo", "pw")
    );
    assert_eq!(
        config.meeting.endpoint(),
        Some(("pc.example", 8443, "/kit"))
    );
    assert!(config.personal.endpoint().is_none());
}
#[test]
fn rejects_plain_http_credentials_in_url_and_invalid_fingerprints() {
    let mut server = runtime_config::Server {
        url: "".into(),
        token: "fixture".into(),
        pin: "".into(),
    };
    for invalid in [
        "http://pc.local",
        "https://user@pc.local",
        "https://pc.local/a?b",
        "https://pc.local:0",
    ] {
        server.url = invalid.into();
        assert!(server.endpoint().is_none());
    }
    server.url = "https://pc.local".into();
    server.pin = "bad".into();
    assert!(server.endpoint().is_none());
    server.pin = "aa".repeat(32);
    assert!(server.endpoint().is_some());
}

#[test]
fn default_sd_config_is_complete_and_has_no_network_targets() {
    let bytes = runtime_config::default_sd_config().unwrap();
    let cfg: Settings = serde_json::from_slice(&bytes).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(cfg.sample_rate, 16000);
    assert!(!cfg.dual_server_buttons);
    assert!(cfg.wifi.is_empty());
    assert!(cfg.personal.endpoint().is_none() && cfg.meeting.endpoint().is_none());
    assert_eq!(json["personal"]["token"], "");
}

#[test]
fn existing_config_without_button_mode_keeps_legacy_dual_servers() {
    let old: Settings = serde_json::from_str(r#"{"device_id":"legacy","play_volume":55}"#).unwrap();
    assert!(old.dual_server_buttons);
    assert_eq!(old.play_volume, 55);
    assert!(!Settings::default().dual_server_buttons);
}
