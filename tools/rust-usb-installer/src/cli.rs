use eardrop_firmware_install::esptool;
use std::{
    env,
    ffi::OsStr,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "configure") {
        let [_, port, rest @ ..] = args.as_slice() else {
            return Err("사용법: eardrop-firmware configure <포트> [--sync-time] [설정.json]".into());
        };
        let port = port.to_str().ok_or("USB 포트 형식을 확인하세요.")?;
        let mut sync = false;
        let mut config = None;
        for arg in rest {
            if arg == "--sync-time" { sync = true; }
            else if config.is_none() {
                let data = std::fs::read(arg).map_err(|_| "설정 파일을 읽지 못했습니다.")?;
                config = Some(serde_json::from_slice(&data).map_err(|_| "설정 파일의 JSON을 확인하세요.")?);
            } else { return Err("설정 파일은 하나만 지정하세요.".into()); }
        }
        let restart = eardrop_firmware_install::management::apply(port, sync, config)?;
        println!("{}", if restart { "설정을 저장했습니다. 기기를 재시작합니다." } else { "기기 시각을 동기화했습니다." });
        return Ok(());
    }
    let usage = "사용법: eardrop-firmware install <포트> <펌웨어.bin> <백업 폴더>\n\
                 eardrop-firmware configure <포트> [--sync-time] [설정.json]\n\
                 ESP32-S3-ePaper-1.54G (8MB) 전용입니다. esptool 4.11.0이 PATH에 있어야 합니다.";
    if args.is_empty() || matches!(args[0].to_str(), Some("--help" | "-h")) {
        println!("{usage}");
        return Ok(());
    }
    let [action, port, image, backup] = args.as_slice() else {
        return Err(usage.into());
    };
    if action != "install" || !Path::new(backup).is_dir() {
        return Err(format!("이미 있는 백업 폴더를 지정하세요.\n{usage}"));
    }
    println!("기기에서 평소 쓰던 SD 카드를 뺀 뒤 진행하세요.");
    println!("선택한 포트  {}", Path::new(port).display());
    println!("8MB 백업을 검증한 뒤 현재 펌웨어를 교체합니다.");
    print!("설치하려면 INSTALL을 입력하세요. ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if answer.trim() != "INSTALL" {
        println!("설치를 취소했습니다.");
        return Ok(());
    }
    let tool = PathBuf::from(OsStr::new("esptool.py"));
    esptool::install(&tool, port, Path::new(image), Path::new(backup), |status| {
        println!("{status}")
    })?;
    println!(
        "설치와 읽기 검증을 마쳤습니다. USB를 빼고 시험용 FAT32 카드를 넣어 기기를 다시 켜세요."
    );
    Ok(())
}
