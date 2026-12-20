#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eardrop_model_experiment::Model;
use eardrop_native_prototype::{
    device::Device,
    local_preview::{Diarization, LocalPreview, Options, SpeechModel},
    model_download::{Manager, Status},
    received,
    settings::default_root,
};
use eardrop_process_experiment::Mode;
use eardrop_worker_experiment::Stage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, sync::{Arc, Mutex}};
use tauri::State;

#[derive(Default)]
struct Desktop {
    preview: LocalPreview,
    download: Manager,
    inbox: Option<(PathBuf, Vec<received::Received>)>,
    summary: Option<Value>,
    document_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    audio: Option<PathBuf>,
    document_id: Option<String>,
    title: Option<String>,
    start_iso: Option<String>,
    duration_s: Option<f64>,
    markers: Option<Vec<f64>>,
    received_index: Option<usize>,
    received_id: Option<String>,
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
    source_id: Option<&'a str>,
    title: Option<&'a str>,
    id: Option<&'a str>,
}

#[tauri::command]
fn open_inbox(state: State<'_, Mutex<Desktop>>, folder: PathBuf) -> Result<Option<Value>, String> {
    if folder.is_dir() && !folder.join("catalog.sqlite3").exists() {
        state.lock().map_err(|e| e.to_string())?.inbox = None;
        return Ok(None);
    }
    let rows = received::list(&folder).map_err(|e| format!("수신 목록을 열 수 없습니다. {e}"))?;
    let view = inbox_view(&rows)?;
    state.lock().map_err(|e| e.to_string())?.inbox = Some((folder, rows));
    Ok(Some(view))
}

fn inbox_view(rows: &[received::Received]) -> Result<Value, String> {
    let view: Vec<_> = rows.iter().map(|row| Recording {
        date: &row.start_iso, mode: &row.mode, duration: row.duration_s, status: &row.status,
        source_id: row.source_id.as_deref(), id: row.local_id(), title: row.title.as_deref(),
    }).collect();
    serde_json::to_value(view).map_err(|e| e.to_string())
}

#[tauri::command]
fn refresh_inbox(state: State<'_, Mutex<Desktop>>, folder: PathBuf) -> Result<Option<Value>, String> {
    if !folder.join("catalog.sqlite3").is_file() { return Ok(None); }
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if !desktop.inbox.as_ref().is_some_and(|(current, _)| current == &folder) {
        return Ok(None);
    }
    let rows = received::list(&folder).map_err(|e| e.to_string())?;
    let view = inbox_view(&rows)?;
    desktop.inbox = Some((folder, rows));
    Ok(Some(view))
}

