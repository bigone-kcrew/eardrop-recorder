#[path = "../../rust-device/src/panel_status.rs"]
mod panel_status;
use eardrop_firmware_core::{
    screen::{CaptureStatus, Frame4},
    ui_state::Mode,
};
use panel_status::{Screens, View};
#[test]
fn refresh_only_latest_view_and_keep_identical_frames_idle() {
    let screens = Screens::new();
    let ready = View::Status(CaptureStatus::Ready);
    assert!(screens.changed(None) == Some(ready));
    assert!(screens.changed(Some(ready)).is_none());
    screens.set(View::Recording {
        mode: Mode::Meeting,
        minutes: 0,
        markers: 0,
    });
    let update = View::Recording {
        mode: Mode::Meeting,
        minutes: 3,
        markers: 2,
    };
    screens.set(update);
    assert!(screens.changed(Some(ready)) == Some(update));
    let mut frame = Frame4::try_new().unwrap();
    panel_status::render(&mut frame, update, true);
    assert_eq!(frame.missing_glyphs(), 0);
    assert!(frame.data().iter().any(|&b| b != 0x55));
    let saved = View::Status(CaptureStatus::Saved);
    screens.set(saved);
    panel_status::render(&mut frame, saved, false);
    assert_eq!(frame.missing_glyphs(), 0);
    assert!(screens.changed(Some(saved)).is_none());
}
