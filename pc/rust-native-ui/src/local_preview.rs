//! Read-only local WAV/M4A transcription and in-memory preview.
use crate::{cohere, device::Device};
use eardrop_compat::{
    audio::DecodeLimits,
    merge::{Segment, Turn, Utterance},
};
use eardrop_model_experiment::Model;
use eardrop_process_experiment::{Engine, LlmSettings, Mode};
use eardrop_worker_experiment::{Job, Stage, Worker};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
    time::Duration,
};

/// Save UTF-8 only to the user-selected new .txt path.
pub fn export_preview(path: &Path, preview: &str) -> io::Result<()> {
    let name_is_txt = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
    if !name_is_txt || preview.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "전사 내용과 .txt 파일 이름을 확인하세요.",
        ));
    }
    write_new(path, preview.as_bytes())
}

pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .map_err(|failure| failure.error)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechModel {
    Whisper,
    WhisperSmall,
    WhisperMedium,
    WhisperLargeV3Turbo,
    WhisperLargeV3,
    CohereNano,
    Cohere2,
}

impl SpeechModel {
    pub const ALL: [Self; 7] = [
        Self::Whisper,
        Self::WhisperSmall,
        Self::WhisperMedium,
        Self::WhisperLargeV3Turbo,
        Self::WhisperLargeV3,
        Self::CohereNano,
        Self::Cohere2,
    ];
    pub fn model(self) -> Model {
        match self {
            Self::Whisper => Model::WhisperTiny,
            Self::WhisperSmall => Model::WhisperSmall,
            Self::WhisperMedium => Model::WhisperMedium,
            Self::WhisperLargeV3Turbo => Model::WhisperLargeV3Turbo,
            Self::WhisperLargeV3 => Model::WhisperLargeV3,
            Self::CohereNano => Model::CohereTranscribe2Nano,
            Self::Cohere2 => Model::CohereTranscribe2,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Whisper => "whisper-tiny",
            Self::WhisperSmall => "whisper-small",
            Self::WhisperMedium => "whisper-medium",
            Self::WhisperLargeV3Turbo => "whisper-large-v3-turbo",
            Self::WhisperLargeV3 => "whisper-large-v3",
            Self::CohereNano => "cohere-nano",
            Self::Cohere2 => "cohere-2",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Whisper => "Whisper tiny (78 MB)",
            Self::WhisperSmall => "Whisper small Q5 (190 MB)",
            Self::WhisperMedium => "Whisper medium Q5 (539 MB)",
            Self::WhisperLargeV3Turbo => "Whisper large-v3-turbo Q5 (574 MB)",
            Self::WhisperLargeV3 => "Whisper large-v3 Q5 (1.08 GB)",
            Self::CohereNano => "Cohere Transcribe 2 Nano (284 MB)",
            Self::Cohere2 => "Cohere Transcribe 2 (1.25 GB)",
        }
    }
    pub fn is_whisper(self) -> bool {
        !matches!(self, Self::CohereNano | Self::Cohere2)
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let id = match id {
            "whisper" | "tiny" => "whisper-tiny",
            "small" => "whisper-small",
            "medium" => "whisper-medium",
            "large-v3" => "whisper-large-v3",
            "large-v3-turbo" => "whisper-large-v3-turbo",
            _ => id,
        };
        Self::ALL.into_iter().find(|model| model.id() == id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Diarization {
    #[default]
    None,
    Nemotron,
    Sherpa,
}

impl Diarization {
    pub const ALL: [Self; 3] = [Self::None, Self::Nemotron, Self::Sherpa];

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Nemotron => "nemotron",
            Self::Sherpa => "sherpa-3dspeaker",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "화자 구분 끔",
            Self::Nemotron => "Nemotron",
            Self::Sherpa => "sherpa-onnx + 3D-Speaker",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.id() == id)
    }
}

pub struct Options {
    pub model: SpeechModel,
    pub mode: Mode,
    pub diarization: Diarization,
    pub stt_device: Device,
    pub diar_device: Device,
    pub engines: PathBuf,
    pub title: String,
    pub start_iso: String,
    pub duration_s: f64,
    pub markers: Vec<f64>,
}

struct LocalEngine {
    options: Options,
    model_dir: PathBuf,
    language: String,
    model_error: Arc<Mutex<Option<&'static str>>>,
}

const PREVIEW_LIMITS: DecodeLimits = DecodeLimits {
    file_bytes: 256 * 1024 * 1024,
    source_frames: 48_000 * 60 * 30,
    output_frames: 16_000 * 60 * 30,
};

impl LocalEngine {
    fn report<T>(&self, result: Result<T, &'static str>) -> Result<T, ()> {
        result.map_err(|message| *self.model_error.lock().unwrap() = Some(message))
    }

