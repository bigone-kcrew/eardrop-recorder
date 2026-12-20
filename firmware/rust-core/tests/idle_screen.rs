use eardrop_firmware_core::screen::{draw_idle, Color, Frame4, IdleInfo, WifiState};

fn input() -> IdleInfo<'static> {
    IdleInfo {
        pending_count: 2,
        battery_pct: 78,
        date_text: "12/04",
        week_text: "(금)",
        time_text: "09:10",
        last_text: "마지막 08:52",
        sd_text: "SD 14.7GB · 약 137시간",
        sd_warn: false,
        dual_server_buttons: true,
        wifi: WifiState::Unknown,
    }
}
#[test]
fn packed_pixel_bytes_and_clipping_match_cpp() {
    let mut f = Frame4::new();
    f.clear(Color::Black);
    f.set_pixel(0, 0, Color::White);
    f.set_pixel(3, 0, Color::Red);
    f.set_pixel(0, 1, Color::Yellow);
    assert_eq!(f.data()[0], 0x43);
    assert_eq!(f.data()[50], 0x80);
    f.set_pixel(-1, 0, Color::Red);
    assert_eq!(f.get(-1, 0), Color::White);
}
#[test]
fn dual_idle_matches_cpp_10000_byte_frame() {
    let mut f = Frame4::new();
    draw_idle(&mut f, &input());
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(f.data().as_slice(), include_bytes!("golden/idle_dual.bin"));
}
#[test]
fn single_idle_sd_warning_and_failed_wifi_match_cpp_frame() {
    let mut f = Frame4::new();
    let mut info = input();
    info.pending_count = 0;
    info.sd_warn = true;
    info.dual_server_buttons = false;
    info.wifi = WifiState::Failed;
    draw_idle(&mut f, &info);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(
        f.data().as_slice(),
        include_bytes!("golden/idle_single_warn.bin")
    );
}
