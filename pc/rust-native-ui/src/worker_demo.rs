//! Synthetic UI bridge; optional public fixture mode accepts only pinned test assets.
use eardrop_compat::merge::{Segment, Turn, Utterance};
use eardrop_process_experiment::{Engine, LlmSettings, Mode};
use eardrop_worker_experiment::{Job, Stage, Worker};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

struct Synthetic;
impl Engine for Synthetic {
    fn stt(&self, _: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        for _ in 0..40 {
            if cancel.load(Ordering::SeqCst) {
                return Err(());
            }
            thread::sleep(Duration::from_millis(25));
        }
        Ok(vec![Segment {
            start: 0.,
            end: 1.,
            text: "이 문장은 녹음이 아닌 합성 시험입니다.".into(),
        }])
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        Err(())
    }
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<Value, ()> {
        Err(())
    }
}
#[cfg(feature = "public-fixture-demo")]
struct PublicFixture {
    model: PathBuf,
}
#[cfg(feature = "public-fixture-demo")]
fn verify_public(path: &Path, size: u64, expected: &str, cancel: &AtomicBool) -> Result<(), ()> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|_| ())?;
    if file.metadata().map_err(|_| ())?.len() != size {
        return Err(());
    }
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(());
        }
        let n = file.read(&mut buf).map_err(|_| ())?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    if format!("{:x}", sha.finalize()) != expected {
        return Err(());
    }
    Ok(())
}
#[cfg(feature = "public-fixture-demo")]
impl Engine for PublicFixture {
    fn stt(&self, path: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        verify_public(
            path,
            352078,
            "59dfb9a4acb36fe2a2affc14bacbee2920ff435cb13cc314a08c13f66ba7860e",
            cancel,
        )?;
        verify_public(
            &self.model,
            77691713,
            "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
            cancel,
        )?;
        let engine = eardrop_process_experiment::NativeEngine {
            whisper_model: self.model.clone(),
            language: "en".into(),
            threads: 4,
            diar: None,
        };
        engine.stt(path, cancel)
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        Err(())
    }
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<Value, ()> {
        Err(())
    }
}
pub struct Demo {
    worker: Option<Worker>,
    current: Option<u64>,
    closing: Option<Receiver<()>>,
    audio: PathBuf,
}
impl Default for Demo {
    fn default() -> Self {
        Self::new()
    }
}
impl Demo {
    pub fn new() -> Self {
        Self {
            worker: Some(Worker::new(Synthetic)),
            current: None,
            closing: None,
            audio: PathBuf::from("synthetic-only-no-file"),
        }
    }
    /// Explicit fixture-only test mode; hashing happens off the UI thread.
    #[cfg(feature = "public-fixture-demo")]
    pub fn public_fixture(wav: PathBuf, model: PathBuf) -> Self {
        Self {
            worker: Some(Worker::new(PublicFixture { model })),
            current: None,
            closing: None,
            audio: wav,
        }
    }
    #[cfg(feature = "public-fixture-demo")]
    pub fn fixture_text_verified(&self) -> bool {
        self.worker
            .as_ref()
            .and_then(|w| w.snapshot(self.current?))
            .and_then(|s| s.result)
            .is_some_and(|r| r.markdown.to_lowercase().contains("fellow americans"))
    }
    pub fn start(&mut self) -> bool {
        let Some(worker) = self.worker.as_ref() else {
            return false;
        };
        if let Some(id) = self.current {
            if let Some(s) = worker.snapshot(id) {
                if !matches!(s.stage, Stage::Completed | Stage::Cancelled | Stage::Failed) {
                    return false;
                }
            }
            worker.forget(id);
        }
        let job = Job {
            audio: self.audio.clone(),
            title: "합성 처리 시험".into(),
            start_iso: String::new(),
            duration_s: 1.,
            markers: vec![],
            mode: Mode::Memo,
            diarize: false,
        };
        match worker.submit(job) {
            Ok(id) => {
                self.current = Some(id);
                true
            }
            Err(_) => false,
        }
    }
    pub fn cancel(&self) -> bool {
        self.worker
            .as_ref()
            .zip(self.current)
            .is_some_and(|(w, id)| w.cancel(id))
    }
    pub fn stage(&self) -> Option<Stage> {
        self.worker
            .as_ref()?
            .snapshot(self.current?)
            .map(|s| s.stage)
    }
    /// Request close; worker is joined on a separate thread, never in the UI callback.
    pub fn begin_close(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            let (tx, rx) = mpsc::channel();
            self.closing = Some(rx);
            thread::spawn(move || {
                while !worker.shutdown(Duration::from_millis(100)) {}
                drop(worker);
                let _ = tx.send(());
            });
        }
    }
    pub fn close_finished(&self) -> bool {
        self.closing
            .as_ref()
            .is_some_and(|r| matches!(r.try_recv(), Ok(()) | Err(mpsc::TryRecvError::Disconnected)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    #[test]
    fn synthetic_job_completes_or_cancels_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = Demo::new();
        assert!(d.start());
        assert!(d.cancel());
        let until = Instant::now() + Duration::from_secs(3);
        while !matches!(d.stage(), Some(Stage::Cancelled | Stage::Completed)) {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        d.begin_close();
        while !d.close_finished() {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn close_is_nonblocking_and_joins_worker() {
        let mut d = Demo::new();
        assert!(d.start());
        let start = Instant::now();
        d.begin_close();
        assert!(start.elapsed() < Duration::from_millis(200));
        while !d.close_finished() {
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!d.start());
    }
    #[test]
    fn completed_job_can_be_started_again() {
        let mut demo = Demo::new();
        assert!(demo.start());
        assert!(!demo.start());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(demo.stage(), Some(Stage::Completed)) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(demo.start());
        assert!(demo.cancel());
        demo.begin_close();
        while !demo.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[cfg(feature = "public-fixture-demo")]
    #[test]
    fn fixture_rejects_other_content_without_writes() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("fake.wav");
        let model = dir.path().join("fake.bin");
        std::fs::write(&wav, b"synthetic").unwrap();
        std::fs::write(&model, b"synthetic model").unwrap();
        let mut demo = Demo::public_fixture(wav.clone(), model.clone());
        assert!(demo.start());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(demo.stage(), Some(Stage::Failed)) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(std::fs::read(wav).unwrap(), b"synthetic");
        assert_eq!(std::fs::read(model).unwrap(), b"synthetic model");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        demo.begin_close();
        while !demo.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[cfg(feature = "public-fixture-demo")]
    #[test]
    #[ignore]
    fn official_public_fixture_reaches_worker_and_returns_text() {
        let wav = std::env::var_os("EARDROP_TEST_PUBLIC_WAV").unwrap().into();
        let model = std::env::var_os("EARDROP_TEST_WHISPER_MODEL")
            .unwrap()
            .into();
        let mut demo = Demo::public_fixture(wav, model);
        assert!(demo.start());
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match demo.stage() {
                Some(Stage::Completed) => break,
                Some(Stage::Failed | Stage::Cancelled) => panic!("fixture failed"),
                _ => {
                    assert!(Instant::now() < deadline);
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        assert!(demo.fixture_text_verified());
        demo.begin_close();
        while !demo.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
}
