use eardrop_firmware_core::audio_config::{microphone_gain_index, master_clock_hz};

#[test]
fn gain_matches_existing_firmware() {
    for (db, index) in [(-6, 0), (0, 0), (6, 1), (35, 5), (36, 6), (42, 7), (60, 7)] {
        assert_eq!(microphone_gain_index(db), index);
    }
}

#[test]
fn master_clock_is_256_times_supported_sample_rate() {
    assert_eq!(master_clock_hz(16000), 4_096_000);
    assert_eq!(master_clock_hz(32000), 8_192_000);
    assert_eq!(master_clock_hz(48000), 12_288_000);
}
