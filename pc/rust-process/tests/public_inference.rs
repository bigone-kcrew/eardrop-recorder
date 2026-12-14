use eardrop_process_experiment::*;
use std::{path::PathBuf, sync::atomic::AtomicBool, time::Duration};

// Opt-in only: official public models and JFK sample, never user data.
#[test]
#[ignore]
fn public_jfk_full_pipeline() {
    let path = |name: &str| PathBuf::from(std::env::var(name).expect("set public fixture path"));
    let audio = path("EARDROP_TEST_PUBLIC_WAV");
    let engine = NativeEngine {
        whisper_model: path("EARDROP_TEST_WHISPER_MODEL"),
        language: "en".into(),
        threads: 4,
        diar: Some(TrustedDiar {
            executable: path("EARDROP_TEST_DIAR_ENGINE"),
            model: path("EARDROP_TEST_DIAR_MODEL"),
            timeout: Duration::from_secs(120),
        }),
    };
    let mut request = Request::new(&audio);
    request.diarize = true;
    let out = Processor::new(engine)
        .run(&request, &AtomicBool::new(false))
        .unwrap();
    let utterances = out.transcript["utterances"].as_array().unwrap();
    assert!(utterances.iter().any(|u| u["text"]
        .as_str()
        .unwrap_or("")
        .to_lowercase()
        .contains("fellow americans")));
    assert!(utterances.iter().any(|u| u["speaker"].is_number()));
    assert!(out.markdown.to_lowercase().contains("fellow americans"));
    assert!(out.csv.to_lowercase().contains("fellow americans"));
    assert!(out.transcript["summary"].is_null());
}
