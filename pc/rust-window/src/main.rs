#![windows_subsystem = "windows"]

use std::{env, path::PathBuf, thread, time::Duration};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{PageLoadEvent, WebViewBuilder};

fn local_origin(url: &str) -> Option<String> {
    let port = url.strip_prefix("http://127.0.0.1:")?.strip_suffix('/')?;
    let port = port.parse::<u16>().ok()?;
    if port == 0 { return None; }
    Some(format!("http://127.0.0.1:{port}"))
}

#[derive(Debug, PartialEq)]
enum Navigation { Local, External, Reject }

fn navigation(origin: &str, requested: &str) -> Navigation {
    if requested == origin || requested.strip_prefix(origin).is_some_and(|rest| rest.starts_with('/')) {
        Navigation::Local
    } else if requested.starts_with("https://") || requested.starts_with("http://") {
        Navigation::External
    } else {
        Navigation::Reject
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let url = args.next().ok_or("missing local URL")?;
    let origin = local_origin(&url).ok_or("invalid local URL")?;
    let mode = args.next();
    let smoke = mode.as_deref() == Some("--smoke");
    let download_smoke = mode.as_deref() == Some("--smoke-download");
    let download_path = if download_smoke {
        let path = PathBuf::from(args.next().ok_or("missing download path")?);
        if !path.is_absolute() { return Err("download path must be absolute".into()); }
        Some(path)
    } else { None };
    if smoke || download_smoke {
        thread::spawn(|| { thread::sleep(Duration::from_secs(30)); std::process::exit(1); });
    }
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("이어들어 녹음기")
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .build(&event_loop)?;
    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_navigation_handler(move |requested| {
            match navigation(&origin, &requested) {
                Navigation::Local => true,
                Navigation::External => { let _ = open::that(&requested); false }
                Navigation::Reject => false,
            }
        })
        .with_on_page_load_handler(move |event, _url| {
            if smoke && matches!(event, PageLoadEvent::Finished) { std::process::exit(0); }
        })
        .with_download_started_handler(move |_url, path| {
            if let Some(ref destination) = download_path { *path = destination.clone(); }
            true
        })
        .with_download_completed_handler(move |_url, _path, success| {
            if download_smoke { std::process::exit(if success { 0 } else { 1 }); }
        })
        .build(&window)?;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{local_origin, navigation, Navigation};
    #[test]
    fn only_loopback_root_url_is_accepted() {
        assert_eq!(local_origin("http://127.0.0.1:1234/").as_deref(), Some("http://127.0.0.1:1234"));
        for value in ["http://127.0.0.1:0/", "http://127.0.0.1:99999/", "http://evil:1234/", "http://127.0.0.1:1234/path"] {
            assert_eq!(local_origin(value), None);
        }
    }
    #[test]
    fn navigation_stays_on_origin_and_rejects_file_urls() {
        let origin = "http://127.0.0.1:8765";
        assert_eq!(navigation(origin, "http://127.0.0.1:8765/results"), Navigation::Local);
        assert_eq!(navigation(origin, "http://127.0.0.1:87650/results"), Navigation::External);
        assert_eq!(navigation(origin, "https://example.org/"), Navigation::External);
        assert_eq!(navigation(origin, "file:///C:/secret"), Navigation::Reject);
        assert_eq!(navigation(origin, "javascript:alert(1)"), Navigation::Reject);
    }
}
