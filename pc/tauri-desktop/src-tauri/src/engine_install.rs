#[cfg(all(windows, target_arch = "x86_64"))]
fn install(package: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::{fs, io::{Read, Write}, os::windows::process::CommandExt, process::Command, time::Duration};

    let (release_url, filename, hash, name, archive_dir, size) = match package {
        "crispasr" => (
            "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.59/",
            "crispasr-windows-x86_64-cpu.zip",
            "e1e5ecb3e3bf11abedc8480a55238b98b39b2b9cf9cc60916dd550e4108a27dd",
            "crispasr", "crispasr-windows-x86_64-cpu", 9_998_643,
        ),
        "nemo-speech" => (
            "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/",
            "nemo-speech-0.3.1-windows-x86_64-cpu.zip",
            "18b422adc6866fcc0778c6505a5ea0bd5d4e10e4916cde6b8687b63ac25ae3c8",
            "nemo-speech", "nemo-speech-0.3.1-windows-x86_64-cpu", 8_704_456,
        ),
        _ => return Err("설치할 엔진을 확인하세요.".into()),
    };
    let root = super::locations::engine_folder()?;
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let target = root.join(name);
    if target.try_exists().map_err(|e| e.to_string())? {
        return Err(format!("기존 엔진 폴더가 있습니다. 폴더를 먼저 확인하세요. {}", target.display()));
    }
    let stage = tempfile::tempdir_in(&root).map_err(|e| e.to_string())?;
    let zip = stage.path().join(filename);
    let client = reqwest::blocking::Client::builder().https_only(true)
        .timeout(Duration::from_secs(180)).build().map_err(|e| e.to_string())?;
    let mut response = client.get(format!("{release_url}{filename}")).send()
        .and_then(|result| result.error_for_status()).map_err(|e| format!("엔진 다운로드 실패. {e}"))?
        .take(size + 1);
    let mut bytes = Vec::new();
    response.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 != size || format!("{:x}", Sha256::digest(&bytes)) != hash {
        return Err("공식 엔진 파일의 SHA-256 검증에 실패했습니다.".into());
    }
    let mut file = fs::File::create(&zip).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    drop(file);
    let extracted = stage.path().join("contents");
    let windows = std::env::var_os("SystemRoot").ok_or("Windows 시스템 경로를 확인하세요.")?;
    let status = Command::new(std::path::PathBuf::from(windows).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; Expand-Archive -LiteralPath $env:EARDROP_ENGINE_ZIP -DestinationPath $env:EARDROP_ENGINE_OUT"])
        .env("EARDROP_ENGINE_ZIP", &zip).env("EARDROP_ENGINE_OUT", &extracted)
        .creation_flags(0x08000000).status().map_err(|e| e.to_string())?;
    if !status.success() { return Err("검증된 엔진 ZIP을 풀지 못했습니다.".into()); }
    let unpacked = extracted.join(archive_dir);
    let exe = format!("{name}.exe");
    if !unpacked.join(&exe).is_file() && !unpacked.join("bin").join(&exe).is_file() {
        return Err("엔진 ZIP 안에서 실행 파일을 찾지 못했습니다.".into());
    }
    fs::rename(unpacked, target).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_cpu_engine(package: String) -> Result<(), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    return tauri::async_runtime::spawn_blocking(move || install(&package)).await.map_err(|e| e.to_string())?;

    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = package;
        Err("Windows x64에서 CPU 엔진 자동 설치를 지원합니다.".into())
    }
}
