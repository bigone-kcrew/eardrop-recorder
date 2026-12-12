//! Read-only local WAV/M4A transcription and in-memory preview.
use eardrop_compat::merge::{Segment, Turn, Utterance};
use eardrop_model_experiment::Model;
use eardrop_process_experiment::{Engine, LlmSettings, Mode};
use eardrop_worker_experiment::{Job, Stage, Worker};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

struct LocalEngine {
    model_dir: PathBuf,
    language: String,
    model_error: Arc<Mutex<Option<&'static str>>>,
}

impl Engine for LocalEngine {
    fn stt(&self, input: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        let model = Model::WhisperTiny.load_from(&self.model_dir, cancel).map_err(|error| {
            use eardrop_model_experiment::Error;
            *self.model_error.lock().unwrap() = Some(match error {
                Error::Missing => "음성 인식 모델을 먼저 설치해 주세요.",
                Error::Integrity => "모델 검증에 실패했습니다. 기존 모델을 확인한 뒤 다시 설치해 주세요.",
                _ => "설치된 모델을 읽지 못했습니다.",
            });
        })?;
        if cancel.load(Ordering::Relaxed) {
            return Err(());
        }
        eardrop_whisper_experiment::transcribe_verified_model(&model, input, &self.language, 4)
            .map(|segments| segments.into_iter().map(|s| Segment {
                start: s.start,
                end: s.end,
                text: s.text,
            }).collect())
            .map_err(|_| ())
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        Err(())
    }
    fn summarize(&self, _: &LlmSettings<'_>, _: &[Utterance], _: &str, _: &str)
        -> Result<serde_json::Value, ()> {
        Err(())
    }
}

#[derive(Default)]
pub struct LocalPreview {
    worker: Option<Worker>,
    id: Option<u64>,
    closing: bool,
    model_error: Arc<Mutex<Option<&'static str>>>,
}
impl LocalPreview {
    pub fn start(
        &mut self,
        audio: PathBuf,
        model_dir: PathBuf,
        language: &str,
    ) -> Result<(), &'static str> {
        if self.closing {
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
        *self.model_error.lock().unwrap() = None;
        let worker = Worker::new(LocalEngine {
            model_dir,
            language: language.into(),
            model_error: self.model_error.clone(),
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
    pub fn error_message(&self) -> &'static str {
        self.model_error.lock().unwrap().unwrap_or("전사에 실패했습니다. 음성 파일을 확인하세요.")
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
        self.closing = true;
        self.cancel();
    }
    pub fn close_finished(&mut self) -> bool {
        self.worker.as_mut().is_none_or(|worker| worker.shutdown(Duration::ZERO))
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
    fn missing_model_leaves_audio_and_model_directory_unchanged() {
        use std::{thread, time::Instant};
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("sample.wav");
        let model_dir = temp.path().join("models");
        std::fs::write(&audio, b"synthetic").unwrap();
        let mut ui = LocalPreview::default();
        ui.start(audio.clone(), model_dir.clone(), "ko").unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !matches!(ui.stage(), Some(Stage::Failed)) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ui.error_message(), "음성 인식 모델을 먼저 설치해 주세요.");
        assert_eq!(std::fs::read(audio).unwrap(), b"synthetic");
        assert!(!model_dir.exists());
        ui.begin_close();
        while !ui.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    #[ignore]
    fn public_audio_returns_preview_without_writing_input() {
        use std::{thread, time::Instant};
        let audio = PathBuf::from(std::env::var_os("EARDROP_TEST_PUBLIC_WAV").unwrap());
        let model_dir = PathBuf::from(std::env::var_os("EARDROP_TEST_MODEL_DIR").unwrap());
        let before = std::fs::read(&audio).unwrap();
        let mut ui = LocalPreview::default();
        ui.start(audio.clone(), model_dir, "en").unwrap();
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
            .contains("fellow american"));
        assert_eq!(std::fs::read(audio).unwrap(), before);
        ui.begin_close();
        while !ui.close_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
}
