use sha2::{Digest, Sha256};
use std::{ffi::OsStr, fs, path::Path};

pub const IMAGE_NAME: &str = "eardrop-rust-esp32s3-usb.bin";
const IMAGE_SHA256: &str = "30c8b57d6cf68dca351ca1213ed8f7da506e3f07cdcb881af3f0a89b5cf41b1c";
const FLASH_BYTES: usize = 8 * 1024 * 1024;
pub type Result<T> = std::result::Result<T, String>;

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn check_image(data: &[u8]) -> Result<()> {
    if digest(data) != IMAGE_SHA256 {
        return Err("지원하는 Rust 시험판 USB 이미지와 SHA-256이 다릅니다.".into());
    }
    Ok(())
}

pub fn stage_image(source: &Path, work: &Path) -> Result<()> {
    let target = work.join(IMAGE_NAME);
    let data = fs::read(source).map_err(|e| format!("이미지를 읽을 수 없습니다. {e}"))?;
    check_image(&data)?;
    fs::write(target, data).map_err(|e| format!("이미지를 준비할 수 없습니다. {e}"))
}

fn check_device(flash_info: &str, security: &str) -> Result<()> {
    if !flash_info
        .lines()
        .any(|line| line.trim() == "Detected flash size: 8MB")
    {
        return Err("기기의 플래시 용량이 8MB로 확인되지 않았습니다.".into());
    }
    for setting in ["Secure Boot", "Flash Encryption"] {
        let prefix = format!("{setting}: ");
        let mut values = security
            .lines()
            .filter_map(|line| line.trim().strip_prefix(&prefix));
        if values.next() != Some("Disabled") || values.next().is_some() {
            return Err(format!("{setting}이 꺼져 있는지 확인할 수 없습니다."));
        }
    }
    Ok(())
}

pub fn flash(
    work: &Path,
    backup: &Path,
    mut run: impl FnMut(&str, &'static str, &[&OsStr]) -> Result<String>,
) -> Result<()> {
    verify_device(&mut run)?;
    backup_flash(backup, &mut run)?;
    write_flash(work, &mut run)
}

pub fn verify_device(
    mut run: impl FnMut(&str, &'static str, &[&OsStr]) -> Result<String>,
) -> Result<()> {
    let flash_info = run("플래시 용량 확인", "flash_id", &[])?;
    let security = run("기기 보안 상태 확인", "get_security_info", &[])?;
    check_device(&flash_info, &security)
}

pub fn backup_flash(
    backup: &Path,
    mut run: impl FnMut(&str, &'static str, &[&OsStr]) -> Result<String>,
) -> Result<()> {

    let backup_file = backup.as_os_str();
    let zero = OsStr::new("0");
    run(
        "기존 펌웨어 8MB 백업",
        "read_flash",
        &[zero, OsStr::new("0x800000"), backup_file],
    )?;
    let data = fs::read(backup).map_err(|e| format!("백업을 읽을 수 없습니다. {e}"))?;
    if data.len() != FLASH_BYTES {
        return Err("백업 크기가 8MB와 다릅니다.".into());
    }
    run(
        "기존 펌웨어와 백업 비교",
        "verify_flash",
        &[zero, backup_file],
    )?;
    let save_backup = || -> std::io::Result<()> {
        use std::io::Write;
        fs::OpenOptions::new()
            .write(true)
            .open(backup)?
            .sync_all()?;
        let mut checksum = fs::File::create(backup.with_file_name("SHA256SUMS.txt"))?;
        writeln!(checksum, "{}  before-rust.bin", digest(&data))?;
        checksum.sync_all()
    };
    save_backup().map_err(|e| format!("백업이나 SHA-256을 저장하지 못했습니다. {e}"))
}

pub fn write_flash(
    work: &Path,
    mut run: impl FnMut(&str, &'static str, &[&OsStr]) -> Result<String>,
) -> Result<()> {

    let image = work.join(IMAGE_NAME);
    let args = [OsStr::new("0"), image.as_os_str()];
    run("새 펌웨어 쓰기", "write_flash", &args)?;
    run("새 펌웨어 검증", "verify_flash", &args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_flash_size_or_unknown_security() {
        assert!(check_device(
            "Detected flash size: 8MB",
            "Secure Boot: Disabled\nFlash Encryption: Disabled"
        )
        .is_ok());
        assert!(check_device(
            "Detected flash size: 4MB",
            "Secure Boot: Disabled\nFlash Encryption: Disabled"
        )
        .is_err());
        assert!(check_device("Detected flash size: 8MB", "Secure Boot: Disabled").is_err());
        assert!(check_device(
            "Detected flash size: 8MB",
            "Secure Boot: Disabled\nFlash Encryption: Enabled"
        )
        .is_err());
    }

    #[test]
    fn failed_backup_verification_prevents_writing() {
        let work = tempfile::tempdir().unwrap();
        let backup = work.path().join("before-rust.bin");
        let mut calls = Vec::new();
        let result = flash(work.path(), &backup, |_, op, _| {
            calls.push(op);
            match op {
                "flash_id" => Ok("Detected flash size: 8MB".into()),
                "get_security_info" => {
                    Ok("Secure Boot: Disabled\nFlash Encryption: Disabled".into())
                }
                "read_flash" => {
                    std::fs::File::create(&backup)
                        .unwrap()
                        .set_len(8_388_608)
                        .unwrap();
                    Ok(String::new())
                }
                "verify_flash" => Err("comparison failed".into()),
                _ => panic!("unexpected operation: {op}"),
            }
        });
        assert!(result.is_err());
        assert_eq!(
            calls,
            [
                "flash_id",
                "get_security_info",
                "read_flash",
                "verify_flash"
            ]
        );
        assert!(backup.exists());
    }

    #[test]
    fn install_writes_and_verifies_without_reading_a_backup() {
        let mut calls = Vec::new();
        write_flash(Path::new("."), |_, op, args| {
            calls.push(op);
            assert_eq!(args, [OsStr::new("0"), Path::new(".").join(IMAGE_NAME).as_os_str()]);
            Ok(String::new())
        }).unwrap();
        assert_eq!(calls, ["write_flash", "verify_flash"]);
    }

    #[test]
    fn backup_reads_and_verifies_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("before-rust.bin");
        let mut calls = Vec::new();
        backup_flash(&path, |_, op, _| {
            calls.push(op);
            if op == "read_flash" {
                fs::File::create(&path).unwrap().set_len(FLASH_BYTES as u64).unwrap();
            }
            Ok(String::new())
        }).unwrap();
        assert_eq!(calls, ["read_flash", "verify_flash"]);
        assert!(dir.path().join("SHA256SUMS.txt").is_file());
    }

    #[test]
    fn rejects_a_modified_image_before_starting() {
        assert!(check_image(b"incorrect image").is_err());
    }
}
