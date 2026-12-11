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
fn personal_recording_matches_cpp() {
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
fn single_server_without_timestamp_matches_cpp() {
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
