//! Experimental local Whisper CPU inference using GGML models, not the PC app.
use eardrop_compat::audio::{decode_file, decode_file_bounded, Audio, DecodeLimits};
use std::{
    fmt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Debug, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct SttError(&'static str);
impl fmt::Display for SttError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for SttError {}

pub fn validate_input(rate: u32, samples: &[f32]) -> Result<(), SttError> {
    if rate != 16_000 {
        return Err(SttError("16kHz 오디오가 필요합니다."));
    }
    if samples.is_empty() {
        return Err(SttError("오디오 샘플이 없습니다."));
    }
    if samples.iter().any(|x| !x.is_finite()) {
        return Err(SttError("오디오 샘플이 올바르지 않습니다."));
    }
    Ok(())
}
pub fn centiseconds_to_seconds(value: i64) -> f64 {
    value as f64 / 100.0
}

fn validate_language(language: &str) -> Result<(), SttError> {
    if language.contains('\0') || whisper_rs::get_lang_id(language).is_none() {
        return Err(SttError("지원하지 않는 음성 언어입니다."));
    }
    Ok(())
}

/// GGML whisper.cpp model only; this does not read CTranslate2 model caches.
pub fn transcribe(
    model: &Path,
    input: &Path,
    language: &str,
    threads: i32,
) -> Result<Vec<Segment>, SttError> {
    validate_language(language)?;
    if !model.is_file() {
        return Err(SttError("GGML 음성 인식 모델을 찾지 못했습니다."));
    }
    let model = model
        .to_str()
        .ok_or(SttError("모델 경로를 읽지 못했습니다."))?;
    let audio = decode_file(input).map_err(|_| SttError("오디오를 읽지 못했습니다."))?;
    transcribe_with(audio, language, threads, |options| {
        WhisperContext::new_with_params(model, options)
    })
}

/// The caller supplies an in-memory model snapshot it has already verified.
pub fn transcribe_verified_model(
    model: &[u8],
    input: &Path,
    language: &str,
    threads: i32,
    limits: DecodeLimits,
    cancel: &AtomicBool,
) -> Result<Vec<Segment>, SttError> {
    validate_language(language)?;
    let audio = decode_file_bounded(input, limits, cancel)
        .map_err(|_| SttError("오디오를 읽지 못했습니다."))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SttError("전사를 취소했습니다."));
    }
    transcribe_with(audio, language, threads, |options| {
        WhisperContext::new_from_buffer_with_params(model, options)
    })
}

/// The model is verified on disk by the caller before opening it.
pub fn transcribe_verified_path(
    model: &Path,
    input: &Path,
    language: &str,
    threads: i32,
    limits: DecodeLimits,
    cancel: &AtomicBool,
) -> Result<Vec<Segment>, SttError> {
    validate_language(language)?;
    let model = model
        .to_str()
        .ok_or(SttError("모델 경로를 읽지 못했습니다."))?;
    let audio = decode_file_bounded(input, limits, cancel)
        .map_err(|_| SttError("오디오를 읽지 못했습니다."))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SttError("전사를 취소했습니다."));
    }
    transcribe_with(audio, language, threads, |options| {
        WhisperContext::new_with_params(model, options)
    })
}

fn transcribe_with(
    audio: Audio,
    language: &str,
    threads: i32,
    init: impl FnOnce(WhisperContextParameters<'_>) -> Result<WhisperContext, whisper_rs::WhisperError>,
) -> Result<Vec<Segment>, SttError> {
    static LOGGING: std::sync::Once = std::sync::Once::new();
    // Library logs can otherwise contain paths or recognized speech.
    LOGGING.call_once(whisper_rs::install_logging_hooks);
    validate_input(audio.sample_rate, &audio.samples)?;
    let mut options = WhisperContextParameters::default();
    options.use_gpu(false);
    let context = init(options).map_err(|_| SttError("GGML 모델을 불러오지 못했습니다."))?;
    let mut state = context
        .create_state()
        .map_err(|_| SttError("음성 인식 준비에 실패했습니다."))?;
    let mut params = FullParams::new(SamplingStrategy::BeamSearch {
        beam_size: 5,
        patience: -1.0,
    });
    params.set_language(Some(language));
    params.set_no_context(true);
    if threads > 0 {
        params.set_n_threads(threads);
    }
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    state
        .full(params, &audio.samples)
        .map_err(|_| SttError("음성을 글로 변환하지 못했습니다."))?;
    let mut output = Vec::new();
    for segment in state.as_iter() {
        let text = segment
            .to_str_lossy()
            .map_err(|_| SttError("전사 결과를 읽지 못했습니다."))?
            .trim()
            .to_owned();
        if !text.is_empty() {
            output.push(Segment {
                start: centiseconds_to_seconds(segment.start_timestamp()),
                end: centiseconds_to_seconds(segment.end_timestamp()),
                text,
            });
        }
    }
    Ok(output)
}
