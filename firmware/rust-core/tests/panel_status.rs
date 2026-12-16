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
    assert!(screens.changed(None) == Some(ready.clone()));
    assert!(screens.changed(Some(&ready)).is_none());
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
    screens.set(update.clone());
    assert!(screens.changed(Some(&ready)) == Some(update.clone()));
    let mut frame = Frame4::try_new().unwrap();
    panel_status::render(&mut frame, &update, true, 16000);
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
    screens.set(saved.clone());
    panel_status::render(&mut frame, &saved, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(10, 84), Color::Black);
    assert_eq!(frame.get(10, 112), Color::Black);
    assert_eq!(frame.get(0, 199), Color::Yellow);
    assert!(screens.changed(Some(&saved)).is_none());
    panel_status::render(&mut frame, &ready, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(0, 199), Color::White);
}

#[test]
fn storage_failure_remains_visible() {
    let mut frame = Frame4::new();
    panel_status::render(&mut frame, &View::Status(CaptureStatus::Failed), false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
}

#[test]
fn idle_clock_and_small_adc_variations_do_not_flash_the_panel() {
    let previous = Standby { date: Some((12, 16, "(수)")), time: Some((11, 59)),
        battery_pct: Some(78), pending_count: Some(2), ..Standby::default() };
    let now = Standby { time: Some((12, 0)), battery_pct: Some(79), ..previous };
    assert!(!now.needs_refresh(previous));
    assert!(Standby { pending_count: Some(1), ..now }.needs_refresh(previous));
    assert!(Standby { battery_pct: Some(100), ..now }.needs_refresh(previous));
    assert!(Standby { wifi: eardrop_firmware_core::screen::WifiState::Failed, ..now }.needs_refresh(previous));
    assert!(Standby { date: Some((12, 17, "(목)")), ..now }.needs_refresh(previous));
}

#[test]
fn list_and_usb_setup_have_their_device_glyphs() {
    use panel_status::ListEntry;
    let mut frame = Frame4::new();
    panel_status::render(&mut frame, &View::UsbSetup, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    panel_status::render(&mut frame, &View::UsbSetupFailed, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    panel_status::render(&mut frame, &View::UsbSetupApproval, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    panel_status::render(&mut frame, &View::PhoneSetup {
        ssid: "EARDROP-01AB".into(), password: "M2PW254R9K".into(),
    }, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(12, 36), Color::Black);
    panel_status::render(&mut frame, &View::PhoneSetupFailed, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    let row = ListEntry { path: "rec/unsynced/a.wav".into(), date: "--:--".into(),
        duration: "0:12".into(), mode: 'p', state: 1, playing: true };
    panel_status::render(&mut frame, &View::List { rows: vec![row], page: 0, pages: 1 }, false, 16000);
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(frame.get(152, 27), Color::Black);
}

#[test]
fn battery_jumps_need_confirmation_and_failed_reads_keep_last_value() {
    let mut status = Standby::default();
    let mut previous = None;
    for (reading, shown) in [(Some(70), 70), (Some(76), 70), (Some(70), 70),
        (Some(76), 70), (None, 70), (Some(76), 70), (Some(77), 77)] {
        status.update_battery(reading, &mut previous);
        assert_eq!(status.battery_pct, Some(shown));
    }
}
