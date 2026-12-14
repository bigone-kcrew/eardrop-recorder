#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eardrop_model_experiment::Model;
use eardrop_native_prototype::{
    device::Device,
    local_preview::{engine_directory, Diarization, LocalPreview, Options, SpeechModel},
    model_download::{Manager, Status},
    received,
    settings::default_root,
};
use eardrop_process_experiment::Mode;
use eardrop_worker_experiment::Stage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, sync::Mutex};
use tauri::State;

#[derive(Default)]
struct Desktop {
    preview: LocalPreview,
    download: Manager,
    inbox: Option<(PathBuf, Vec<received::Received>)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    audio: Option<PathBuf>,
    received_index: Option<usize>,
    model: String,
    mode: String,
    diarization: String,
    stt_device: String,
    diar_device: String,
}

#[derive(Serialize)]
struct Recording<'a> {
    date: &'a str,
    mode: &'a str,
    duration: f64,
    status: &'a str,
}

#[tauri::command]
fn open_inbox(state: State<'_, Mutex<Desktop>>, folder: PathBuf) -> Result<Option<Value>, String> {
    if folder.is_dir() && !folder.join("catalog.sqlite3").exists() {
        state.lock().map_err(|e| e.to_string())?.inbox = None;
        return Ok(None);
    }
    let rows = received::list(&folder).map_err(|e| format!("수신 목록을 열 수 없습니다. {e}"))?;
    let view: Vec<_> = rows.iter().map(|row| Recording {
        date: &row.start_iso, mode: &row.mode, duration: row.duration_s, status: &row.status,
    }).collect();
    let view = serde_json::to_value(view).map_err(|e| e.to_string())?;
    state.lock().map_err(|e| e.to_string())?.inbox = Some((folder, rows));
    Ok(Some(view))
}

#[tauri::command]
fn open_saved_inbox(state: State<'_, Mutex<Desktop>>) -> Result<Option<Value>, String> {
    let path = locations::load()?.recordings;
    if !path.join("catalog.sqlite3").is_file() {
        return Ok(None);
    }
    open_inbox(state, path)
}

#[tauri::command]
fn start_job(state: State<'_, Mutex<Desktop>>, job: Job) -> Result<(), String> {
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    let (audio, start_iso, duration_s, mode) = match (job.audio, job.received_index) {
        (Some(path), None) => (path, String::new(), 0., match job.mode.as_str() {
            "memo" => Mode::Memo, "lecture" => Mode::Lecture, "meeting" => Mode::Meeting,
            _ => return Err("문서 형식을 선택하세요.".into()),
        }),
        (None, Some(index)) => {
            let (root, rows) = desktop.inbox.as_ref().ok_or("수신 폴더를 먼저 여세요.")?;
            let row = rows.get(index).ok_or("녹음을 다시 선택하세요.")?;
            let mode = if row.mode == "meeting" { Mode::Meeting } else { Mode::Memo };
            (row.audio_path(root).map_err(|e| e.to_string())?, row.start_iso.clone(), row.duration_s, mode)
        }
        _ => return Err("녹음 파일을 하나 선택하세요.".into()),
    };
    let title = audio.file_stem().and_then(|s| s.to_str()).unwrap_or("음성 기록").to_owned();
    let options = Options {
        model: SpeechModel::from_id(&job.model).ok_or("전사 모델을 선택하세요.")?,
        mode,
        diarization: if matches!(mode, Mode::Meeting) {
            Diarization::from_id(&job.diarization).ok_or("화자 구분 모델을 선택하세요.")?
        } else {
            Diarization::None
        },
        stt_device: job.stt_device.parse::<Device>().map_err(|_| "전사 장치를 확인하세요.")?,
        diar_device: job.diar_device.parse::<Device>().map_err(|_| "화자 구분 장치를 확인하세요.")?,
        engines: engine_directory().map_err(|e| e.to_string())?,
        title, start_iso, duration_s,
    };
    desktop.preview.start_with(audio, default_root().map_err(|e| e.to_string())?.join("models"), "ko", options)
        .map_err(str::to_owned)
}

#[derive(Serialize)]
struct Snapshot {
    stage: &'static str,
    download: &'static str,
    error: Option<&'static str>,
}

#[tauri::command]
fn status(state: State<'_, Mutex<Desktop>>) -> Result<Snapshot, String> {
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    let stage = desktop.preview.stage();
    Ok(Snapshot {
        stage: match stage {
            None => "idle", Some(Stage::Queued) => "queued",
            Some(Stage::Transcribing) => "transcribing", Some(Stage::Diarizing) => "diarizing",
            Some(Stage::Rendering) => "rendering", Some(Stage::Completed) => "completed",
            Some(Stage::Cancelled) => "cancelled", Some(Stage::Failed) => "failed",
        },
        download: match desktop.download.poll() {
            Status::Idle => "idle", Status::Running => "running", Status::Cancelling => "cancelling",
            Status::Completed => "completed", Status::Cancelled => "cancelled", Status::Failed => "failed",
        },
        error: matches!(stage, Some(Stage::Failed)).then(|| desktop.preview.error_message()),
    })
}

