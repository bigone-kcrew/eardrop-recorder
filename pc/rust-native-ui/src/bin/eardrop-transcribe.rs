use eardrop_model_experiment::{download, Model};
use eardrop_native_prototype::device::Device;
use eardrop_native_prototype::local_preview::{
    engine_directory, Diarization, LocalPreview, Options, SpeechModel,
};
use eardrop_process_experiment::Mode;
use eardrop_worker_experiment::Stage;
use std::{ffi::OsString, path::PathBuf, sync::atomic::AtomicBool, time::Duration};

const USAGE: &str = "사용법
  eardrop-transcribe install MODEL --models DIR
  eardrop-transcribe INPUT --models DIR --output FILE [--model MODEL] [--mode MODE] [--diarization none|nemotron|sherpa-3dspeaker] [--stt-device DEVICE] [--diar-device DEVICE]

MODEL: whisper-tiny, whisper-small, whisper-medium, whisper-large-v3, whisper-large-v3-turbo, cohere-nano, cohere-2
DEVICE: cpu, cuda:N, vulkan:N (N은 0부터 시작)
MODE: memo, lecture, meeting
FILE 확장자: .txt, .md, .csv, .json
외부 엔진 경로는 --engines DIR로 지정할 수 있습니다. 기본값은 실행 파일 옆 engines 폴더입니다.
";

fn speech_model(name: &str) -> Result<SpeechModel, &'static str> {
    SpeechModel::from_id(name).ok_or("전사 모델 이름을 확인해 주세요.")
}

fn run(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let Some(first) = args.next() else {
        return Err(USAGE.into());
    };
    if first == "--help" || first == "-h" {
        print!("{USAGE}");
        return Ok(());
    }
    let installing = first == "install";
    let mut model = SpeechModel::Whisper;
    let mut mode = Mode::Memo;
    let mut diarization = Diarization::None;
    let mut stt_device = Device::Cpu;
    let mut diar_device = Device::Cpu;
    let mut model_dir = None;
    let mut engines = None;
    let mut output = None;
    let install = if installing {
        let name = args.next().ok_or("설치할 모델 이름을 지정해 주세요.")?;
        Some(if name == "sherpa-3dspeaker" {
            Model::SherpaSegmentation
        } else if name == "nemotron" {
            Model::NemotronDiarizationQ8
        } else {
            speech_model(name.to_str().ok_or("모델 이름을 확인해 주세요.")?)?.model()
        })
    } else {
        None
    };
    while let Some(flag) = args.next() {
        if flag == "--diarize" && !installing {
            diarization = Diarization::Nemotron;
            continue;
        }
        let value = args.next().ok_or("옵션 값을 지정해 주세요.")?;
        match flag.to_str() {
            Some("--models") => model_dir = Some(PathBuf::from(value)),
            Some("--engines") if !installing => engines = Some(PathBuf::from(value)),
            Some("--output") if !installing => output = Some(PathBuf::from(value)),
            Some("--model") if !installing => {
                model = speech_model(value.to_str().ok_or("모델 이름을 확인해 주세요.")?)?;
            }
            Some("--stt-device") if !installing => {
                stt_device = value
                    .to_str()
                    .ok_or("전사 장치를 확인해 주세요.")?
                    .parse()?;
            }
            Some("--diar-device") if !installing => {
                diar_device = value
                    .to_str()
                    .ok_or("화자 구분 장치를 확인해 주세요.")?
                    .parse()?;
            }
            Some("--diarization") if !installing => {
                diarization = value
                    .to_str()
                    .and_then(Diarization::from_id)
                    .ok_or("화자 구분 모델을 확인해 주세요.")?;
            }
            Some("--mode") if !installing => {
                mode = match value.to_str() {
                    Some("memo") => Mode::Memo,
                    Some("lecture") => Mode::Lecture,
                    Some("meeting") => Mode::Meeting,
                    _ => return Err("문서 종류를 확인해 주세요.".into()),
                };
            }
            _ => return Err(USAGE.into()),
        }
    }
    let model_dir = model_dir.ok_or("--models로 모델 폴더를 지정해 주세요.")?;
    if let Some(install) = install {
        let cancel = AtomicBool::new(false);
        let install_model = |model| download(model, &model_dir, &cancel)
            .map_err(|e| format!("모델 설치에 실패했습니다 ({e:?})."));
        install_model(install)?;
        if matches!(install, Model::SherpaSegmentation) {
            install_model(Model::SherpaEmbedding)?;
        }
        return Ok(());
    }
    let output = output.ok_or("--output으로 새 결과 파일을 지정해 주세요.")?;
    let extension = output
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["txt", "md", "csv", "json"].contains(&extension.as_str()) {
        return Err("결과 파일 확장자를 .txt, .md, .csv, .json 중에서 선택해 주세요.".into());
    }
    match output.symlink_metadata() {
        Ok(_) => return Err("같은 이름의 결과 파일이 있습니다.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("결과 파일 경로를 확인해 주세요.".into()),
    }
    if diarization != Diarization::None && !matches!(mode, Mode::Meeting) {
        return Err("--diarize는 --mode meeting과 함께 사용해 주세요.".into());
    }
    let engines = match engines {
        Some(path) => path,
        None => engine_directory().map_err(|_| "엔진 폴더를 확인해 주세요.")?,
    };
    let mut job = LocalPreview::default();
    let input = PathBuf::from(first);
    let title = input
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("로컬 전사")
        .to_owned();
    job.start_with(
        input,
        model_dir,
        "ko",
        Options {
            model,
            mode,
            diarization,
            stt_device,
            diar_device,
            engines,
            title,
            start_iso: String::new(),
            duration_s: 0.0,
            markers: Vec::new(),
        },
    )?;
    loop {
        match job.stage() {
            Some(Stage::Completed) => {
                return job
                    .save_as(&output)
                    .map_err(|e| format!("결과를 저장하지 못했습니다 ({}).", e.kind()));
            }
            Some(Stage::Failed) => return Err(job.error_message().into()),
            Some(Stage::Cancelled) => return Err("전사가 취소됐습니다.".into()),
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn main() -> std::process::ExitCode {
    match run(std::env::args_os().skip(1)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
