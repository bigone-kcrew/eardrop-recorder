use eardrop_whisper_experiment::{centiseconds_to_seconds, validate_input};
#[test]
fn validates_audio_rate_samples_and_finite_values() {
    assert!(validate_input(16000, &[0.0, 0.2, -0.3]).is_ok());
    assert!(validate_input(48000, &[0.0]).is_err());
    assert!(validate_input(16000, &[]).is_err());
    assert!(validate_input(16000, &[f32::NAN]).is_err());
}
#[test]
fn whisper_timestamps_are_converted_from_centiseconds() {
    assert_eq!(centiseconds_to_seconds(123), 1.23);
    assert_eq!(centiseconds_to_seconds(0), 0.0);
}
#[test]
fn invalid_language_does_not_panic_or_expose_file_path() {
    let temp = tempfile::tempdir().unwrap();
    let model = temp.path().join("private-model-name.bin");
    std::fs::write(&model, b"synthetic").unwrap();
    let error = eardrop_whisper_experiment::transcribe(
        &model,
        &temp.path().join("private-audio.wav"),
        "en\0bad",
        1,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("언어"));
    assert!(!error.contains("private"));
}
