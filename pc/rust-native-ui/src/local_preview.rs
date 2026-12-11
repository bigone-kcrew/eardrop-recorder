//! Explicit selection experiment. No upload, LLM or result persistence.
use eardrop_process_experiment::{Mode, NativeEngine};
use eardrop_worker_experiment::{Job, Stage, Worker};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
#[derive(Default)]
pub struct LocalPreview {
    worker: Option<Worker>,
    id: Option<u64>,
    closing: Option<Receiver<()>>,
}
impl LocalPreview {
    pub fn start(
        &mut self,
        audio: PathBuf,
        model: PathBuf,
        language: &str,
    ) -> Result<(), &'static str> {
        if self.closing.is_some() {
            return Err("종료 중입니다.");
        }
        if let Some(stage) = self.stage() {
            if !matches!(stage, Stage::Completed | Stage::Cancelled | Stage::Failed) {
                return Err("이전 처리가 진행 중입니다.");
            }
        }
        let valid = audio
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("wav") || x.eq_ignore_ascii_case("m4a"));
        if !valid {
            return Err("WAV 또는 M4A 파일을 선택해 주세요.");
        }
        if !matches!(language, "ko" | "en") {
            return Err("지원하지 않는 언어입니다.");
        }
        self.worker.take();
        let worker = Worker::new(NativeEngine {
            whisper_model: model,
            language: language.into(),
            threads: 4,
            diar: None,
        });
        let id = worker
            .submit(Job {
                audio,
                title: "로컬 전사 미리보기".into(),
                start_iso: String::new(),
                duration_s: 0.,
                markers: vec![],
                mode: Mode::Memo,
                diarize: false,
            })
            .map_err(|_| "작업을 시작하지 못했습니다.")?;
        self.worker = Some(worker);
        self.id = Some(id);
        Ok(())
    }
    pub fn stage(&self) -> Option<Stage> {
        self.worker.as_ref()?.snapshot(self.id?).map(|s| s.stage)
    }
    pub fn preview(&self) -> Option<String> {
        let s = self.worker.as_ref()?.snapshot(self.id?)?;
        let r = s.result?;
        let u = r.transcript["utterances"].as_array()?;
        Some(
            u.iter()
                .filter_map(|x| x["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    pub fn cancel(&self) -> bool {
        self.worker
            .as_ref()
            .zip(self.id)
            .is_some_and(|(w, id)| w.cancel(id))
    }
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
            .is_none_or(|r| matches!(r.try_recv(), Ok(()) | Err(mpsc::TryRecvError::Disconnected)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unrecognized_format_without_touching_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("file.txt");
        std::fs::write(&p, b"synthetic").unwrap();
        let mut v = LocalPreview::default();
        assert!(v.start(p.clone(), "dummy".into(), "ko").is_err());
        assert_eq!(std::fs::read(p).unwrap(), b"synthetic");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
    #[test]
    #[ignore]
    fn public_audio_returns_preview_without_writing_input() {
        use std::time::Instant;
        let audio = PathBuf::from(std::env::var_os("EARDROP_TEST_PUBLIC_WAV").unwrap());
        let model = PathBuf::from(std::env::var_os("EARDROP_TEST_WHISPER_MODEL").unwrap());
        let before = std::fs::read(&audio).unwrap();
        let mut ui = LocalPreview::default();
        ui.start(audio.clone(), model, "en").unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match ui.stage() {
                Some(Stage::Completed) => break,
                Some(Stage::Failed | Stage::Cancelled) => panic!("fixture failed"),
                _ => {
                    assert!(Instant::now() < deadline);
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        assert!(ui
            .preview()
            .unwrap()
            .to_lowercase()
            .contains("fellow americans"));
        assert_eq!(std::fs::read(audio).unwrap(), before);
        ui.begin_close();
        while !ui.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
}
