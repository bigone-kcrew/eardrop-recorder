//! Isolated processing prototype. `run` does not write files.
pub mod save;

use eardrop_compat::{
    llm,
    merge::{self, Segment, Turn, Utterance},
    minutes::{render_csv, render_md, Minutes},
};
use serde_json::{json, Map, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

pub struct LlmSettings<'a> {
    pub url: &'a str,
    pub key: &'a str,
    pub model: &'a str,
    pub timeout: Duration,
    pub header: Option<(&'a str, &'a str)>,
    pub extra: Map<String, Value>,
}
#[derive(Clone, Copy)]
pub enum Mode {
    Meeting,
    Memo,
    Lecture,
}
pub struct Request<'a> {
    pub audio: &'a Path,
    pub title: &'a str,
    pub start_iso: &'a str,
    pub duration_s: f64,
    pub markers: &'a [f64],
    pub mode: Mode,
    pub diarize: bool,
    pub llm: Option<LlmSettings<'a>>,
}
impl<'a> Request<'a> {
    pub fn new(audio: &'a Path) -> Self {
        Self {
            audio,
            title: "음성 기록",
            start_iso: "",
            duration_s: 0.,
            markers: &[],
            mode: Mode::Meeting,
            diarize: false,
            llm: None,
        }
    }
}
#[derive(Debug, PartialEq)]
pub enum ProcessError {
    Busy,
    Cancelled,
    Stt,
    Diarization,
    Render,
}
#[derive(Debug)]
pub struct Processed {
    pub transcript: Value,
    pub markdown: String,
    pub csv: String,
    pub warnings: Vec<&'static str>,
}
pub trait Engine: Send + Sync {
    fn stt(&self, input: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()>;
    fn diarize(&self, input: &Path, cancel: &AtomicBool) -> Result<Vec<Turn>, ()>;
    fn summarize(
        &self,
        config: &LlmSettings<'_>,
        utterances: &[Utterance],
        mode: &str,
        style: &str,
    ) -> Result<Value, ()>;
}
pub struct Processor<E> {
    pub engine: E,
    gate: Mutex<()>,
}
impl<E: Engine> Processor<E> {
    pub fn new(engine: E) -> Self {
        Self {
            engine,
            gate: Mutex::new(()),
        }
    }
    pub fn run(
        &self,
        request: &Request<'_>,
        cancel: &AtomicBool,
    ) -> Result<Processed, ProcessError> {
        let _guard = self.gate.try_lock().map_err(|_| ProcessError::Busy)?;
        let check = || {
            if cancel.load(Ordering::SeqCst) {
                Err(ProcessError::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        let segments = self.engine.stt(request.audio, cancel).map_err(|_| {
            if cancel.load(Ordering::SeqCst) {
                ProcessError::Cancelled
            } else {
                ProcessError::Stt
            }
        })?;
        check()?;
        let turns = if request.diarize {
            let t = self.engine.diarize(request.audio, cancel).map_err(|_| {
                if cancel.load(Ordering::SeqCst) {
                    ProcessError::Cancelled
                } else {
                    ProcessError::Diarization
                }
            })?;
            check()?;
            t
        } else {
            Vec::new()
        };
        let (mode, style) = match request.mode {
            Mode::Meeting => ("meeting", "memo"),
            Mode::Memo => ("personal", "memo"),
            Mode::Lecture => ("personal", "lecture"),
        };
        let utterances = merge::assign_speakers(&segments, &turns, mode == "meeting");
        let mut warnings = Vec::new();
        let summary = if let Some(config) = &request.llm {
            match self.engine.summarize(config, &utterances, mode, style) {
                Ok(v) => Some(v),
                Err(()) => {
                    warnings.push("요약을 만들지 못했습니다.");
                    None
                }
            }
        } else {
            None
        };
        check()?;
        let title = summary
            .as_ref()
            .and_then(|v| v["title"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(request.title);
        let us: Vec<Value> = utterances
            .iter()
            .map(|u| json!({"start":u.start,"end":u.end,"speaker":u.speaker,"text":u.text}))
            .collect();
        let duration_s = if request.duration_s > 0.0 {
            request.duration_s
        } else {
            segments.iter().map(|segment| segment.end).fold(0.0, f64::max)
        };
        let transcript = json!({"title":title,"mode":mode,"start_iso":request.start_iso,"duration_s":duration_s,"personal_style":style,"markers":request.markers,"utterances":us,"summary":summary});
        let minutes = Minutes::from_json(&transcript).map_err(|_| ProcessError::Render)?;
        let markdown = render_md(&minutes);
        let csv = render_csv(&minutes);
        check()?;
        Ok(Processed {
            transcript,
            markdown,
            csv,
            warnings,
        })
    }
}
/// Only use executables and libraries whose provenance the caller trusts.
pub struct TrustedDiar {
    pub executable: PathBuf,
    pub model: PathBuf,
    pub timeout: Duration,
}
pub struct NativeEngine {
    pub whisper_model: PathBuf,
    pub language: String,
    pub threads: i32,
    pub diar: Option<TrustedDiar>,
}
impl Engine for NativeEngine {
    fn stt(&self, input: &Path, _: &AtomicBool) -> Result<Vec<Segment>, ()> {
        eardrop_whisper_experiment::transcribe(
            &self.whisper_model,
            input,
            &self.language,
            self.threads,
        )
        .map(|v| {
            v.into_iter()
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
        let d = self.diar.as_ref().ok_or(())?;
        if !input
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
        {
            return Err(());
        }
        eardrop_diar_experiment::diarize_controlled(
            &d.executable,
            &d.model,
            input,
            d.timeout,
            cancel,
        )
        .map(|v| {
            v.into_iter()
                .map(|t| Turn {
                    start: t.start,
                    end: t.end,
                    speaker: i64::from(t.speaker),
                })
                .collect()
        })
        .map_err(|_| ())
    }
    fn summarize(
        &self,
        c: &LlmSettings<'_>,
        u: &[Utterance],
        mode: &str,
        style: &str,
    ) -> Result<Value, ()> {
        llm::summarize(
            &llm::Config {
                url: c.url,
                key: c.key,
                model: c.model,
                timeout: c.timeout,
                header: c.header,
            },
            u,
            mode,
            style,
            &c.extra,
        )
        .map_err(|_| ())
    }
}
