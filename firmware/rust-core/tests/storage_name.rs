use eardrop_firmware_core::storage_name::valid_recording_name;

#[test]
fn only_single_safe_filename_component_is_allowed() {
    for name in ["recording.wav", "20261204-123456-p.wav", "file_1.json"] {
        assert!(valid_recording_name(name), "{name}");
    }
    for name in ["", ".", "..", "../secret", "/absolute", "a/b", "a\\b", "a\0b", "bad:name", "é.wav"] {
        assert!(!valid_recording_name(name), "{name:?}");
    }
    assert!(!valid_recording_name(&"a".repeat(129)));
}

#[test]
fn recording_path_accepts_only_year_month_and_safe_name() {
    use eardrop_firmware_core::storage_name::valid_recording_path;
    assert!(valid_recording_path("rec/2026/12/20261204-123456-p.wav"));
    assert!(valid_recording_path("rec/unsynced/b1-2-p.wav"));
    for path in ["/rec/2026/12/a.wav", "rec/26/12/a.wav", "rec/2026/00/a.wav", "rec/2026/13/a.wav",
        "rec/2026/1/a.wav", "rec/2026/12/../a.wav", "rec/2026/12/a/b.wav", "rec/2026/12/..",
        "rec/2026/12/a\\b.wav", "REC/2026/12/a.wav", "rec/unsynced/../a.wav"] {
        assert!(!valid_recording_path(path), "{path:?}");
    }
}
