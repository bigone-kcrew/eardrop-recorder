use crate::flash::{self, Result};
use std::{ffi::OsStr, path::Path, process::Command};

pub fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd.stdin(std::process::Stdio::null());
    cmd
}

pub fn install(
    exe: &Path,
    port: &OsStr,
    image: &Path,
    backup_parent: &Path,
    mut status: impl FnMut(&str),
) -> Result<()> {
    let work = tempfile::tempdir().map_err(|e| format!("임시 폴더 오류. {e}"))?;
    status("펌웨어 이미지 확인");
    flash::stage_image(image, work.path())?;
    let backup_dir = tempfile::Builder::new()
        .prefix("eardrop-backup-")
        .tempdir_in(backup_parent)
        .map_err(|e| format!("백업 폴더를 만들 수 없습니다. {e}"))?
        .keep();
    status(&format!("백업 폴더  {}", backup_dir.display()));

    flash::flash(work.path(), &backup_dir.join("before-rust.bin"), runner(exe, port, status))
}

pub fn backup_only(exe: &Path, port: &OsStr, parent: &Path, status: impl FnMut(&str)) -> Result<std::path::PathBuf> {
    let mut run = runner(exe, port, status);
    flash::verify_device(&mut run)?;
    let folder = tempfile::Builder::new().prefix("eardrop-backup-").tempdir_in(parent)
        .map_err(|e| format!("백업 폴더를 만들 수 없습니다. {e}"))?;
    let path = folder.path().join("before-rust.bin");
    flash::backup_flash(&path, &mut run)?;
    Ok(folder.keep().join("before-rust.bin"))
}

// An absent warning means esptool accepted the normal boot reset request.
pub fn install_only(
    exe: &Path,
    port: &OsStr,
    image: &Path,
    mut status: impl FnMut(&str),
) -> Result<Option<String>> {
    let work = tempfile::tempdir().map_err(|e| format!("임시 폴더 오류. {e}"))?;
    status("펌웨어 이미지 SHA-256 확인");
    flash::stage_image(image, work.path())?;
    let mut run = runner(exe, port, status);
    flash::verify_device(&mut run)?;
    flash::write_flash(work.path(), &mut run)?;
    Ok(run("일반 부팅으로 재시작 요청", "chip_id", &[]).err())
}

fn runner<'a>(exe: &'a Path, port: &'a OsStr, mut status: impl FnMut(&str) + 'a)
    -> impl FnMut(&str, &'static str, &[&OsStr]) -> Result<String> + 'a
{
    move |step, op, args| {
    status(step);
    let mut cmd = command(exe);
    cmd.args(["--chip", "esp32s3", "--port"])
        .arg(port)
        .args(["--baud", "460800", "--after", if op == "chip_id" { "hard_reset" } else { "no_reset" }]);
    if op == "get_security_info" {
        cmd.arg("--no-stub");
    }
    let output = cmd
        .arg(op)
        .args(args)
        .output()
        .map_err(|e| format!("esptool을 실행할 수 없습니다. {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let details = stderr
            .lines()
            .chain(stdout.lines())
            .filter(|line| !line.trim().is_empty())
            .filter(|line| {
                line.contains("Error") || line.contains("error") || line.contains("failed")
            })
            .take(3)
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "{step} 단계가 실패했습니다. {}\n{details}",
            output.status
        ));
    }
    Ok(stdout.into_owned())
    }
}