#[tauri::command]
fn transcript(state: State<'_, Mutex<Desktop>>) -> Result<Value, String> {
    state.lock().map_err(|e| e.to_string())?.preview.result()
        .map(|result| result.transcript.clone()).ok_or_else(|| "저장할 결과가 없습니다.".into())
}

#[tauri::command]
fn install_model(state: State<'_, Mutex<Desktop>>, id: String) -> Result<(), String> {
    let model = match id.as_str() {
        "nemotron" => Model::NemotronDiarizationQ8,
        "sherpa" => Model::SherpaSegmentation,
        _ => SpeechModel::from_id(&id).ok_or("모델을 선택하세요.")?.model(),
    };
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if desktop.download.start(model, default_root().map_err(|e| e.to_string())?.join("models")) {
        Ok(())
    } else {
        Err("모델 다운로드를 시작하지 못했습니다.".into())
    }
}

#[tauri::command]
fn cancel(state: State<'_, Mutex<Desktop>>, download: bool) -> Result<(), String> {
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if download { desktop.download.cancel(); } else { desktop.preview.cancel(); }
    Ok(())
}

#[tauri::command]
fn save_result(state: State<'_, Mutex<Desktop>>, path: PathBuf) -> Result<(), String> {
    let desktop = state.lock().map_err(|e| e.to_string())?;
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("html")) {
        let result = desktop.preview.result().ok_or("저장할 결과가 없습니다.")?;
        let html = report::render(&result.transcript);
        return eardrop_native_prototype::local_preview::write_new(&path, html.as_bytes()).map_err(|e| e.to_string());
    }
    desktop.preview.save_as(&path).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProcessingSettings {
    model: String,
    diarization: String,
    stt_device: String,
    diar_device: String,
}

#[tauri::command]
fn processing_settings() -> Result<ProcessingSettings, String> {
    let settings = eardrop_native_prototype::settings::SettingsStore::open(
        &default_root().map_err(|e| e.to_string())?,
    ).map_err(|e| e.to_string())?.data;
    Ok(ProcessingSettings {
        model: SpeechModel::from_id(&settings.stt_model).ok_or("전사 모델 설정을 확인하세요.")?.id().into(),
        diarization: settings.meeting_diar,
        stt_device: settings.stt_device,
        diar_device: settings.diar_device,
    })
}

#[tauri::command]
fn save_processing_settings(settings: ProcessingSettings) -> Result<(), String> {
    let mut store = eardrop_native_prototype::settings::SettingsStore::open(
        &default_root().map_err(|e| e.to_string())?,
    ).map_err(|e| e.to_string())?;
    store.data.stt_model = settings.model;
    store.data.meeting_diar = settings.diarization;
    store.data.stt_device = settings.stt_device;
    store.data.diar_device = settings.diar_device;
    store.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn window_smoke_enabled() -> bool {
    std::env::args_os().any(|arg| arg == "--smoke-window")
}

#[tauri::command]
fn finish_window_smoke(app: tauri::AppHandle) {
    if window_smoke_enabled() {
        app.exit(0);
    }
}

mod report;
mod locations;
use locations::{folders, set_folders};
#[cfg(windows)]
mod firmware;
#[cfg(windows)]
use firmware::{firmware_devices, firmware_progress, start_firmware};

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(Desktop::default()))
        .manage(locations::LocationLock::default());
    #[cfg(windows)]
    let builder = {
        use tauri::Manager;
        builder.manage(firmware::Firmware::default()).on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<firmware::Firmware>().busy() {
                    api.prevent_close();
                }
            }
        })
    };
    #[cfg(windows)]
    let builder = builder.invoke_handler(tauri::generate_handler![open_inbox, open_saved_inbox, start_job, status, transcript, folders, set_folders, processing_settings, save_processing_settings,
            install_model, cancel, save_result, firmware_devices, firmware_progress, start_firmware, window_smoke_enabled, finish_window_smoke]);
    #[cfg(not(windows))]
    let builder = builder.invoke_handler(tauri::generate_handler![open_inbox, open_saved_inbox, start_job, status, transcript, folders, set_folders, processing_settings, save_processing_settings,
            install_model, cancel, save_result, window_smoke_enabled, finish_window_smoke]);
    builder.run(tauri::generate_context!())
        .expect("이어들어 창을 열 수 없습니다.");
}
