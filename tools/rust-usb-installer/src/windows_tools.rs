use crate::{esptool, flash::IMAGE_NAME};
use std::{env, path::{Path, PathBuf}};

const DOWNLOAD: &str = include_str!("fetch-esptool.ps1");

fn system_program(path: &str) -> PathBuf {
    PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
        .join(path)
}

pub fn ports() -> Vec<String> {
    let Ok(output) = esptool::command(&system_program("reg.exe"))
        .args(["query", r"HKLM\HARDWARE\DEVICEMAP\SERIALCOMM"])
        .output()
    else {
        return Vec::new();
    };
    let mut ports: Vec<_> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().last())
        .filter(|port| {
            port.strip_prefix("COM").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        .map(str::to_owned)
        .collect();
    ports.sort();
    ports.dedup();
    ports
}

pub fn download_tool(folder: &Path) -> Result<PathBuf, String> {
    let output = esptool::command(&system_program(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            DOWNLOAD,
        ])
        .env("EARDROP_ESPTOOL_WORK", folder)
        .output()
        .map_err(|error| format!("USB 설치 도구 다운로드를 시작할 수 없습니다. {error}"))?;
    if !output.status.success() {
        return Err(
            "Espressif USB 설치 도구를 받거나 검증하지 못했습니다. 인터넷 연결을 확인하세요."
                .into(),
        );
    }
    let exe = folder.join("esptool.exe");
    let data = std::fs::read(&exe).map_err(|e| format!("USB 설치 도구를 읽을 수 없습니다. {e}"))?;
    if crate::flash::digest(&data)
        != "f8edeb5e81b9d36c0e181ca4d716644ff28495655fe66c97f08231bf3d00e73b"
    {
        return Err("USB 설치 도구의 SHA-256이 일치하지 않습니다.".into());
    }
    Ok(exe)
}

pub fn bundled_image() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let folder = exe.parent()?;
    [
        folder.join("지원").join("firmware").join(IMAGE_NAME),
        folder.join(IMAGE_NAME),
        folder.join("..").join("기기").join(IMAGE_NAME),
    ]
    .into_iter()
    .find(|file| file.is_file())
}
