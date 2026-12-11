use eardrop_process_experiment::{Mode, NativeEngine};
use eardrop_worker_experiment::{Job, Stage, Worker};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore]
fn worker_transcribes_public_jfk_without_network() {
    let audio = PathBuf::from(std::env::var("EARDROP_TEST_PUBLIC_WAV").unwrap());
    let engine = NativeEngine {
        whisper_model: PathBuf::from(std::env::var("EARDROP_TEST_WHISPER_MODEL").unwrap()),
        language: "en".into(),
        threads: 4,
        diar: None,
    };
    let worker = Worker::new(engine);
    let id = worker
        .submit(Job {
            audio,
            title: "Public test".into(),
            start_iso: "".into(),
            duration_s: 11.,
            markers: vec![],
            mode: Mode::Memo,
            diarize: false,
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let s = worker.snapshot(id).unwrap();
        match s.stage {
            Stage::Completed => {
                let r = s.result.unwrap();
                assert!(r.markdown.to_lowercase().contains("fellow americans"));
                assert!(r.transcript["summary"].is_null());
                break;
            }
            Stage::Failed | Stage::Cancelled => panic!("worker failed"),
            _ => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}
