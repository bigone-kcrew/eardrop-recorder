#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(not(windows))]
mod cli;
mod esptool;
mod flash;
#[cfg(windows)]
mod windows;

fn main() {
    #[cfg(not(windows))]
    if let Err(error) = cli::run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    #[cfg(windows)]
    if let Err(error) = windows::run() {
        if !std::env::args_os().any(|arg| arg == "--smoke-window") {
            native_windows_gui::error_message("이어들어 펌웨어 설치", &error.to_string());
        }
        std::process::exit(1);
    }
}
