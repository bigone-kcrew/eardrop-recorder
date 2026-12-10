#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use native_windows_gui as nwg;

    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;

    let mut window = nwg::Window::default();
    let mut heading = nwg::Label::default();
    let mut description = nwg::Label::default();
    let mut list = nwg::ListView::default();
    let mut exit_button = nwg::Button::default();
    nwg::Window::builder()
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .size((880, 570))
        .title("이어들어 녹음기 — 네이티브 시험판")
        .build(&mut window)?;
    nwg::Label::builder()
        .text("이어들어 녹음기")
        .position((24, 24))
        .size((800, 28))
        .parent(&window)
        .build(&mut heading)?;
    nwg::Label::builder()
        .text("목록만 읽는 시험판입니다. 녹음 수신·처리·수정·삭제는 아직 지원하지 않습니다.\r\n정확한 목록을 보려면 기존 이어들어 PC를 종료한 뒤 실행하세요.")
        .position((24, 66))
        .size((800, 58))
        .parent(&window)
        .build(&mut description)?;
    nwg::ListView::builder()
        .position((24, 138))
        .size((800, 310))
        .list_style(nwg::ListViewStyle::Detailed)
        .parent(&window)
        .build(&mut list)?;
    for (index, (text, width)) in [("시작", 260), ("구분", 140), ("길이", 140), ("상태", 180)].iter().enumerate() {
        list.insert_column(nwg::InsertListViewColumn { index: Some(index as i32), width: Some(*width), text: Some((*text).into()), ..Default::default() });
    }
    list.set_headers_enabled(true);
    if !std::env::args().any(|arg| arg == "--smoke") {
        match eardrop_compat::recordings::data_dir().and_then(|root| eardrop_compat::list_recordings(&root)) {
            Ok(rows) => for row in rows {
                let date = row.start_iso.replace('T', " ");
                let mode = mode_label(&row.mode);
                let duration = format_duration(row.duration_s);
                let status = status_label(&row.status);
                list.insert_items_row(None, &[date.as_str(), mode, duration.as_str(), status]);
            },
            Err(_) => description.set_text("녹음 목록을 읽지 못했습니다. 기존 이어들어 PC를 종료한 뒤 다시 실행하세요.\r\n수신·처리·수정·삭제는 이 시험판에서 지원하지 않습니다."),
        }
    }
    nwg::Button::builder()
        .text("닫기")
        .position((24, 466))
        .size((110, 32))
        .parent(&window)
        .build(&mut exit_button)?;

    let window_handle = window.handle;
    let button_handle = exit_button.handle;
    let handler = nwg::full_bind_event_handler(&window.handle, move |event, _, handle| {
        if (event == nwg::Event::OnWindowClose && handle == window_handle)
            || (event == nwg::Event::OnButtonClick && handle == button_handle) {
            nwg::stop_thread_dispatch();
        }
    });
    if !std::env::args().any(|arg| arg == "--smoke") {
        nwg::dispatch_thread_events();
    }
    nwg::unbind_event_handler(&handler);
    Ok(())
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn mode_label(mode: &str) -> &'static str {
    match mode { "meeting" => "회의", "personal" => "음성 메모", _ => "기타" }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn status_label(status: &str) -> &'static str {
    match status { "received" => "받음", "processing" => "처리 중", "done" => "완료", "failed" => "실패", _ => "알 수 없음" }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn format_duration(duration: f64) -> String {
    let sec = if duration.is_finite() && duration > 0.0 { duration as u64 } else { 0 };
    if sec >= 60 { format!("{}분 {}초", sec / 60, sec % 60) } else { format!("{sec}초") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_display_handles_known_and_invalid_values() {
        assert_eq!(mode_label("meeting"), "회의");
        assert_eq!(status_label("failed"), "실패");
        assert_eq!(status_label("private-data"), "알 수 없음");
        assert_eq!(format_duration(61.3), "1분 1초");
        assert_eq!(format_duration(f64::NAN), "0초");
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("이 시험판은 Windows 네이티브 화면입니다.");
}
