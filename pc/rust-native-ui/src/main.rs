#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use eardrop_native_prototype::state::{Draft, Page, Provider};
    use native_windows_gui as nwg;
    use std::{cell::{Cell, RefCell}, rc::Rc};

    #[derive(Default)]
    struct Ui {
        window: nwg::Window,
        home_button: nwg::Button, results_button: nwg::Button, settings_button: nwg::Button,
        home: nwg::Frame, results: nwg::Frame, settings: nwg::Frame,
        home_list: nwg::ListView, result_list: nwg::ListView,
        provider: nwg::ComboBox<String>, meeting_diar: nwg::ComboBox<String>,
        memo_diar: nwg::ComboBox<String>, speech_model: nwg::ComboBox<String>,
        memo_style: nwg::ComboBox<String>,
        url: nwg::TextInput, model: nwg::TextInput, key: nwg::TextInput,
        header_name: nwg::TextInput, header_value: nwg::TextInput,
        timeout: nwg::TextInput, output: nwg::TextInput, ingest_port: nwg::TextInput,
        copy_audio: nwg::CheckBox, auto_process: nwg::CheckBox,
        save: nwg::Button,
        labels: Vec<nwg::Label>,
    }
    fn list_columns(list: &nwg::ListView) {
        for (index, (text, width)) in [("시작", 260), ("구분", 140), ("길이", 140), ("상태", 180)].iter().enumerate() {
            list.insert_column(nwg::InsertListViewColumn { index: Some(index as i32), width: Some(*width), text: Some((*text).into()), ..Default::default() });
        }
        list.set_headers_enabled(true);
    }

    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;
    let mut ui = Ui::default();
    nwg::Window::builder().flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .size((880, 720)).title("이어들어 녹음기 — 네이티브 시험판").build(&mut ui.window)?;
    nwg::Button::builder().text("받은 녹음").position((24,18)).size((125,34)).parent(&ui.window).build(&mut ui.home_button)?;
    nwg::Button::builder().text("결과").position((156,18)).size((125,34)).parent(&ui.window).build(&mut ui.results_button)?;
    nwg::Button::builder().text("설정 예시").position((288,18)).size((125,34)).parent(&ui.window).build(&mut ui.settings_button)?;
    for frame in [&mut ui.home, &mut ui.results, &mut ui.settings] {
        nwg::Frame::builder().position((20,70)).size((825,600)).parent(&ui.window).build(frame)?;
    }
    // The labels are owned by Ui; the frames remain alive for all navigation.
    let mut label_controls = Vec::new();
    let mut add_label = |parent: &nwg::Frame, text, position, size| -> Result<(), nwg::NwgError> {
        let mut c = nwg::Label::default();
        nwg::Label::builder().text(text).position(position).size(size).parent(parent).build(&mut c)?;
        label_controls.push(c); Ok(())
    };
    add_label(&ui.home, "녹음 목록을 읽기만 합니다. 수신·처리·수정·삭제는 미지원입니다.\r\n기존 이어들어 PC를 종료한 뒤 실행하세요.", (0,0), (800,52))?;
    add_label(&ui.results, "완료 상태의 녹음 목록입니다. 회의록 열기와 수정은 아직 지원하지 않습니다.", (0,0), (800,42))?;
    add_label(&ui.settings, "입력 예시: 기존 설정을 불러오거나 저장하지 않습니다. 실제 키를 입력하지 마세요.", (0,0), (800,38))?;
    for (text,y) in [("AI 공급자",48),("API 주소",88),("AI 모델",128),("API 키",168),("인증 헤더 이름",208),("인증 헤더 값",248),("제한 시간(초)",288),("음성 인식 모델",328),("회의 화자 구분",368),("음성 메모 화자 구분",408),("출력 폴더",448)] {
        add_label(&ui.settings, text, (0,y), (175,28))?;
    }
    add_label(&ui.settings, "기기 수신 포트", (0,488), (175,28))?;
    add_label(&ui.settings, "문서 형식", (558,408), (80,28))?;
    add_label(&ui.settings, "입력은 이 창에서만 유지되며 닫으면 사라집니다. AI 연결·저장은 아직 미지원입니다.", (0,526), (800,30))?;
    ui.labels = label_controls;
    nwg::ListView::builder().position((0,62)).size((800,440)).list_style(nwg::ListViewStyle::Detailed).parent(&ui.home).build(&mut ui.home_list)?;
    nwg::ListView::builder().position((0,62)).size((800,440)).list_style(nwg::ListViewStyle::Detailed).parent(&ui.results).build(&mut ui.result_list)?;
    list_columns(&ui.home_list); list_columns(&ui.result_list);
    nwg::ComboBox::builder().position((180,44)).size((370,240)).parent(&ui.settings)
        .collection(vec!["직접 지정", "EXAONE", "NVIDIA NIM", "OpenRouter"].into_iter().map(String::from).collect())
        .selected_index(Some(0)).build(&mut ui.provider)?;
    nwg::ComboBox::builder().position((180,324)).size((370,200)).parent(&ui.settings)
        .collection(vec!["tiny", "base", "small", "medium", "large-v3", "large-v3-turbo"].into_iter().map(String::from).collect())
        .selected_index(Some(2)).build(&mut ui.speech_model)?;
    for (combo, y) in [(&mut ui.meeting_diar, 364), (&mut ui.memo_diar, 404)] {
        nwg::ComboBox::builder().position((180,y)).size((370,100)).parent(&ui.settings)
            .collection(vec![String::from("화자 구분 안 함"), String::from("Nemotron")])
            .selected_index(Some(0)).build(combo)?;
    }
    nwg::ComboBox::builder().position((640,404)).size((140,100)).parent(&ui.settings)
        .collection(vec![String::from("음성 메모"), String::from("강연")])
        .selected_index(Some(0)).build(&mut ui.memo_style)?;
    for (control,y,secret) in [(&mut ui.url,84,false),(&mut ui.model,124,false),(&mut ui.key,164,true),
        (&mut ui.header_name,204,false),(&mut ui.header_value,244,true),(&mut ui.timeout,284,false),(&mut ui.output,444,false)] {
        nwg::TextInput::builder().position((180,y)).size((600,28)).parent(&ui.settings)
            .password(if secret { Some('●') } else { None }).build(control)?;
    }
    ui.timeout.set_text("180");
    nwg::TextInput::builder().position((180,484)).size((100,28)).text("8443").parent(&ui.settings).build(&mut ui.ingest_port)?;
    nwg::CheckBox::builder().text("음성 파일 복사").position((300,484)).size((160,28)).parent(&ui.settings)
        .check_state(nwg::CheckBoxState::Checked).build(&mut ui.copy_audio)?;
    nwg::CheckBox::builder().text("녹음 수신 후 자동 처리").position((470,484)).size((220,28)).parent(&ui.settings)
        .build(&mut ui.auto_process)?;
    nwg::Button::builder().text("저장 준비 중").enabled(false).position((625,556)).size((155,32)).parent(&ui.settings).build(&mut ui.save)?;
    ui.results.set_visible(false); ui.settings.set_visible(false);
    if !std::env::args().any(|arg| arg == "--smoke") {
        if let Ok(rows) = eardrop_compat::recordings::data_dir().and_then(|root| eardrop_compat::list_recordings(&root)) {
            for row in rows {
                let date = row.start_iso.replace('T', " "); let duration = format_duration(row.duration_s);
                let values = [date.as_str(), mode_label(&row.mode), duration.as_str(), status_label(&row.status)];
                ui.home_list.insert_items_row(None, &values);
                if row.status == "done" { ui.result_list.insert_items_row(None, &values); }
            }
        } else { ui.labels[0].set_text("녹음 목록을 읽지 못했습니다. 기존 이어들어 PC를 종료한 뒤 다시 실행하세요.\r\n수신·처리·수정·삭제는 이 시험판에서 지원하지 않습니다."); }
    }
    let ui = Rc::new(ui);
    let weak = Rc::downgrade(&ui);
    let state = RefCell::new(Draft::default());
    let dirty = Cell::new(false);
    let handler = nwg::full_bind_event_handler(&ui.window.handle, move |event, event_data, handle| {
        let Some(ui) = weak.upgrade() else { return; };
        if event == nwg::Event::OnWindowClose && handle == ui.window.handle {
            if dirty.get() {
                let params = nwg::MessageParams { title: "입력 예시 종료", content: "입력한 내용은 저장되지 않습니다. 창을 닫으시겠습니까?", buttons: nwg::MessageButtons::YesNo, icons: nwg::MessageIcons::Question };
                if nwg::modal_message(&ui.window, &params) != nwg::MessageChoice::Yes {
                    if let nwg::EventData::OnWindowClose(data) = event_data { data.close(false); }
                    return;
                }
            }
            nwg::stop_thread_dispatch();
        } else if event == nwg::Event::OnButtonClick {
            if handle == ui.copy_audio.handle || handle == ui.auto_process.handle { dirty.set(true); }
            let page = if handle == ui.home_button.handle { Some(Page::Home) } else if handle == ui.results_button.handle { Some(Page::Results) } else if handle == ui.settings_button.handle { Some(Page::Settings) } else { None };
            if let Some(page) = page {
                ui.home.set_visible(page == Page::Home); ui.results.set_visible(page == Page::Results); ui.settings.set_visible(page == Page::Settings);
                state.borrow_mut().page = page;
            }
        } else if event == nwg::Event::OnComboxBoxSelection {
            dirty.set(true);
            if handle == ui.provider.handle {
                if let Some(provider) = ui.provider.selection().and_then(Provider::from_index) {
                    let mut d = state.borrow_mut(); d.url = ui.url.text(); d.model = ui.model.text(); d.key = ui.key.text();
                    d.select_provider(provider);
                    ui.url.set_text(&d.url); ui.model.set_text(&d.model); ui.key.set_text(&d.key);
                }
            }
        } else if event == nwg::Event::OnTextInput {
            dirty.set(true);
        }
    });
    if !std::env::args().any(|arg| arg == "--smoke") { nwg::dispatch_thread_events(); }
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
        assert_eq!(mode_label("meeting"), "회의"); assert_eq!(status_label("failed"), "실패");
        assert_eq!(status_label("private-data"), "알 수 없음"); assert_eq!(format_duration(61.3), "1분 1초");
        assert_eq!(format_duration(f64::NAN), "0초");
    }
}
#[cfg(not(windows))]
fn main() { eprintln!("이 시험판은 Windows 네이티브 화면입니다."); }
