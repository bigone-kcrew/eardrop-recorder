//! Engine diagnostics are the source of GPU device indices. OS inventory is informational.
use crate::{cohere::probe_engine, device::Device, local_preview::engine_path};
use serde::Serialize;
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::atomic::AtomicBool};

#[derive(Serialize)]
pub struct OptionInfo {
    pub id: String,
    pub label: String,
}

#[derive(Serialize)]
pub struct Hardware {
    pub threads: usize,
    pub memory_mib: Option<u64>,
    pub adapters: Vec<String>,
    pub stt_cpu: bool,
    pub stt_cpu_path: PathBuf,
    pub stt_cpu_error: Option<String>,
    pub diar_cpu: bool,
    pub diar_cpu_path: PathBuf,
    pub diar_cpu_error: Option<String>,
    pub stt: Vec<OptionInfo>,
    pub diar: Vec<OptionInfo>,
}

fn engine_devices(directory: &Path, name: &str, nemo: bool) -> Vec<OptionInfo> {
    let mut found = BTreeMap::new();
    let Ok(temp) = tempfile::tempdir() else { return Vec::new(); };
    for target in [Device::Cuda(0), Device::Vulkan(0)] {
        let executable = engine_path(directory, name, target);
        if !executable.is_file() { continue; }
        let args: &[&str] = if nemo { &["doctor", "--json"] } else { &["--diagnostics"] };
        let Ok(report) = probe_engine(&executable, temp.path(), args, &AtomicBool::new(false)) else { continue; };
        for (id, label) in parse_devices(&report, nemo) {
            let backend = id.parse::<Device>().ok().and_then(Device::gpu);
            if backend.map(|(name, _)| name) == target.gpu().map(|(name, _)| name) {
                found.insert(id, label);
            }
        }
    }
    found.into_iter().map(|(id, label)| OptionInfo { id, label }).collect()
}

fn parse_devices(report: &str, nemo: bool) -> Vec<(String, String)> {
    fn candidate(name: &str, description: &str) -> Option<(String, String)> {
        let lower = name.to_ascii_lowercase();
        for backend in ["cuda", "vulkan"] {
            if let Some(index) = lower.strip_prefix(backend) {
                let index = index.trim_start_matches(':').parse::<u32>().ok()?;
                let id = format!("{backend}:{index}");
                let label = if description.is_empty() { id.clone() } else { format!("{description} ({id})") };
                return Some((id, label));
            }
        }
        None
    }
    if nemo {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(report) else { return Vec::new(); };
        return json["devices"].as_array().into_iter().flatten().filter_map(|item| {
            let (id, label) = candidate(item["name"].as_str()?, item["description"].as_str().unwrap_or(""))?;
            id.parse::<Device>().ok()?.nemo_argument(report)?;
            Some((id, label))
        }).collect();
    }
    report.lines().filter_map(|line| {
        let rest = line.split_once(" name=")?.1;
        candidate(rest.split_ascii_whitespace().next()?, rest.split_once(" desc=").map_or("", |(_, desc)| desc.trim()))
    }).collect()
}

pub fn detect(directory: &Path) -> Hardware {
    fn probe(directory: &Path, name: &str, args: &[&str]) -> (PathBuf, Option<String>) {
        let executable = engine_path(directory, name, Device::Cpu);
        if !executable.is_file() {
            return (executable, Some("실행 파일을 찾지 못했습니다.".into()));
        }
        let error = tempfile::tempdir().map_err(|e| e.to_string()).and_then(|temp| {
            probe_engine(&executable, temp.path(), args, &AtomicBool::new(false))
                .map(|_| ()).map_err(|_| "엔진 진단에 실패했습니다. 동봉 DLL과 CPU용 배포본을 확인하세요.".to_owned())
        }).err();
        (executable, error)
    }
    let ((stt, (stt_cpu_path, stt_cpu_error)), (diar, (diar_cpu_path, diar_cpu_error))) = std::thread::scope(|scope| {
        let stt = scope.spawn(|| (engine_devices(directory, "crispasr", false), probe(directory, "crispasr", &["--diagnostics"])));
        let diar = (engine_devices(directory, "nemo-speech", true), probe(directory, "nemo-speech", &["doctor", "--json"]));
        (stt.join().expect("engine diagnostics"), diar)
    });
    Hardware {
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        memory_mib: memory_mib(),
        adapters: adapters(),
        stt_cpu: stt_cpu_error.is_none(),
        diar_cpu: diar_cpu_error.is_none(),
        stt_cpu_path, stt_cpu_error, diar_cpu_path, diar_cpu_error,
        stt, diar,
    }
}

#[cfg(target_os = "linux")]
fn memory_mib() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let value = info.lines().find_map(|line| line.strip_prefix("MemTotal:"))?;
    Some(value.split_whitespace().next()?.parse::<u64>().ok()? / 1024)
}

#[cfg(target_os = "windows")]
fn memory_mib() -> Option<u64> {
    powershell("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory")
        .trim().parse::<u64>().ok().map(|bytes| bytes / (1024 * 1024))
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn memory_mib() -> Option<u64> { None }

#[cfg(target_os = "windows")]
fn powershell(command: &str) -> String {
    let Ok(system_root) = std::env::var("SystemRoot") else { return String::new(); };
    let executable = Path::new(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let Ok(temp) = tempfile::tempdir() else { return String::new(); };
    let script = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {command}");
    probe_engine(&executable, temp.path(), &["-NoProfile", "-NonInteractive", "-Command", &script], &AtomicBool::new(false))
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn adapters() -> Vec<String> {
    powershell("Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }")
        .lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

#[cfg(target_os = "linux")]
fn adapters() -> Vec<String> {
    let mut cards = BTreeMap::new();
    for card in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let name = card.file_name().to_string_lossy().into_owned();
        if !name.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) { continue; }
        let dev = card.path().join("device");
        let Ok(vendor) = std::fs::read_to_string(dev.join("vendor")) else { continue; };
        let vendor = match vendor.trim() {
            "0x10de" => "NVIDIA", "0x1002" => "AMD Radeon", "0x8086" => "Intel", _ => "GPU",
        };
        let id = std::fs::read_to_string(dev.join("device")).unwrap_or_default();
        cards.insert(name.clone(), format!("{vendor} {} ({name})", id.trim()));
    }
    cards.into_values().collect()
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn adapters() -> Vec<String> { Vec::new() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_engine_supported_devices_including_integrated_graphics() {
        let report = "[0] cpu name=CPU desc=Host\n[1] gpu name=CUDA0 desc=NVIDIA RTX\n[2] integrated-gpu name=Vulkan1 desc=Radeon 680M";
        assert_eq!(parse_devices(report, false), [
            ("cuda:0".into(), "NVIDIA RTX (cuda:0)".into()),
            ("vulkan:1".into(), "Radeon 680M (vulkan:1)".into()),
        ]);
        let nemo = r#"{"features":{"backend_cuda":false,"backend_vulkan":true},"devices":[{"name":"CUDA0","type":"gpu"},{"name":"Vulkan1","type":"integrated-gpu"}]}"#;
        assert_eq!(parse_devices(nemo, true)[0].0, "vulkan:1");
        assert_eq!(parse_devices(nemo, true).len(), 1);
    }
}
