use eardrop_firmware_core::screen::{draw_recording, Frame4, RecordingView};
use eardrop_firmware_core::ui_state::Mode;

fn view() -> RecordingView<'static> {
    RecordingView {
        mode: Mode::Personal,
        elapsed_text: "0:25",
        info_text: "시작 09:10 · 09:35 기준",
        marker_count: 2,
        warn_title: "",
        warn_line: "",
        dual_server_buttons: true,
    }
}
#[test]
fn personal_recording_matches_reference() {
    let mut frame = Frame4::new();
    draw_recording(&mut frame, &view());
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(
        frame.data().as_slice(),
        include_bytes!("golden/recording_personal.bin")
    );
}
#[test]
fn meeting_battery_warning_matches_cpp() {
    let mut frame = Frame4::new();
    let mut v = view();
    v.mode = Mode::Meeting;
    v.warn_title = "배터리 부족";
    v.warn_line = "충전을 준비하세요";
    draw_recording(&mut frame, &v);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(
        frame.data().as_slice(),
        include_bytes!("golden/recording_warning.bin")
    );
}
#[test]
fn single_server_without_timestamp_matches_reference() {
    let mut frame = Frame4::new();
    let mut v = view();
    v.dual_server_buttons = false;
    v.info_text = "";
    draw_recording(&mut frame, &v);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(
        frame.data().as_slice(),
        include_bytes!("golden/recording_single.bin")
    );
}

#[test]
fn capture_status_views_have_all_device_font_glyphs_and_fit() {
    use eardrop_firmware_core::screen::{draw_capture_status, CaptureStatus};
    let mut frame = Frame4::new();
    assert!(std::mem::size_of::<Frame4>() < 128);
    for dual in [false, true] {
        for status in [
            CaptureStatus::Ready,
            CaptureStatus::Saved,
            CaptureStatus::LowBattery,
            CaptureStatus::Failed,
        ] {
            draw_capture_status(&mut frame, status, dual);
            assert_eq!(frame.missing_glyphs(), 0, "{status:?} dual={dual}");
            assert!(frame.data().iter().any(|b| *b != 0x55));
        }
    }
}

#[test]
fn capture_titles_and_recording_button_badges_share_dimensions() {
    use eardrop_firmware_core::screen::{draw_capture_status, CaptureStatus, Color};

    let mut frame = Frame4::new();
    for status in [CaptureStatus::Ready, CaptureStatus::Saved] {
        draw_capture_status(&mut frame, status, false);
        assert_eq!(frame.get(199, 62), Color::Black);
        assert_eq!(frame.get(199, 63), Color::White);
    }
    draw_recording(&mut frame, &view());
    assert_eq!(frame.get(199, 62), Color::Red);
    assert_eq!(frame.get(199, 63), Color::White);
    for x in [10, 57] {
        for y in [152, 168, 176, 192] {
            assert_eq!(frame.get(x, y), Color::Black, "{x},{y}");
        }
    }
    for y in [152, 168, 176, 192] {
        assert_eq!(frame.get(58, y), Color::White, "58,{y}");
    }
}
