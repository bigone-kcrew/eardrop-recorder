#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke-firmware-installer")) {
        if !firmware_installer()?.arg("--smoke-window").status()?.success() {
            return Err("Firmware installer window smoke failed".into());
        }
        return Ok(());
    }
    use eardrop_native_prototype::{worker_demo::Demo, llm_bridge::Connection, received::{self, Received}, settings::{default_root, SettingsStore}, state::{update_secret, Draft, Page, Provider}};
    use eardrop_native_prototype::device::Device;
    use eardrop_native_prototype::local_preview::{engine_directory, Diarization, Options, SpeechModel};
    use eardrop_process_experiment::Mode;
    use native_windows_gui as nwg;
    use std::{cell::{Cell, RefCell}, rc::Rc, sync::mpsc, thread};

    #[derive(Default)]
    struct Ui {
        window: nwg::Window,
        home_button: nwg::Button, results_button: nwg::Button, settings_button: nwg::Button, firmware_button: nwg::Button,
        home: nwg::Frame, results: nwg::Frame, settings: nwg::Frame,
        home_list: nwg::ListView, result_list: nwg::ListView,
        provider: nwg::ComboBox<String>, meeting_diar: nwg::ComboBox<String>,
        memo_diar: nwg::ComboBox<String>, speech_model: nwg::ComboBox<String>,
        memo_style: nwg::ComboBox<String>,
        url: nwg::TextInput, model: nwg::TextInput, key: nwg::TextInput,
        header_name: nwg::TextInput, header_value: nwg::TextInput,
        timeout: nwg::TextInput, output: nwg::TextInput, ingest_port: nwg::TextInput,
        copy_audio: nwg::CheckBox, auto_process: nwg::CheckBox, clear_key: nwg::CheckBox, clear_header: nwg::CheckBox,
        save: nwg::Button, probe: nwg::Button, probe_notice: nwg::Notice,
        settings_notice: nwg::Label,
        demo_start: nwg::Button, demo_cancel: nwg::Button, demo_status: nwg::Label, demo_timer: nwg::AnimationTimer,
        local_start: nwg::Button, local_cancel: nwg::Button, local_preview: nwg::TextBox,
        local_status: nwg::Label, audio_dialog: nwg::FileDialog,
        received_open: nwg::Button, received_start: nwg::Button, received_folder: nwg::FileDialog,
        preview_save: nwg::Button, preview_path: nwg::FileDialog, preview_format: nwg::ComboBox<String>,
        model_download: nwg::Button, model_cancel: nwg::Button, model_status: nwg::Label,
        local_model: nwg::ComboBox<String>, local_mode: nwg::ComboBox<String>,
        local_diar: nwg::ComboBox<String>, diar_download: nwg::Button,
        local_stt_device: nwg::TextInput, local_diar_device: nwg::TextInput,
        labels: Vec<nwg::Label>,
    }
    fn list_columns(list: &nwg::ListView) {
        for (index, (text, width)) in [("시작", 260), ("구분", 140), ("길이", 140), ("상태", 180)].iter().enumerate() {
            list.insert_column(nwg::InsertListViewColumn { index: Some(index as i32), width: Some(*width), text: Some((*text).into()), ..Default::default() });
        }
        list.set_headers_enabled(true);
    }
    fn show_received(ui: &Ui, root: &std::path::Path) -> std::io::Result<Vec<Received>> {
        let rows = received::list(root)?;
        ui.home_list.clear();
        for row in &rows {
            let date = row.start_iso.replace('T', " ");
            let duration = format_duration(row.duration_s);
            ui.home_list.insert_items_row(None, &[&date, mode_label(&row.mode), &duration, status_label(&row.status)]);
        }
        ui.labels[0].set_text(if rows.is_empty() { "수신함이 비어 있습니다. 목록을 갱신하려면 수신 폴더를 다시 여세요." } else { "전사할 녹음을 선택하세요. 목록 갱신은 수신 폴더를 다시 열면 됩니다." });
        Ok(rows)
    }

    const OUTPUT_FORMATS: [(&str, &str, &str); 4] = [
        ("TXT", "txt", "텍스트(*.txt)"),
        ("Markdown", "md", "Markdown(*.md)"),
        ("CSV", "csv", "CSV(*.csv)"),
        ("JSON", "json", "JSON(*.json)"),
    ];
    nwg::init()?;
    nwg::Font::set_global_family("Malgun Gothic")?;
    let mut ui = Ui::default();
    nwg::Window::builder().flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .size((880, 720)).title("이어들어 녹음기 — 네이티브 시험판").build(&mut ui.window)?;
    nwg::Button::builder().text("받은 녹음").position((24,18)).size((125,34)).parent(&ui.window).build(&mut ui.home_button)?;
    nwg::Button::builder().text("결과").position((156,18)).size((125,34)).parent(&ui.window).build(&mut ui.results_button)?;
    nwg::Button::builder().text("설정").position((288,18)).size((125,34)).parent(&ui.window).build(&mut ui.settings_button)?;
    nwg::Button::builder().text("기기 연결 · 펌웨어 설치").position((420,18)).size((200,34))
        .parent(&ui.window).build(&mut ui.firmware_button)?;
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
    add_label(&ui.home, "기존 녹음 목록은 읽기 전용입니다. 파일 전사는 아래 버튼을 사용하세요.\r\n기존 이어들어 PC를 종료한 뒤 실행하세요.", (0,0), (800,52))?;
    add_label(&ui.results, "완료 상태의 녹음 목록입니다. 회의록 열기와 수정은 아직 지원하지 않습니다.", (0,0), (800,42))?;
    add_label(&ui.settings, "Rust 앱 전용 설정입니다. 이전 앱의 설정은 변경하지 않습니다.", (0,0), (800,38))?;
    for (text,y) in [("AI 공급자",48),("API 주소",88),("AI 모델",128),("API 키 (빈칸은 유지)",168),("인증 헤더 이름",208),("헤더 값 (빈칸은 유지)",248),("제한 시간(초)",288),("음성 인식 모델",328),("회의 화자 구분",368),("음성 메모 화자 구분",408),("출력 폴더",448)] {
        add_label(&ui.settings, text, (0,y), (175,28))?;
    }
    add_label(&ui.home, "전사 장치", (0,467), (82,28))?;
    add_label(&ui.home, "화자 구분 장치", (220,467), (112,28))?;
    add_label(&ui.home, "cpu / cuda:0 / vulkan:0", (465,467), (275,28))?;
    add_label(&ui.settings, "기기 수신 포트", (0,488), (175,28))?;
    add_label(&ui.settings, "문서 형식", (558,408), (80,28))?;
    ui.labels = label_controls;
    nwg::Label::builder().text("키와 헤더 값은 로컬 파일에 암호화 없이 저장됩니다. 실제 처리 연결은 아직 미지원입니다.")
        .position((0,526)).size((800,30)).parent(&ui.settings).build(&mut ui.settings_notice)?;
    nwg::ListView::builder().position((0,62)).size((800,357)).list_style(nwg::ListViewStyle::Detailed)
        .flags(nwg::ListViewFlags::VISIBLE | nwg::ListViewFlags::TAB_STOP | nwg::ListViewFlags::SINGLE_SELECTION | nwg::ListViewFlags::ALWAYS_SHOW_SELECTION)
        .parent(&ui.home).build(&mut ui.home_list)?;
    nwg::ListView::builder().position((0,62)).size((800,440)).list_style(nwg::ListViewStyle::Detailed).parent(&ui.results).build(&mut ui.result_list)?;
    list_columns(&ui.home_list); list_columns(&ui.result_list);
    nwg::ComboBox::builder().position((0,430)).size((300,120)).parent(&ui.home)
        .collection(SpeechModel::ALL.map(|m| m.label().to_owned()).to_vec())
        .selected_index(Some(0)).build(&mut ui.local_model)?;
    nwg::ComboBox::builder().position((310,430)).size((140,120)).parent(&ui.home)
        .collection(["음성 메모", "강연", "회의"].map(String::from).to_vec())
        .selected_index(Some(0)).build(&mut ui.local_mode)?;
    nwg::ComboBox::builder().position((460,430)).size((285,120))
        .collection(Diarization::ALL.map(|choice| choice.label().to_owned()).to_vec())
        .selected_index(Some(0)).parent(&ui.home).build(&mut ui.local_diar)?;
    ui.local_diar.set_enabled(false);
    nwg::TextInput::builder().position((84,464)).size((125,28)).text("cpu")
        .parent(&ui.home).build(&mut ui.local_stt_device)?;
    nwg::TextInput::builder().position((334,464)).size((120,28)).text("cpu")
        .parent(&ui.home).build(&mut ui.local_diar_device)?;
    ui.local_diar_device.set_enabled(false);
    nwg::Button::builder().text("수신 폴더 열기").position((0,505)).size((160,32)).parent(&ui.home).build(&mut ui.received_open)?;
    nwg::Button::builder().text("선택 녹음 전사").enabled(false).position((170,505)).size((160,32)).parent(&ui.home).build(&mut ui.received_start)?;
    nwg::FileDialog::builder().title("녹음 수신 폴더 선택").action(nwg::FileDialogAction::OpenDirectory).build(&mut ui.received_folder)?;
    nwg::Button::builder().text("합성 작업 시험").position((350,505)).size((160,34)).parent(&ui.home).build(&mut ui.demo_start)?;
    nwg::Button::builder().text("시험 취소").position((520,505)).size((130,34)).parent(&ui.home).build(&mut ui.demo_cancel)?;
    nwg::Label::builder().text("합성 작업 대기: 실제 녹음은 사용하지 않습니다.").position((350,540)).size((490,23)).parent(&ui.home).build(&mut ui.demo_status)?;
    {
        nwg::Button::builder().text("파일 전사").position((0,560)).size((160,32)).parent(&ui.home).build(&mut ui.local_start)?;
        nwg::Button::builder().text("전사 취소").enabled(false).position((170,560)).size((130,32)).parent(&ui.home).build(&mut ui.local_cancel)?;
        nwg::Label::builder().text("WAV 또는 M4A를 선택해 한국어로 전사합니다.").position((310,565)).size((490,32)).parent(&ui.home).build(&mut ui.local_status)?;
        nwg::TextBox::builder().position((0,62)).size((800,440)).parent(&ui.results).readonly(true).build(&mut ui.local_preview)?;
        ui.local_preview.set_visible(false);
        nwg::FileDialog::builder().title("전사할 WAV 또는 M4A 선택").action(nwg::FileDialogAction::Open).filters("음성(*.wav;*.m4a)").build(&mut ui.audio_dialog)?;
        nwg::FileDialog::builder().title("새 파일에 저장").action(nwg::FileDialogAction::Save).build(&mut ui.preview_path)?;
        nwg::ComboBox::builder().position((330,520)).size((110,140)).parent(&ui.results)
            .collection(OUTPUT_FORMATS.map(|(label, _, _)| label.to_owned()).to_vec())
            .selected_index(Some(0)).build(&mut ui.preview_format)?;
        nwg::Button::builder().text("결과 저장").enabled(false).position((445,520)).size((130,32)).parent(&ui.results).build(&mut ui.preview_save)?;
    }
    {
        nwg::Button::builder().text("선택 모델 설치").position((0,520)).size((180,32)).parent(&ui.results).build(&mut ui.model_download)?;
        nwg::Button::builder().text("받기 취소").enabled(false).position((190,520)).size((130,32)).parent(&ui.results).build(&mut ui.model_cancel)?;
        nwg::Button::builder().text("화자 모델 설치").position((585,520)).size((155,32))
            .parent(&ui.results).build(&mut ui.diar_download)?;
        nwg::Label::builder().text("받은 녹음 탭에서 전사 모델을 고를 수 있습니다.").position((0,560)).size((800,30)).parent(&ui.results).build(&mut ui.model_status)?;
    }
    nwg::AnimationTimer::builder().parent(&ui.window).interval(std::time::Duration::from_millis(100)).active(true).build(&mut ui.demo_timer)?;
    nwg::ComboBox::builder().position((180,44)).size((370,240)).parent(&ui.settings)
        .collection(vec!["직접 지정", "EXAONE", "NVIDIA NIM", "OpenRouter"].into_iter().map(String::from).collect())
        .selected_index(Some(0)).build(&mut ui.provider)?;
    nwg::ComboBox::builder().position((180,324)).size((370,200)).parent(&ui.settings)
        .collection(SpeechModel::ALL.map(|m| m.label().to_owned()).to_vec())
        .selected_index(Some(0)).build(&mut ui.speech_model)?;
    nwg::ComboBox::builder().position((180,364)).size((370,120)).parent(&ui.settings)
        .collection(Diarization::ALL.map(|choice| choice.label().to_owned()).to_vec())
        .selected_index(Some(0)).build(&mut ui.meeting_diar)?;
    nwg::ComboBox::builder().position((180,404)).size((370,100)).parent(&ui.settings)
        .collection(vec![String::from("화자 구분 안 함")])
        .selected_index(Some(0)).build(&mut ui.memo_diar)?;
    nwg::ComboBox::builder().position((640,404)).size((140,100)).parent(&ui.settings)
        .collection(vec![String::from("음성 메모"), String::from("강연")])
        .selected_index(Some(0)).build(&mut ui.memo_style)?;
    for (control,y,secret) in [(&mut ui.url,84,false),(&mut ui.model,124,false),(&mut ui.key,164,true),
        (&mut ui.header_name,204,false),(&mut ui.header_value,244,true),(&mut ui.timeout,284,false),(&mut ui.output,444,false)] {
        nwg::TextInput::builder().position((180,y)).size((if secret { 420 } else { 600 },28)).parent(&ui.settings)
            .password(if secret { Some('●') } else { None }).build(control)?;
    }
    nwg::CheckBox::builder().text("저장된 키 삭제").position((620,164)).size((160,28)).parent(&ui.settings).build(&mut ui.clear_key)?;
    nwg::CheckBox::builder().text("저장된 값 삭제").position((620,244)).size((160,28)).parent(&ui.settings).build(&mut ui.clear_header)?;
    ui.timeout.set_text("180");
    nwg::TextInput::builder().position((180,484)).size((100,28)).text("8443").parent(&ui.settings).build(&mut ui.ingest_port)?;
    nwg::CheckBox::builder().text("음성 파일 복사").position((300,484)).size((160,28)).parent(&ui.settings)
        .check_state(nwg::CheckBoxState::Checked).build(&mut ui.copy_audio)?;
    nwg::CheckBox::builder().text("녹음 수신 후 자동 처리").position((470,484)).size((220,28)).parent(&ui.settings)
        .build(&mut ui.auto_process)?;
    nwg::Button::builder().text("설정 저장").enabled(false).position((625,556)).size((155,32)).parent(&ui.settings).build(&mut ui.save)?;
    nwg::Button::builder().text("연결 시험").enabled(false).position((455,556)).size((155,32)).parent(&ui.settings).build(&mut ui.probe)?;
    nwg::Notice::builder().parent(&ui.window).build(&mut ui.probe_notice)?;
    ui.results.set_visible(false); ui.settings.set_visible(false);
    let smoke_local = std::env::args().any(|arg| arg == "--smoke-local-worker");
    let smoke_korean = smoke_local && std::env::var_os("EARDROP_TEST_KOREAN").is_some();
    let smoke_received = std::env::args().any(|arg| arg == "--smoke-received-worker");
    let smoke_model = std::env::args().any(|arg|arg == "--smoke-model-ui");
    let smoke_worker = std::env::args().any(|arg| arg == "--smoke-worker");
    #[cfg(feature = "public-fixture-demo")]
    let smoke_public = std::env::args().any(|arg| arg == "--smoke-public-worker");
    #[cfg(not(feature = "public-fixture-demo"))]
    let smoke_public = false;
    let smoke = smoke_worker || smoke_public || smoke_local || smoke_received || smoke_model || std::env::args().any(|arg| arg == "--smoke");
    let model_dir = if smoke_local || smoke_received || smoke_model {
        Some(std::path::PathBuf::from(std::env::var_os("EARDROP_TEST_MODEL_DIR").ok_or("시험 모델 폴더가 없습니다.")?))
    } else {
        default_root().ok().map(|root| root.join("models"))
    };
    if model_dir.is_none() {
        ui.local_start.set_enabled(false);
        ui.local_status.set_text("사용자 데이터 폴더를 찾을 수 없습니다.");
    }
    if !smoke {
        if let Ok(rows) = eardrop_compat::recordings::data_dir().and_then(|root| eardrop_compat::list_recordings(&root)) {
            for row in rows {
                let date = row.start_iso.replace('T', " "); let duration = format_duration(row.duration_s);
                let values = [date.as_str(), mode_label(&row.mode), duration.as_str(), status_label(&row.status)];
                ui.home_list.insert_items_row(None, &values);
                if row.status == "done" { ui.result_list.insert_items_row(None, &values); }
            }
        } else { ui.labels[0].set_text("녹음 목록을 읽지 못했습니다. 기존 이어들어 PC를 종료한 뒤 다시 실행하세요.\r\n로컬 파일 전사는 계속 사용할 수 있습니다."); }
    }
    let mut state = Draft::default();
    let mut initial_store = None;
    if !smoke {
        match default_root().and_then(|path| SettingsStore::open(&path)) {
            Ok(mut store) => {
                state = std::mem::take(&mut store.data.draft);
                ui.provider.set_selection(Some(state.provider.index()));
                ui.url.set_text(&state.url); ui.model.set_text(&state.model);
                ui.header_name.set_text(&store.data.header_name);
                ui.timeout.set_text(&store.data.llm_timeout.to_string());
                ui.ingest_port.set_text(&store.data.ingest_port.to_string());
                ui.output.set_text(&store.data.output_dir);
                let index = SpeechModel::ALL.iter().position(|&m| Some(m) == SpeechModel::from_id(&store.data.stt_model)).unwrap_or_default();
                ui.speech_model.set_selection(Some(index));
                ui.local_model.set_selection(Some(index));
                ui.local_stt_device.set_text(&store.data.stt_device);
                ui.local_diar_device.set_text(&store.data.diar_device);
                let diar_index = Diarization::ALL.iter().position(|choice| choice.id() == store.data.meeting_diar).unwrap_or_default();
                ui.meeting_diar.set_selection(Some(diar_index));
                ui.local_diar.set_selection(Some(diar_index));
                ui.memo_diar.set_selection(Some(0));
                ui.memo_style.set_selection(Some(usize::from(store.data.memo_style == "lecture")));
                ui.copy_audio.set_check_state(if store.data.copy_audio { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked });
                ui.auto_process.set_check_state(if store.data.auto_process { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked });
                ui.save.set_enabled(true);
                ui.probe.set_enabled(true);
                initial_store = Some(store);
            }
            Err(e) => ui.settings_notice.set_text(&format!("설정을 저장할 수 없습니다: {e}")),
        }
    }
    let ui = Rc::new(ui);
    let weak = Rc::downgrade(&ui);
    let state = RefCell::new(state);
    let store = RefCell::new(initial_store);
    let dirty = Cell::new(false);
    let probe_running = Cell::new(false);
    let closing = Cell::new(false);
    #[cfg(feature = "public-fixture-demo")]
    let demo = RefCell::new(if smoke_public {
        Demo::public_fixture(std::env::var_os("EARDROP_TEST_PUBLIC_WAV").ok_or("fixture WAV missing")?.into(), std::env::var_os("EARDROP_TEST_WHISPER_MODEL").ok_or("fixture model missing")?.into())
    } else { Demo::new() });
    #[cfg(not(feature = "public-fixture-demo"))]
    let demo = RefCell::new(Demo::new());
    let smoke_ticks = Cell::new(0u32);
    let model_manager = RefCell::new(eardrop_native_prototype::model_download::Manager::default());
    let local = RefCell::new(eardrop_native_prototype::local_preview::LocalPreview::default());
    let local_presented = Cell::new(false);
    let received_catalog = RefCell::new(None::<(std::path::PathBuf, Vec<Received>)>);
    let (probe_sender, probe_receiver) = mpsc::channel::<Result<(), String>>();
    let handler = nwg::full_bind_event_handler(&ui.window.handle, move |event, event_data, handle| {
        let Some(ui) = weak.upgrade() else { return; };
        if event == nwg::Event::OnWindowClose && handle == ui.window.handle {
            if probe_running.get() {
                nwg::modal_info_message(&ui.window, "연결 시험", "연결 시험이 끝나면 창을 닫을 수 있습니다.");
                if let nwg::EventData::OnWindowClose(data) = event_data { data.close(false); }
                return;
            }
            if dirty.get() {
                let params = nwg::MessageParams { title: "저장하지 않은 설정", content: "변경한 설정을 저장하지 않고 종료하시겠습니까?", buttons: nwg::MessageButtons::YesNo, icons: nwg::MessageIcons::Question };
                if nwg::modal_message(&ui.window, &params) != nwg::MessageChoice::Yes {
                    if let nwg::EventData::OnWindowClose(data) = event_data { data.close(false); }
                    return;
                }
            }
            if let nwg::EventData::OnWindowClose(data) = event_data { data.close(false); }
            if !closing.replace(true) {
                ui.demo_start.set_enabled(false); ui.demo_cancel.set_enabled(false);
                ui.demo_status.set_text("작업을 안전하게 종료하는 중입니다.");
                demo.borrow_mut().begin_close();
                {
                    ui.model_download.set_enabled(false);
                    ui.model_cancel.set_enabled(false);
                    ui.model_status.set_text("다운로드 작업을 종료하는 중입니다.");
                    model_manager.borrow_mut().begin_close();
                }
                ui.local_start.set_enabled(false);
                ui.local_cancel.set_enabled(false);
                ui.received_open.set_enabled(false);
                ui.received_start.set_enabled(false);
                ui.preview_save.set_enabled(false);
                ui.local_status.set_text("전사 작업을 종료하는 중입니다.");
                local.borrow_mut().begin_close();
            }
        } else if event == nwg::Event::OnTimerTick && handle == ui.demo_timer.handle {
            if smoke_worker && !closing.get() {
                let ticks = smoke_ticks.get(); smoke_ticks.set(ticks + 1);
                if ticks == 0 { assert!(demo.borrow_mut().start()); }
                if ticks == 2 { ui.window.close(); }
            }
            #[cfg(feature = "public-fixture-demo")]
            if smoke_public && !closing.get() {
                use eardrop_worker_experiment::Stage;
                let ticks=smoke_ticks.get();
                if ticks == 0 { assert!(demo.borrow_mut().start()); smoke_ticks.set(1); }
                match demo.borrow().stage() {
                    Some(Stage::Completed) => { assert!(demo.borrow().fixture_text_verified()); ui.window.close(); }
                    Some(Stage::Failed | Stage::Cancelled) => panic!("public fixture processing failed"),
                    _ => {}
                }
            }
            if smoke_local && !closing.get() {
                if smoke_ticks.get() == 0 {
                    let audio = std::env::var_os("EARDROP_TEST_PUBLIC_WAV").expect("fixture WAV missing").into();
                    let dir = model_dir.clone().expect("fixture model directory missing");
                    let language = if smoke_korean { "ko" } else { "en" };
                    assert!(local.borrow_mut().start(audio, dir, language).is_ok());
                    smoke_ticks.set(1);
                }
            }
            if smoke_received && !closing.get() && smoke_ticks.get() == 0 {
                let root = std::path::PathBuf::from(std::env::var_os("EARDROP_TEST_INBOX").expect("fixture inbox missing"));
                let rows = show_received(&ui, &root).expect("test inbox inaccessible");
                assert_eq!(rows.len(), 1);
                *received_catalog.borrow_mut() = Some((root, rows));
                ui.home_list.select_item(0, true);
                ui.received_start.set_enabled(true);
                smoke_ticks.set(1);
                ui.received_start.click();
            }
            if !closing.get() && !local_presented.get() {
                use eardrop_worker_experiment::Stage;
                let preview = local.borrow();
                if let Some(stage) = preview.stage() {
                    let message = match stage {
                        Stage::Completed => {
                            let text = preview.preview().filter(|text| !text.is_empty());
                            ui.local_preview.set_text(text.as_deref().unwrap_or("인식된 발언이 없습니다."));
                            ui.local_preview.set_visible(true);
                            ui.result_list.set_visible(false);
                            ui.labels[1].set_text("로컬 전사 미리보기입니다. 필요한 경우 텍스트로 저장하세요.");
                            ui.preview_save.set_enabled(text.is_some());
                            Some("전사 완료. 결과 탭에서 확인하세요.")
                        }
                        Stage::Failed => Some(preview.error_message()),
                        Stage::Cancelled => Some("전사가 취소됐습니다."),
                        _ => None,
                    };
                    if let Some(message) = message {
                        ui.local_status.set_text(message);
                        ui.local_start.set_enabled(model_dir.is_some());
                        ui.received_start.set_enabled(model_dir.is_some() && received_catalog.borrow().is_some() && ui.home_list.selected_item().is_some());
                        ui.local_cancel.set_enabled(false);
                        local_presented.set(true);
                        if smoke_local || smoke_received {
                            assert_eq!(stage, Stage::Completed);
                            let text = ui.local_preview.text().to_lowercase();
                            assert!(if smoke_korean { text.contains("안녕하세요") && text.contains("음성 인식") } else { text.contains("fellow american") });
                            if let Some(path) = std::env::var_os("EARDROP_TEST_PREVIEW_OUTPUT") {
                                let text = preview.preview().expect("expected local preview");
                                eardrop_native_prototype::local_preview::export_preview(std::path::Path::new(&path), &text)
                                    .expect("could not export public preview");
                            }
                            ui.window.close();
                        }
                    }
                }
            }
            if !closing.get() {
                use eardrop_native_prototype::model_download::Status;
                if smoke_model && smoke_ticks.get() == 0 {
                    let dir = model_dir.clone().expect("fixture model directory missing");
                    assert!(model_manager.borrow_mut().start(eardrop_model_experiment::Model::WhisperTiny,dir));smoke_ticks.set(1);
                }
                let status = model_manager.borrow_mut().poll();
                let active = matches!(status, Status::Running | Status::Cancelling);
                ui.model_download.set_enabled(!active && model_dir.is_some());
                ui.diar_download.set_enabled(!active && model_dir.is_some());
                ui.model_cancel.set_enabled(status == Status::Running);
                ui.model_status.set_text(match status {
                    Status::Idle => "받은 녹음 탭에서 전사 모델을 고른 뒤 설치하세요.",
                    Status::Running => "다운로드 및 무결성 확인 중입니다.",
                    Status::Cancelling => "취소 요청을 보냈습니다. 진행 중인 읽기가 끝나면 중단됩니다.",
                    Status::Completed => "다운로드와 무결성 확인이 끝났습니다.",
                    Status::Cancelled => "다운로드가 취소됐습니다.",
                    Status::Failed => "다운로드 또는 무결성 확인에 실패했습니다.",
                });
                if smoke_model {match status {Status::Completed=>ui.window.close(),Status::Failed|Status::Cancelled=>panic!("model download failed"),_=>{}}}
            }
            if closing.get() {
                let model_closed=model_manager.borrow().close_finished();
                let local_closed = local.borrow_mut().close_finished();
                if model_closed && local_closed && demo.borrow().close_finished() { nwg::stop_thread_dispatch(); }
            } else if let Some(stage) = demo.borrow().stage() {
                use eardrop_worker_experiment::Stage;
                let label=match stage { Stage::Queued=>"대기", Stage::Transcribing=>"합성 처리 중", Stage::Diarizing=>"화자 구분", Stage::Rendering=>"문서 생성", Stage::Completed=>"시험 완료", Stage::Cancelled=>"취소됨", Stage::Failed=>"시험 실패" };
                ui.demo_status.set_text(label);
            }
        } else if event == nwg::Event::OnButtonClick {
            if handle == ui.firmware_button.handle {
                if let Err(error) = firmware_installer().and_then(|mut command| command.spawn()) {
                    nwg::modal_error_message(&ui.window, "펌웨어 설치", &error.to_string());
                }
                return;
            }
            if handle == ui.model_download.handle || handle == ui.diar_download.handle {
                if closing.get() { return; }
                let Some(dir) = model_dir.as_ref().cloned() else { return; };
                let (model, label) = if handle == ui.diar_download.handle {
                    match ui.local_diar.selection() {
                        Some(1) => (eardrop_model_experiment::Model::NemotronDiarizationQ8, "Nemotron-3-Diarization (107 MB)"),
                        Some(2) => (eardrop_model_experiment::Model::SherpaSegmentation, "sherpa-onnx 구간·화자 모델 (약 46 MB)"),
                        _ => { nwg::modal_info_message(&ui.window, "화자 모델 설치", "받은 녹음에서 회의와 화자 모델을 먼저 고르세요."); return; }
                    }
                } else {
                    let selected = SpeechModel::ALL[ui.local_model.selection().unwrap_or_default()];
                    (selected.model(), selected.label())
                };
                let content = format!("{label} 공개 모델을 내려받아 설치하시겠습니까?");
                let params = nwg::MessageParams {
                    title: "모델 설치",
                    content: &content,
                    buttons: nwg::MessageButtons::YesNo,
                    icons: nwg::MessageIcons::Question,
                };
                if nwg::modal_message(&ui.window, &params) == nwg::MessageChoice::Yes
                    && !closing.get()
                    && model_manager.borrow_mut().start(model, dir)
                {
                    ui.model_download.set_enabled(false);
                    ui.diar_download.set_enabled(false);
                    ui.model_cancel.set_enabled(true);
                }
                return;
            }
            if handle == ui.model_cancel.handle {
                model_manager.borrow_mut().cancel();
                ui.model_cancel.set_enabled(false);
                return;
            }
            if handle == ui.preview_save.handle {
                if closing.get() { return; }
                if local.borrow().result().is_none() { return; }
                let (_, extension, filter) = OUTPUT_FORMATS[ui.preview_format.selection().unwrap_or_default()];
                if ui.preview_path.set_filters(filter).is_err() { return; }
                if !ui.preview_path.run(Some(&ui.window)) || closing.get() { return; }
                let Ok(path) = ui.preview_path.get_selected_item() else { return; };
                let mut path = std::path::PathBuf::from(path);
                if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension)) { path.set_extension(extension); }
                match local.borrow().save_as(&path) {
                    Ok(()) => ui.labels[1].set_text("선택한 위치에 결과를 저장했습니다."),
                    Err(error) => {
                        let message = match error.kind() {
                            std::io::ErrorKind::AlreadyExists => "같은 이름의 파일이 있습니다. 새 이름으로 저장하세요.",
                            std::io::ErrorKind::InvalidInput => "전사 내용과 확장자(.txt, .md, .csv, .json)를 확인하세요.",
                            _ => "결과를 저장하지 못했습니다. 쓰기 가능한 위치를 선택하세요.",
                        };
                        nwg::modal_error_message(&ui.window, "결과 저장", message);
                    }
                }
                return;
            }
            if handle == ui.received_open.handle {
                if closing.get() || !ui.received_folder.run(Some(&ui.window)) || closing.get() { return; }
                let Ok(root) = ui.received_folder.get_selected_item().map(std::path::PathBuf::from) else { return; };
                match show_received(&ui, &root) {
                    Ok(rows) => {
                        *received_catalog.borrow_mut() = Some((root, rows));
                        ui.received_start.set_enabled(false);
                    }
                    Err(_) => {
                        nwg::modal_error_message(&ui.window, "수신 폴더 열기", "전용 수신 폴더를 읽지 못했습니다. 수신이 끝난 뒤 다시 시도해 주세요.");
                    }
                }
                return;
            }
            if handle == ui.local_start.handle || handle == ui.received_start.handle {
                let Some(dir) = model_dir.as_ref().cloned() else { return; };
                if closing.get() { return; }
                let (audio, start_iso, duration_s) = if handle == ui.received_start.handle {
                    let selected = {
                        let catalog = received_catalog.borrow();
                        catalog.as_ref().and_then(|(root, rows)| {
                            rows.get(ui.home_list.selected_item()?).map(|row| {
                                row.audio_path(root).map(|path| (path, row.start_iso.clone(), row.duration_s))
                            })
                        })
                    };
                    match selected {
                        Some(Ok(path)) => path,
                        _ => {
                            assert!(!smoke_received, "test recording selection did not resolve");
                            nwg::modal_error_message(&ui.window, "선택 녹음 전사", "녹음 원본을 읽지 못했습니다. 수신 폴더를 다시 열고 선택해 주세요.");
                            return;
                        }
                    }
                } else {
                    if !ui.audio_dialog.run(Some(&ui.window)) || closing.get() { return; }
                    let Ok(audio) = ui.audio_dialog.get_selected_item() else { return; };
                    (std::path::PathBuf::from(audio), String::new(), 0.0)
                };
                let language = if smoke_received { "en" } else { "ko" };
                let mode = match ui.local_mode.selection() {
                    Some(1) => Mode::Lecture,
                    Some(2) => Mode::Meeting,
                    _ => Mode::Memo,
                };
                let diarization = if matches!(mode, Mode::Meeting) {
                    Diarization::ALL[ui.local_diar.selection().unwrap_or_default()]
                } else { Diarization::None };
                let stt = ui.local_stt_device.text().trim().parse::<Device>();
                let diar = if diarization == Diarization::Nemotron { ui.local_diar_device.text().trim().parse::<Device>() } else { Ok(Device::Cpu) };
                let (Ok(stt_device), Ok(diar_device)) = (stt, diar) else {
                    nwg::modal_error_message(&ui.window, "장치 선택", "장치를 cpu, cuda:0, vulkan:0 형식으로 지정해 주세요.");
                    return;
                };
                let options = Options {
                    model: SpeechModel::ALL[ui.local_model.selection().unwrap_or_default()],
                    mode,
                    diarization,
                    stt_device,
                    diar_device,
                    engines: engine_directory().unwrap_or_default(),
                    title: audio.file_stem().and_then(|name| name.to_str()).unwrap_or("로컬 전사").to_owned(),
                    start_iso,
                    duration_s,
                    markers: Vec::new(),
                };
                match local.borrow_mut().start_with(audio, dir, language, options) {
                    Ok(()) => {
                        local_presented.set(false);
                        ui.local_start.set_enabled(false);
                        ui.received_start.set_enabled(false);
                        ui.local_cancel.set_enabled(true);
                        ui.preview_save.set_enabled(false);
                        ui.local_preview.set_text("");
                        ui.local_preview.set_visible(false);
                        ui.result_list.set_visible(true);
                        ui.labels[1].set_text("완료 상태의 녹음 목록입니다.");
                        ui.local_status.set_text("모델 확인 및 로컬 전사 중입니다.");
                    }
                    Err(error) => {
                        assert!(!smoke_received, "{error}");
                        nwg::modal_error_message(&ui.window, "전사 시작 실패", error);
                    }
                }
                return;
            }
            if handle == ui.local_cancel.handle {
                if local.borrow().cancel() {
                    ui.local_cancel.set_enabled(false);
                    ui.local_status.set_text("전사 취소를 요청했습니다. 진행 중인 처리가 끝나면 중단됩니다.");
                }
                return;
            }
            if handle == ui.demo_start.handle { if demo.borrow_mut().start() {ui.demo_status.set_text("합성 작업 대기 중");} return; }
            if handle == ui.demo_cancel.handle { if demo.borrow().cancel() {ui.demo_status.set_text("취소 요청 중");} return; }
            if handle == ui.copy_audio.handle || handle == ui.auto_process.handle || handle == ui.clear_key.handle || handle == ui.clear_header.handle { dirty.set(true); }
            if handle == ui.probe.handle {
                if dirty.get() {
                    nwg::modal_info_message(&ui.window, "연결 시험", "변경한 설정을 먼저 저장한 뒤 연결을 시험해 주세요.");
                    return;
                }
                let connection = {
                    let mut store_ref = store.borrow_mut();
                    let Some(store) = store_ref.as_mut() else { return; };
                    if !store.has_saved() {
                        nwg::modal_info_message(&ui.window, "연결 시험", "설정을 먼저 저장한 뒤 연결을 시험해 주세요.");
                        return;
                    }
                    let mut d = state.borrow_mut();
                    std::mem::swap(&mut store.data.draft, &mut *d);
                    let connection = Connection::from_settings(&store.data);
                    std::mem::swap(&mut store.data.draft, &mut *d);
                    connection
                };
                let destination = match connection.destination() {
                    Ok(value) => value,
                    Err(e) => { nwg::modal_error_message(&ui.window, "연결 시험", &e); return; }
                };
                let message = format!("{destination} 서버로 짧은 시험 문장과 설정된 API 키·추가 인증 헤더를 보냅니다. 녹음 내용은 보내지 않습니다.\n\n연결을 시험하시겠습니까?");
                let params = nwg::MessageParams { title: "연결 시험 확인", content: &message, buttons: nwg::MessageButtons::YesNo, icons: nwg::MessageIcons::Question };
                if nwg::modal_message(&ui.window, &params) != nwg::MessageChoice::Yes { return; }
                probe_running.set(true); ui.probe.set_enabled(false); ui.save.set_enabled(false);
                ui.settings_notice.set_text("연결 시험 중입니다. 시험한 설정은 버튼을 누를 때 저장된 설정입니다.");
                let sender = probe_sender.clone();
                let notice = ui.probe_notice.sender();
                if thread::Builder::new().name("llm-connection-test".into())
                    .spawn(move || {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| connection.test(true)))
                            .unwrap_or_else(|_| Err("연결 시험을 완료하지 못했습니다.".into()));
                        let _ = sender.send(result); notice.notice();
                    }).is_err() {
                    probe_running.set(false); ui.probe.set_enabled(true); ui.save.set_enabled(true);
                    ui.settings_notice.set_text("키와 헤더 값은 로컬 파일에 암호화 없이 저장됩니다. 실제 처리 연결은 아직 미지원입니다.");
                    nwg::modal_error_message(&ui.window, "연결 시험 실패", "연결 시험을 시작하지 못했습니다.");
                }
                return;
            }
            if handle == ui.save.handle {
                let timeout = ui.timeout.text().trim().parse::<u16>();
                let port = ui.ingest_port.text().trim().parse::<u16>();
                let model = ui.speech_model.selection().and_then(|i| SpeechModel::ALL.get(i));
                let stt_device = ui.local_stt_device.text().trim().parse::<Device>();
                let diar_device = ui.local_diar_device.text().trim().parse::<Device>();
                let (Ok(stt_device), Ok(diar_device)) = (stt_device, diar_device) else {
                    nwg::modal_error_message(&ui.window, "장치 선택", "받은 녹음 탭의 전사·화자 구분 장치를 확인해 주세요.");
                    return;
                };
                let (Ok(timeout), Ok(port), Some(model)) = (timeout, port, model) else {
                    nwg::modal_error_message(&ui.window, "설정 저장", "제한 시간과 수신 포트에 숫자를 입력하고 모델을 선택해 주세요.");
                    return;
                };
                let mut store_ref = store.borrow_mut();
                let Some(store) = store_ref.as_mut() else { return; };
                let mut d = state.borrow_mut();
                d.url = ui.url.text(); d.model = ui.model.text();
                update_secret(&mut d.key, ui.key.text(), ui.clear_key.check_state() == nwg::CheckBoxState::Checked);
                store.data.output_dir = ui.output.text(); store.data.stt_model = model.id().into();
                store.data.stt_device = stt_device.to_string();
                store.data.diar_device = diar_device.to_string();
                store.data.meeting_diar = Diarization::ALL[ui.meeting_diar.selection().unwrap_or_default()].id().into();
                store.data.memo_diar = if ui.memo_diar.selection() == Some(1) { "nemotron" } else { "none" }.into();
                store.data.memo_style = if ui.memo_style.selection() == Some(1) { "lecture" } else { "memo" }.into();
                store.data.llm_timeout = timeout; store.data.ingest_port = port;
                store.data.copy_audio = ui.copy_audio.check_state() == nwg::CheckBoxState::Checked;
                store.data.auto_process = ui.auto_process.check_state() == nwg::CheckBoxState::Checked;
                store.data.header_name = ui.header_name.text();
                update_secret(&mut store.data.header_value, ui.header_value.text(), ui.clear_header.check_state() == nwg::CheckBoxState::Checked);
                std::mem::swap(&mut store.data.draft, &mut *d);
                let result = store.save();
                std::mem::swap(&mut store.data.draft, &mut *d);
                match result {
                    Ok(()) => {
                        ui.local_model.set_selection(ui.speech_model.selection());
                        ui.local_diar.set_selection(ui.meeting_diar.selection());
                        ui.local_diar_device.set_enabled(ui.local_mode.selection() == Some(2) && store.data.meeting_diar == "nemotron");
                        ui.key.set_text(""); ui.header_value.set_text("");
                        ui.clear_key.set_check_state(nwg::CheckBoxState::Unchecked); ui.clear_header.set_check_state(nwg::CheckBoxState::Unchecked);
                        dirty.set(false);
                        ui.settings_notice.set_text("설정을 저장했습니다. 키와 헤더 값은 암호화되지 않습니다. 실제 처리 연결은 미지원입니다.");
                    }
                    Err(e) => { nwg::modal_error_message(&ui.window, "설정 저장 실패", &e.to_string()); }
                }
                return;
            }
            let page = if handle == ui.home_button.handle { Some(Page::Home) } else if handle == ui.results_button.handle { Some(Page::Results) } else if handle == ui.settings_button.handle { Some(Page::Settings) } else { None };
            if let Some(page) = page {
                ui.home.set_visible(page == Page::Home); ui.results.set_visible(page == Page::Results); ui.settings.set_visible(page == Page::Settings);
                state.borrow_mut().page = page;
            }
        } else if event == nwg::Event::OnListViewItemChanged && handle == ui.home_list.handle {
            if let Some(meeting) = received_catalog.borrow().as_ref().and_then(|(_, rows)| {
                rows.get(ui.home_list.selected_item()?).map(|row| row.mode == "meeting")
            }) {
                ui.local_mode.set_selection(Some(if meeting { 2 } else { 0 }));
                ui.local_diar.set_enabled(meeting);
                ui.local_diar_device.set_enabled(meeting && ui.local_diar.selection() == Some(1));
            }
            ui.received_start.set_enabled(!closing.get() && ui.local_start.enabled() && received_catalog.borrow().is_some() && ui.home_list.selected_item().is_some());
        } else if event == nwg::Event::OnNotice && handle == ui.probe_notice.handle {
            probe_running.set(false); ui.probe.set_enabled(true); ui.save.set_enabled(true);
            ui.settings_notice.set_text("키와 헤더 값은 로컬 파일에 암호화 없이 저장됩니다. 실제 처리 연결은 아직 미지원입니다.");
            match probe_receiver.try_recv() {
                Ok(Ok(())) => { nwg::modal_info_message(&ui.window, "연결 시험", "저장된 설정으로 연결했습니다."); }
                Ok(Err(e)) => { nwg::modal_error_message(&ui.window, "연결 시험 실패", &e); }
                Err(_) => { nwg::modal_error_message(&ui.window, "연결 시험 실패", "연결 시험 결과를 받지 못했습니다."); }
            }
        } else if event == nwg::Event::OnComboxBoxSelection {
            if handle == ui.local_mode.handle {
                let meeting = ui.local_mode.selection() == Some(2);
                ui.local_diar.set_enabled(meeting);
                ui.local_diar_device.set_enabled(meeting && ui.local_diar.selection() == Some(1));
                return;
            }
            if handle == ui.local_diar.handle {
                ui.local_diar_device.set_enabled(ui.local_mode.selection() == Some(2) && ui.local_diar.selection() == Some(1));
                return;
            }
            if handle == ui.local_model.handle || handle == ui.preview_format.handle { return; }
            dirty.set(true);
            if handle == ui.provider.handle {
                if let Some(provider) = ui.provider.selection().and_then(Provider::from_index) {
                    let mut d = state.borrow_mut(); d.url = ui.url.text(); d.model = ui.model.text();
                    update_secret(&mut d.key, ui.key.text(), ui.clear_key.check_state() == nwg::CheckBoxState::Checked);
                    d.select_provider(provider);
                    ui.url.set_text(&d.url); ui.model.set_text(&d.model); ui.key.set_text("");
                    ui.clear_key.set_check_state(nwg::CheckBoxState::Unchecked);
                }
            }
        } else if event == nwg::Event::OnTextInput {
            if handle != ui.local_preview.handle { dirty.set(true); }
        }
    });
    if !smoke || smoke_worker || smoke_public || smoke_local || smoke_received || smoke_model { nwg::dispatch_thread_events(); }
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

#[cfg(windows)]
fn firmware_installer() -> std::io::Result<std::process::Command> {
    use std::{io, process::Command};

    let installer = std::env::current_exe()?.with_file_name("eardrop-firmware.exe");
    if !installer.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound,
            "eardrop-firmware.exe를 찾을 수 없습니다. 배포 ZIP 전체를 같은 폴더에 압축 해제하세요."));
    }
    Ok(Command::new(installer))
}