    fn model_path(&self, model: Model, cancel: &AtomicBool) -> Result<PathBuf, ()> {
        self.report(
            model
                .verify_path(&self.model_dir, cancel)
                .map_err(|error| match error {
                    eardrop_model_experiment::Error::Missing => match model {
                        Model::NemotronDiarizationQ8 => "Nemotron 모델을 먼저 설치해 주세요.",
                        Model::SherpaSegmentation | Model::SherpaEmbedding => {
                            "안내에 따라 sherpa-onnx 모델 두 파일을 준비해 주세요."
                        }
                        _ => "음성 인식 모델을 먼저 설치해 주세요.",
                    },
                    _ => "모델 파일 검사에 실패했습니다. 설치된 파일과 SHA-256을 확인해 주세요.",
                }),
        )
    }
}

impl Engine for LocalEngine {
    fn stt(&self, input: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        let choice = self.options.model;
        let model = self.model_path(choice.model(), cancel)?;
        if !choice.is_whisper() || self.options.stt_device != Device::Cpu {
            let audio = self.report(cohere::prepare_audio(input, PREVIEW_LIMITS, cancel))?;
            return self.report(cohere::transcribe(
                &engine_path(&self.options.engines, "crispasr", self.options.stt_device),
                &model,
                audio.path(),
                &self.language,
                self.options.diarization != Diarization::None,
                choice.is_whisper(),
                self.options.stt_device,
                cancel,
            ));
        }
        eardrop_whisper_experiment::transcribe_verified_path(
            &model,
            input,
            &self.language,
            4,
            PREVIEW_LIMITS,
            cancel,
        )
        .map(|segments| {
            segments
                .into_iter()
                .map(|s| Segment {
                    start: s.start,
                    end: s.end,
                    text: s.text,
                })
                .collect()
        })
        .map_err(|_| ())
    }
    fn diarize(&self, input: &Path, cancel: &AtomicBool) -> Result<Vec<Turn>, ()> {
        let audio = self.report(cohere::prepare_audio(input, PREVIEW_LIMITS, cancel))?;
        let wav = audio.path().join("audio.wav");
        let device = self.options.diar_device;
        let turns = match self.options.diarization {
            Diarization::None => return Ok(Vec::new()),
            Diarization::Sherpa => {
                let segmentation = self.model_path(Model::SherpaSegmentation, cancel)?;
                let embedding = self.model_path(Model::SherpaEmbedding, cancel)?;
                eardrop_diar_experiment::sherpa_diarize(
                    &engine_path(
                        &self.options.engines,
                        "sherpa-onnx-offline-speaker-diarization",
                        Device::Cpu,
                    ),
                    &segmentation,
                    &embedding,
                    &wav,
                    cancel,
                )
            }
            Diarization::Nemotron => {
                let model = self.model_path(Model::NemotronDiarizationQ8, cancel)?;
                let engine = engine_path(&self.options.engines, "nemo-speech", device);
                let argument = if device == Device::Cpu {
                    device.to_string()
                } else {
                    let output = self.report(cohere::probe_engine(
                        &engine,
                        audio.path(),
                        &["doctor", "--json"],
                        cancel,
                    ))?;
                    self.report(device.nemo_argument(&output).ok_or(
                        "NeMo에서 선택한 GPU를 찾지 못했습니다. 엔진과 드라이버를 확인하거나 CPU로 다시 시도하세요.",
                    ))?
                };
                eardrop_diar_experiment::diarize_on_device(
                    &engine,
                    &model,
                    &wav,
                    &argument,
                    Duration::from_secs(3600),
                    cancel,
                )
            }
        };
        self.report(turns.map_err(|_| match self.options.diarization {
            Diarization::Sherpa => {
                "sherpa-onnx 화자 구분에 실패했습니다. 실행 파일과 모델을 확인해 주세요."
            }
            _ => "Nemotron 화자 구분에 실패했습니다. NeMo-Speech.cpp와 실행 장치를 확인해 주세요.",
        }))
        .map(|turns| {
            turns
                .into_iter()
                .map(|turn| Turn {
                    start: turn.start,
                    end: turn.end,
                    speaker: i64::from(turn.speaker),
                })
                .collect()
        })
    }
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<serde_json::Value, ()> {
        Err(())
    }
}

pub(crate) fn engine_path(dir: &Path, name: &str, device: Device) -> PathBuf {
    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let package = dir.join(name);
    if let Some((backend, _)) = device.gpu() {
        let specific = dir.join(format!("{name}-{backend}"));
        for folder in [&specific, &specific.join("bin")] {
            let executable = folder.join(&filename);
            if executable.is_file() { return executable; }
        }
    }
    for folder in [&package, &package.join("bin")] {
        let executable = folder.join(&filename);
        if executable.is_file() { return executable; }
    }
    dir.join(filename)
}

pub fn engine_directory() -> io::Result<PathBuf> {
    std::env::current_exe()?
        .parent()
        .map(|path| path.join("engines"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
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
        self.start_with(
            audio,
            model_dir,
            language,
            Options {
                model: SpeechModel::Whisper,
                mode: Mode::Memo,
                diarization: Diarization::None,
                stt_device: Device::Cpu,
                diar_device: Device::Cpu,
                engines: PathBuf::new(),
                title: "로컬 전사".into(),
                start_iso: String::new(),
                duration_s: 0.0,
                markers: Vec::new(),
            },
        )
    }

    pub fn start_with(
        &mut self,
        audio: PathBuf,
        model_dir: PathBuf,
        language: &str,
        options: Options,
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
        if options.diarization != Diarization::Nemotron && options.diar_device != Device::Cpu {
            return Err("화자 구분 GPU는 Nemotron에서 선택할 수 있습니다.");
        }
        self.worker.take();
        *self.model_error.lock().unwrap() = None;
        let Options {
            mode,
            diarization,
            duration_s,
            ..
        } = options;
        let title = options.title.clone();
        let start_iso = options.start_iso.clone();
        let markers = options.markers.clone();
        let worker = Worker::new(LocalEngine {
            options,
            model_dir,
            language: language.into(),
            model_error: self.model_error.clone(),
        });
        let id = worker
            .submit(Job {
                audio,
                title,
                start_iso,
                duration_s,
                markers,
                mode,
                diarize: diarization != Diarization::None,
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
        self.model_error
            .lock()
            .unwrap()
            .unwrap_or("전사에 실패했습니다. 음성 형식과 크기 제한을 확인하세요.")
    }
    pub fn result(&self) -> Option<Arc<eardrop_process_experiment::Processed>> {
        self.worker.as_ref()?.snapshot(self.id?)?.result
    }

    pub fn preview(&self) -> Option<String> {
        let result = self.result()?;
        Some(
            result.transcript["utterances"]
                .as_array()?
                .iter()
                .filter_map(|utterance| {
                    let text = utterance["text"].as_str()?;
                    Some(match utterance["speaker"].as_i64() {
                        Some(id) => format!("화자 {id}  {text}"),
                        None => text.to_owned(),
                    })
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    pub fn save_as(&self, path: &Path) -> io::Result<()> {
        let result = self.result().ok_or(std::io::ErrorKind::NotFound)?;
        match path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("txt") => export_preview(path, &self.preview().unwrap_or_default()),
            Some("md") => write_new(path, result.markdown.as_bytes()),
            Some("csv") => write_new(path, result.csv.as_bytes()),
            Some("json") => write_new(path, &serde_json::to_vec_pretty(&result.transcript)?),
            _ => Err(std::io::ErrorKind::InvalidInput.into()),
        }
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
        self.worker
            .as_mut()
            .is_none_or(|worker| worker.shutdown(Duration::ZERO))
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
    fn export_creates_only_a_new_text_file() {
        use std::io::ErrorKind;
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("sample.wav");
        std::fs::write(&original, b"synthetic").unwrap();
        let output = temp.path().join("preview.txt");
        export_preview(&output, "합성 전사\n두 번째 줄").unwrap();
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "합성 전사\n두 번째 줄"
        );
        assert_eq!(
            export_preview(&output, "다른 결과").unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "합성 전사\n두 번째 줄"
        );
        assert!(export_preview(&original, "다른 결과").is_err());
        assert_eq!(std::fs::read(original).unwrap(), b"synthetic");
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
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
