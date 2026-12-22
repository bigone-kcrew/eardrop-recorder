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
fn check_idle_layout(frame: &Frame4, legacy: &[u8; 10000]) {
    for (index, (actual, expected)) in frame.data().iter().zip(legacy).enumerate() {
        let (x, y) = ((index % 50) * 4, index / 50);
        if (132..180).contains(&x) && ((88..105).contains(&y) || (116..133).contains(&y)) {
            continue;
        }
        assert_eq!(actual, expected, "unexpected change at ({x}, {y})");
    }
    for y in [88, 116] {
        for x in 132..180 {
            assert_eq!(frame.get(x, y), Color::Black);
        }
        assert_eq!(frame.get(131, y), Color::White);
        assert_eq!(frame.get(180, y), Color::White);
    }
}

#[test]
fn dual_idle_keeps_legacy_layout_and_aligns_badges() {
    let mut f = Frame4::new();
    draw_idle(&mut f, &input());
    assert_eq!(f.missing_glyphs(), 0);
    check_idle_layout(&f, include_bytes!("golden/idle_dual.bin"));
}
#[test]
fn single_idle_keeps_legacy_layout_and_aligns_badges() {
    let mut f = Frame4::new();
    let mut info = input();
    info.pending_count = 0;
    info.sd_warn = true;
    info.dual_server_buttons = false;
    info.wifi = WifiState::Failed;
    draw_idle(&mut f, &info);
    assert_eq!(f.missing_glyphs(), 0);
    check_idle_layout(&f, include_bytes!("golden/idle_single_warn.bin"));
}
