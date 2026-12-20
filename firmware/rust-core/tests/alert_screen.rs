use eardrop_firmware_core::screen::{draw_error, draw_pending, draw_uploaded, ErrorIcon, Frame4};

#[test]
fn transfer_result_screens_match_cpp() {
    let mut f = Frame4::new();
    draw_uploaded(&mut f, 3);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(
        f.data().as_slice(),
        include_bytes!("golden/alert-uploaded.bin")
    );
    draw_pending(&mut f, 4, false);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(
        f.data().as_slice(),
        include_bytes!("golden/alert-pending.bin")
    );
}
#[test]
fn error_screens_match_cpp() {
    let cases = [
        (
            "SD카드 없음",
            "녹음할 수 없어요\n공간을 비워 주세요",
            ErrorIcon::Sd,
            &include_bytes!("golden/alert-error-sd.bin")[..],
        ),
        (
            "배터리 부족",
            "충전 후 다시 켜 주세요",
            ErrorIcon::Battery,
            &include_bytes!("golden/alert-error-battery.bin")[..],
        ),
        (
            "인증서 지문 불일치",
            "PC의 지문을 확인하세요",
            ErrorIcon::Warning,
            &include_bytes!("golden/alert-error-warning.bin")[..],
        ),
    ];
    let mut f = Frame4::new();
    for (title, line, icon, expected) in cases {
        draw_error(&mut f, title, line, icon);
        assert_eq!(f.missing_glyphs(), 0);
        assert_eq!(f.data().as_slice(), expected);
    }
}