#[tauri::command]
fn manage_received(state: State<'_, Mutex<Desktop>>, id: String, title: Option<String>) -> Result<Value, String> {
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    let (root, rows) = desktop.inbox.as_mut().ok_or("수신 폴더를 먼저 여세요.")?;
    let row = rows.iter().find(|row| row.local_id() == Some(id.as_str())).ok_or("녹음을 다시 선택하세요.")?;
    received::manage(root, row, title.as_deref()).map_err(|e| format!("PC 녹음을 변경하지 못했습니다. {e}"))?;
    *rows = received::list(root).map_err(|e| e.to_string())?;
    inbox_view(rows)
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
    let mode = match job.mode.as_str() {
        "memo" | "lecture" => Mode::Memo,
        "meeting" => Mode::Meeting,
        _ => return Err("문서 형식을 선택하세요.".into()),
    };
    let (audio, start_iso, duration_s, markers, title) = match (job.audio, job.received_index) {
        (Some(path), None) => (path, job.start_iso.unwrap_or_default(), job.duration_s.unwrap_or_default(),
            job.markers.unwrap_or_default(), job.title),
        (None, Some(index)) => {
            let (root, rows) = desktop.inbox.as_ref().ok_or("수신 폴더를 먼저 여세요.")?;
            let row = if let Some(id) = job.received_id.as_deref() {
                rows.iter().find(|row| row.local_id() == Some(id))
            } else { rows.get(index) }.ok_or("녹음을 다시 선택하세요.")?;
            (row.audio_path(root).map_err(|e| e.to_string())?, row.start_iso.clone(), row.duration_s, row.markers.clone(), row.title.clone())
        }
        _ => return Err("녹음 파일을 하나 선택하세요.".into()),
    };
    let title = title.filter(|name| !name.is_empty()).unwrap_or_else(|| audio.file_stem().and_then(|s| s.to_str()).unwrap_or("음성 기록").to_owned());
    let options = Options {
        model: SpeechModel::from_id(&job.model).ok_or("전사 모델을 선택하세요.")?,
        mode,
        diarization: if matches!(mode, Mode::Meeting) {
            Diarization::from_id(&job.diarization).ok_or("화자 구분 모델을 선택하세요.")?
        } else {
            Diarization::None
        },
        stt_device: job.stt_device.parse::<Device>().map_err(|_| "전사 장치를 확인하세요.")?,
        diar_device: if matches!(mode, Mode::Meeting) && job.diarization == "nemotron" {
            job.diar_device.parse::<Device>().map_err(|_| "화자 구분 장치를 확인하세요.")?
        } else { Device::Cpu },
        engines: locations::engine_folder()?,
        title, start_iso, duration_s, markers,
    };
    desktop.preview.start_with(audio, default_root().map_err(|e| e.to_string())?.join("models"), "ko", options)
        .map_err(str::to_owned)?;
    desktop.summary = None;
    desktop.document_id = job.document_id;
    Ok(())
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
async fn transcript(app: tauri::AppHandle, auto_export: Option<bool>) -> Result<Option<String>, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let (id, document) = {
            let state = app.state::<Mutex<Desktop>>();
            let desktop = state.lock().map_err(|e| e.to_string())?;
            (desktop.document_id.clone().ok_or("녹음을 선택하세요.")?, result_document(&desktop)?)
        };
        library::store_document(&id, &document)?;
        if auto_export == Some(true) {
            let exported = (|| -> Result<(), String> {
                let token = library::document_token(&id)?;
                let audio = library::document_audio(&app, &token)?;
                report::export_bundle(&locations::load()?.output, &token, &document, audio.as_deref())
                    .map_err(|error| error.to_string())
            })();
            if let Err(error) = exported {
                return Ok(Some(format!("전사는 저장했습니다. 출력 폴더에 문서를 만들지 못했습니다. {error}")));
            }
        }
        Ok(None)
    }).await.map_err(|error| error.to_string())?
}

fn result_document(desktop: &Desktop) -> Result<Value, String> {
    let mut transcript = desktop.preview.result()
        .ok_or("저장할 결과가 없습니다.")?.transcript.clone();
    if let Some(summary) = &desktop.summary {
        transcript["summary"] = summary.clone();
        if let Some(title) = summary["title"].as_str().filter(|title| !title.trim().is_empty()) {
            transcript["title"] = Value::String(title.into());
        }
    }
    Ok(transcript)
}

