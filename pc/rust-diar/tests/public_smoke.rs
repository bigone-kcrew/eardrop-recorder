use eardrop_diar_experiment::diarize;
use std::path::Path;
#[test]
#[ignore = "Requires explicit public runtime, model and WAV paths"]
fn public_audio_runs_nemotron3_on_cpu() {
    let engine = std::env::var_os("EARDROP_TEST_DIAR_RUNTIME").expect("runtime path required");
    let model = std::env::var_os("EARDROP_TEST_DIAR_MODEL").expect("model path required");
    let audio = std::env::var_os("EARDROP_TEST_DIAR_WAV").expect("public WAV path required");
    let turns = diarize(Path::new(&engine), Path::new(&model), Path::new(&audio)).unwrap();
    assert!(!turns.is_empty());
    assert!(turns
        .iter()
        .all(|t| t.start >= 0.0 && t.end > t.start && t.end <= 12.0 && t.speaker < 8));
}
