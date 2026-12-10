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