#[tauri::command]
async fn summarize_result(app: tauri::AppHandle, destination: String, document_id: Option<String>) -> Result<Value, String> {
    use eardrop_compat::merge::Utterance;
    use tauri::Manager;
    let state = app.state::<Mutex<Desktop>>();
    let live_result = if document_id.is_none() {
        Some(state.lock().map_err(|e| e.to_string())?.preview.result().ok_or("요약할 결과가 없습니다.")?)
    } else { None };
    let mut document = if let Some(id) = &document_id {
        library::open_document(id.clone())?
    } else {
        live_result.as_ref().ok_or("요약할 결과가 없습니다.")?.transcript.clone()
    };
    let mode = document["mode"].as_str().unwrap_or("personal").to_owned();
    let edited = document_id.as_deref().map(|id| {
        library::document_token(id).and_then(|token| library::preview_document(&token))
    }).transpose()?;
    let input = edited.as_ref().unwrap_or(&document);
    let utterances: Vec<_> = input["utterances"].as_array().into_iter().flatten().filter_map(|turn| {
        Some(Utterance { start: turn["start"].as_f64()?, end: turn["end"].as_f64()?,
            speaker: turn["speaker"].as_i64(), text: turn["text"].as_str()?.into() })
    }).collect();
    let mut data = summary::store()?.data;
    data.memo_style = document["personal_style"].as_str().filter(|&s| s == "lecture").unwrap_or("memo").into();
    let connection = eardrop_native_prototype::llm_bridge::Connection::from_settings(&data);
    if destination != connection.destination()? { return Err("요약 서버가 변경됐습니다. 주소를 다시 확인하세요.".into()); }
    let summary = tauri::async_runtime::spawn_blocking(move || connection.summarize(true, &utterances, &mode))
        .await.map_err(|e| e.to_string())??;
    if let Some(id) = document_id {
        if let Some(title) = summary["title"].as_str().filter(|title| !title.trim().is_empty()) {
            document["title"] = Value::String(title.into());
        }
        document["summary"] = summary;
        library::store_document(&id, &document)?;
        return Ok(document);
    }
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if !desktop.preview.result().is_some_and(|current| live_result.as_ref().is_some_and(|result| Arc::ptr_eq(&current, result))) {
        return Err("전사 결과가 바뀌어 요약을 적용하지 않았습니다.".into());
    }
    desktop.summary = Some(summary);
    result_document(&desktop)
}

#[tauri::command]
fn install_model(state: State<'_, Mutex<Desktop>>, ids: Vec<String>) -> Result<(), String> {
    if !(1..=2).contains(&ids.len()) { return Err("설치할 모델을 선택하세요.".into()); }
    let models = ids.iter().map(|id| selected_model(id)).collect::<Result<Vec<_>, _>>()?;
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if desktop.download.start_many(models, default_root().map_err(|e| e.to_string())?.join("models")) {
        Ok(())
    } else {
        Err("모델 다운로드를 시작하지 못했습니다.".into())
    }
}

fn selected_model(id: &str) -> Result<Model, String> {
    match id {
        "nemotron" => Ok(Model::NemotronDiarizationQ8),
        "sherpa" => Ok(Model::SherpaSegmentation),
        _ => SpeechModel::from_id(id).map(SpeechModel::model).ok_or_else(|| "모델을 선택하세요.".into()),
    }
}

#[tauri::command]
fn model_size(id: String) -> Result<u64, String> {
    let bytes = selected_model(&id)?.download_bytes();
    Ok(if id == "sherpa" { bytes + Model::SherpaEmbedding.download_bytes() } else { bytes })
}

#[tauri::command]
fn model_files(ids: Vec<String>) -> Result<Vec<bool>, String> {
    let directory = default_root().map_err(|e| e.to_string())?.join("models");
    ids.iter().map(|id| {
        let model = selected_model(id)?;
        Ok(model.cached_size_matches(&directory)
            && (id != "sherpa" || Model::SherpaEmbedding.cached_size_matches(&directory)))
    }).collect()
}

#[tauri::command]
fn open_help(page: &str) -> Result<(), String> {
    let guide = if page == "guide" {
        std::env::current_exe().ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("이용안내.html")))
            .filter(|path| path.is_file())
    } else { None };
    let url = match page {
        "guide" => "https://github.com/bigone-kcrew/eardrop-recorder/blob/main/pc/tauri-desktop/이용안내.html",
        "repository" => "https://github.com/bigone-kcrew/eardrop-recorder",
        "releases" => "https://github.com/bigone-kcrew/eardrop-recorder/releases",
        "engines" => "https://github.com/bigone-kcrew/eardrop-recorder/blob/main/pc/rust-native-ui/LOCAL-TRANSCRIPTION.md#엔진-준비",
        _ => return Err("열 수 없는 안내입니다.".into()),
    };
    let target = guide.as_deref().map(|path| path.as_os_str()).unwrap_or_else(|| std::ffi::OsStr::new(url));
    #[cfg(windows)]
    let process = std::process::Command::new("explorer.exe").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let process = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let process = std::process::Command::new("xdg-open").arg(target).spawn();
    process.map(|_| ()).map_err(|_| "기본 브라우저를 열 수 없습니다.".into())
}

