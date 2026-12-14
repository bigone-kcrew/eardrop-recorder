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
