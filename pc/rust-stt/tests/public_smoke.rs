use eardrop_whisper_experiment::transcribe;
use std::path::Path;

#[test]
#[ignore = "Requires explicit public GGML model and audio paths; no model is bundled"]
fn real_model_transcribes_public_audio_on_cpu() {
    let model =
        std::env::var_os("EARDROP_TEST_WHISPER_MODEL").expect("public GGML model path required");
    let audio = std::env::var_os("EARDROP_TEST_WHISPER_WAV").expect("public WAV path required");
    let result = transcribe(Path::new(&model), Path::new(&audio), "en", 4).unwrap();
    assert!(!result.is_empty());
    assert!(result
        .iter()
        .all(|s| s.start >= 0.0 && s.end >= s.start && s.end <= 12.0));
    let content = result
        .iter()
        .map(|s| s.text.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        content.contains("fellow americans"),
        "public sample was not recognized"
    );
}
