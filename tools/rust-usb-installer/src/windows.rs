use crate::{esptool, flash::IMAGE_NAME};
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    thread,
};

const DOWNLOAD: &str = include_str!("fetch-esptool.ps1");

fn system_program(path: &str) -> PathBuf {
    PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
        .join(path)
}

fn ports() -> Vec<String> {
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

fn download_tool(folder: &Path) -> Result<PathBuf, String> {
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

fn bundled_image() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let folder = exe.parent()?;
    [
        folder.join(IMAGE_NAME),
        folder.join("..").join("기기").join(IMAGE_NAME),
    ]
    .into_iter()
    .find(|file| file.is_file())
}

enum Update {
    Progress(String),
    Done(Result<(), String>),
}

#[derive(Default)]
struct Ui {
    window: nwg::Window,
    intro: nwg::Label,
    port: nwg::ComboBox<String>,
    refresh: nwg::Button,
    image: nwg::Label,
    select_image: nwg::Button,
    install: nwg::Button,
    log: nwg::TextBox,
    notice: nwg::Notice,
    image_dialog: nwg::FileDialog,
    backup_dialog: nwg::FileDialog,
}

impl Ui {
    fn refresh(&self) {
        let available = ports();
        let selected = self.port.selection_string();
        let index = selected.and_then(|name| available.iter().position(|port| port == &name));
        self.port.set_collection(available);
        self.port.set_selection(index);
    }

    fn update_image(&self, image: Option<&Path>) {
        let name = image.and_then(Path::file_name).map(OsStr::to_string_lossy);
        self.image.set_text(
            name.as_deref()
                .unwrap_or("펌웨어 이미지 (.bin)를 선택하세요."),
        );
    }

    fn append(&self, text: &str) {
        self.log.appendln(text);
    }

    fn busy(&self, active: bool) {
        self.port.set_enabled(!active);
        self.refresh.set_enabled(!active);
        self.select_image.set_enabled(!active);
        self.install.set_enabled(!active);
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;
    let mut ui = Ui::default();
    nwg::Window::builder()
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .center(true)
        .size((590, 425))
        .title("이어들어 녹음기 펌웨어 설치")
        .build(&mut ui.window)?;
    nwg::Label::builder().text("Waveshare ESP32-S3-ePaper-1.54G (8MB) 전용\r\n기기를 끄고 평소 쓰던 SD 카드를 뺀 뒤 USB로 연결하세요.")
        .position((20, 18)).size((550, 50)).parent(&ui.window).build(&mut ui.intro)?;
    nwg::ComboBox::builder()
        .position((20, 78))
        .size((240, 145))
        .parent(&ui.window)
        .build(&mut ui.port)?;
    nwg::Button::builder()
        .text("포트 새로고침")
        .position((270, 76))
        .size((140, 32))
        .parent(&ui.window)
        .build(&mut ui.refresh)?;
    nwg::Label::builder()
        .position((20, 132))
        .size((364, 32))
        .parent(&ui.window)
        .build(&mut ui.image)?;
    nwg::Button::builder()
        .text("이미지 선택")
        .position((400, 123))
        .size((150, 34))
        .parent(&ui.window)
        .build(&mut ui.select_image)?;
    nwg::TextBox::builder()
        .readonly(true)
        .position((20, 175))
        .size((530, 150))
        .parent(&ui.window)
        .build(&mut ui.log)?;
    nwg::Button::builder()
        .text("백업 후 설치")
        .position((400, 342))
        .size((150, 38))
        .parent(&ui.window)
        .build(&mut ui.install)?;
    nwg::Notice::builder()
        .parent(&ui.window)
        .build(&mut ui.notice)?;
    nwg::FileDialog::builder()
        .title("USB 펌웨어 이미지 선택")
        .filters("펌웨어(*.bin)")
        .action(nwg::FileDialogAction::Open)
        .build(&mut ui.image_dialog)?;
    nwg::FileDialog::builder()
        .title("기존 펌웨어 백업을 보관할 폴더 선택")
        .action(nwg::FileDialogAction::OpenDirectory)
        .build(&mut ui.backup_dialog)?;
    if env::args_os().nth(1).as_deref() == Some(OsStr::new("--smoke-window")) {
        return Ok(());
    }
    ui.refresh();
    let image = RefCell::new(bundled_image());
    ui.update_image(image.borrow().as_deref());
    ui.append("COM 포트를 선택하세요. 목록이 비면 BOOT를 누른 채 USB를 다시 연결해 보세요.");
    let busy = Cell::new(false);
    let ui = Rc::new(ui);
    let controls = ui.clone();
    let (tx, rx) = mpsc::channel();

    let handler = nwg::full_bind_event_handler(&ui.window.handle, move |event, data, handle| {
        let ui = &controls;
        match event {
            nwg::Event::OnWindowClose if handle == ui.window.handle => {
                if let nwg::EventData::OnWindowClose(close) = data {
                    close.close(!busy.get());
                }
                if !busy.get() {
                    nwg::stop_thread_dispatch();
                }
            }
            nwg::Event::OnNotice if handle == ui.notice.handle => {
                for update in rx.try_iter() {
                    match update {
                        Update::Progress(message) => ui.append(&message),
                        Update::Done(result) => {
                            busy.set(false);
                            ui.busy(false);
                            match result {
                                Ok(()) => ui.append("설치와 검증을 마쳤습니다. USB를 빼고 시험용 FAT32 카드를 넣어 다시 켜세요."),
                                Err(error) => ui.append(&format!("{error}\r\n백업 폴더를 보관하세요.")),
                            }
                        }
                    }
                }
            }
            nwg::Event::OnButtonClick if handle == ui.refresh.handle => ui.refresh(),
            nwg::Event::OnButtonClick if handle == ui.select_image.handle => {
                if ui.image_dialog.run(Some(&ui.window)) {
                    if let Ok(file) = ui.image_dialog.get_selected_item() {
                        image.replace(Some(PathBuf::from(file)));
                        ui.update_image(image.borrow().as_deref());
                    }
                }
            }
            nwg::Event::OnButtonClick if handle == ui.install.handle && !busy.get() => {
                let (Some(port), Some(source)) =
                    (ui.port.selection_string(), image.borrow().clone())
                else {
                    ui.append("COM 포트와 펌웨어 이미지를 선택하세요.");
                    return;
                };
                if !ui.backup_dialog.run(Some(&ui.window)) {
                    return;
                }
                let Ok(backup) = ui.backup_dialog.get_selected_item() else {
                    return;
                };
                let content = format!(
                    "{port}에 연결된 녹음기의 펌웨어를 교체할까요?\n\nSD 카드를 빼고 도중에 USB를 분리하지 마세요.\n공식 도구를 내려받으려면 인터넷이 필요합니다.\n기존 펌웨어는 선택한 폴더에 백업합니다."
                );
                if nwg::modal_message(
                    &ui.window,
                    &nwg::MessageParams {
                        title: "펌웨어 설치 확인",
                        content: &content,
                        buttons: nwg::MessageButtons::YesNo,
                        icons: nwg::MessageIcons::Question,
                    },
                ) != nwg::MessageChoice::Yes
                {
                    return;
                }
                busy.set(true);
                ui.busy(true);
                ui.log.set_text("");
                let tx = tx.clone();
                let notice = ui.notice.sender();
                thread::spawn(move || {
                    let send = |update| {
                        let _ = tx.send(update);
                        notice.notice();
                    };
                    let result = (|| {
                        send(Update::Progress(
                            "공식 USB 설치 도구 받는 중 (약 43MB)".into(),
                        ));
                        let tool_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                        let exe = download_tool(tool_dir.path())?;
                        esptool::install(
                            &exe,
                            OsStr::new(&port),
                            &source,
                            Path::new(&backup),
                            |step| send(Update::Progress(step.into())),
                        )
                    })();
                    send(Update::Done(result));
                });
            }
            _ => {}
        }
    });
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    Ok(())
}
