#[path = "../../rust-device/src/panel_status.rs"]
mod panel_status;
use eardrop_firmware_core::{
    screen::{CaptureStatus, Color, Frame4},
    ui_state::Mode,
};
use panel_status::{Screens, Standby, View};
#[test]
fn refresh_only_latest_view_and_keep_identical_frames_idle() {
    let screens = Screens::new();
    let ready = View::Standby(Standby::default());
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
    panel_status::render(&mut frame, update, true, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert!(frame.data().iter().any(|&b| b != 0x55));
    let saved = View::Standby(Standby {
        date: Some((12, 15, "(화)")),
        time: Some((18, 59)),
        battery_pct: Some(78),
        free_bytes: Some(14 * 1024 * 1024 * 1024),
        pending_count: Some(1),
        saved: true,
        ..Standby::default()
    });
    screens.set(saved);
    panel_status::render(&mut frame, saved, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(10, 84), Color::Black);
    assert_eq!(frame.get(10, 112), Color::White);
    assert_eq!(frame.get(0, 199), Color::Yellow);
    assert!(screens.changed(Some(saved)).is_none());
    panel_status::render(&mut frame, ready, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(0, 199), Color::White);
}

#[test]
fn storage_failure_remains_visible() {
    let mut frame = Frame4::new();
    panel_status::render(&mut frame, View::Status(CaptureStatus::Failed), false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
}