#[tauri::command]
fn cancel(state: State<'_, Mutex<Desktop>>, download: bool) -> Result<(), String> {
    let mut desktop = state.lock().map_err(|e| e.to_string())?;
    if download { desktop.download.cancel(); } else { desktop.preview.cancel(); }
    Ok(())
}

#[tauri::command]
async fn save_result(app: tauri::AppHandle, path: PathBuf, document_id: Option<String>, audio_mode: Option<String>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || save_result_file(&app, path, document_id, audio_mode.as_deref()))
        .await.map_err(|error| error.to_string())?
}

fn save_result_file(app: &tauri::AppHandle, path: PathBuf, document_id: Option<String>, audio_mode: Option<&str>) -> Result<bool, String> {
    use tauri::Manager;
    let document = if let Some(id) = &document_id {
        if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) {
            library::open_document(id.clone())?
        } else {
            library::preview_document(&library::document_token(id)?)?
        }
    } else {
        let state = app.state::<Mutex<Desktop>>();
        let desktop = state.lock().map_err(|e| e.to_string())?;
        result_document(&desktop)?
    };
    let ext = path.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "html" {
        let source = match (audio_mode, document_id.as_deref()) {
            (Some("none"), _) | (_, None) => None,
            (_, Some(id)) => library::document_audio(app, &library::document_token(id)?)?,
        };
        let result = match audio_mode {
            Some("embedded") => report::export_embedded(&path, &document, source.as_deref()),
            None | Some("separate" | "none") => report::export(&path, &document, source.as_deref()),
            _ => return Err("HTML 음성 저장 방식을 확인하세요.".into()),
        };
        return result.map_err(|error| error.to_string());
    }
    let bytes = match ext.as_str() {
        "json" => serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?,
        "md" | "csv" => {
            use eardrop_compat::minutes::{Minutes, render_md, render_csv};
            let data = Minutes::from_json(&document)?;
            if ext == "md" { render_md(&data) } else { format!("\u{feff}{}", render_csv(&data)) }.into_bytes()
        }
        "txt" => document["utterances"].as_array().into_iter().flatten().filter_map(|row| row["text"].as_str()).collect::<Vec<_>>().join("\n").into_bytes(),
        _ => return Err("저장 형식을 확인하세요.".into()),
    };
    eardrop_native_prototype::local_preview::write_new(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(false)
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
    let store = eardrop_native_prototype::settings::SettingsStore::open(
        &default_root().map_err(|e| e.to_string())?,
    ).map_err(|e| e.to_string())?;
    let saved = store.has_saved();
    let settings = store.data;
    Ok(ProcessingSettings {
        model: if !saved { SpeechModel::CohereNano.id().into() } else {
            SpeechModel::from_id(&settings.stt_model).ok_or("전사 모델 설정을 확인하세요.")?.id().into()
        },
        diarization: if !saved { "nemotron".into() } else { settings.meeting_diar },
        stt_device: if !saved { "auto".into() } else { settings.stt_device },
        diar_device: if !saved { "auto".into() } else { settings.diar_device },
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

#[path = "../../../../tools/rust-usb-installer/src/management.rs"]
mod management;

#[tauri::command]
async fn configure_device(app: tauri::AppHandle, port: String, synchronize: bool, settings: Option<Value>) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use tauri::Manager;
        if app.state::<firmware::Firmware>().busy() {
            return Err("펌웨어 백업이나 설치를 마친 뒤 기기 설정을 보내세요.".into());
        }
    }
    #[cfg(not(windows))]
    let _ = app;
    tauri::async_runtime::spawn_blocking(move || management::apply(&port, synchronize, settings))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn detect_hardware() -> Result<eardrop_native_prototype::hardware::Hardware, String> {
    let directory = locations::engine_folder()?;
    tauri::async_runtime::spawn_blocking(move || eardrop_native_prototype::hardware::detect(&directory))
        .await.map_err(|e| e.to_string())
}

fn smoke_log(step: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("EARDROP_WINDOW_SMOKE_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{step}");
        }
    }
}

#[tauri::command]
fn window_smoke_enabled() -> bool {
    let enabled = std::env::args_os().any(|arg| arg == "--smoke-window");
    if enabled { smoke_log("frontend IPC connected"); }
    enabled
}

#[tauri::command]
fn finish_window_smoke(app: tauri::AppHandle, passed: bool, step: String) {
    if window_smoke_enabled() {
        smoke_log(&step);
        app.exit(if passed { 0 } else { 1 });
    }
}

mod engine_install;
use engine_install::install_cpu_engine;
mod library;
use library::{available_documents, import_device_recording, local_recordings, document_preview, save_document_edits, remember_audio, rename_local_audio, forget_local_audio};
mod device_files;
use device_files::{copy_device_recording, device_catalog, format_device_sd, manage_device_recording};
mod report;
mod wifi_receiver;
use wifi_receiver::{create_wifi_pairing, initialize_wifi_receiver, start_wifi_receiver, stop_wifi_receiver, wifi_receiver_status, wifi_receiver_devices, revoke_wifi_device};
mod summary;
use summary::{summary_settings, save_summary_settings, test_summary_connection};
mod locations;
use locations::{engine_folder, folders, set_engine_folder, set_folders};
#[cfg(windows)]
mod firmware;
#[cfg(windows)]
use firmware::{firmware_devices, firmware_progress, start_firmware};

fn main() {
    smoke_log("starting application");
    let builder = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("eardrop-report", |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(report::respond(&app, request)));
        })
        .on_page_load(|_, payload| smoke_log(&format!("webview {:?}", payload.event())))
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(Desktop::default()))
        .manage(device_files::DeviceFiles::default())
        .manage(wifi_receiver::WifiReceiver::default())
        .manage(library::Library::default())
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
    let builder = builder.invoke_handler(tauri::generate_handler![open_inbox, open_saved_inbox, refresh_inbox, manage_received, start_job, status, transcript, folders, set_folders, engine_folder, set_engine_folder, processing_settings, save_processing_settings,
            install_model, model_files, model_size, install_cpu_engine, open_help, cancel, save_result, detect_hardware, configure_device, device_catalog, copy_device_recording, format_device_sd, manage_device_recording, local_recordings, remember_audio, rename_local_audio, forget_local_audio, import_device_recording, initialize_wifi_receiver, create_wifi_pairing, wifi_receiver_status, wifi_receiver_devices, revoke_wifi_device, start_wifi_receiver, stop_wifi_receiver, available_documents, document_preview, save_document_edits, summary_settings, save_summary_settings, test_summary_connection, summarize_result, firmware_devices, firmware_progress, start_firmware, window_smoke_enabled, finish_window_smoke]);
    #[cfg(not(windows))]
    let builder = builder.invoke_handler(tauri::generate_handler![open_inbox, open_saved_inbox, refresh_inbox, manage_received, start_job, status, transcript, folders, set_folders, engine_folder, set_engine_folder, processing_settings, save_processing_settings,
            install_model, model_files, model_size, install_cpu_engine, open_help, cancel, save_result, detect_hardware, configure_device, device_catalog, copy_device_recording, format_device_sd, manage_device_recording, local_recordings, remember_audio, rename_local_audio, forget_local_audio, import_device_recording, initialize_wifi_receiver, create_wifi_pairing, wifi_receiver_status, wifi_receiver_devices, revoke_wifi_device, start_wifi_receiver, stop_wifi_receiver, available_documents, document_preview, save_document_edits, summary_settings, save_summary_settings, test_summary_connection, summarize_result, window_smoke_enabled, finish_window_smoke]);
    builder.run(tauri::generate_context!())
        .expect("이어들어 창을 열 수 없습니다.");
}
