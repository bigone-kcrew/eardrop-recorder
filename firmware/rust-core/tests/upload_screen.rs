use eardrop_firmware_core::screen::{draw_uploading, Frame4, UploadView};

fn view() -> UploadView<'static> {
    UploadView {
        pct: 62,
        size_text: "49MB / 79MB",
        rate_text: "41KB/s",
        eta_text: "약 12분 남음",
        file_text: "2 / 3",
        line_text: "회의 · 41:08",
        time_text: "09:35",
    }
}
#[test]
fn transfer_progress_matches_cpp_frame() {
    let mut f = Frame4::new();
    draw_uploading(&mut f, "전송 중", &view());
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(
        f.data().as_slice(),
        include_bytes!("golden/upload_progress.bin")
    );
}
#[test]
fn preparing_without_time_matches_cpp_frame() {
    let mut f = Frame4::new();
    let mut v = view();
    v.pct = -1;
    v.time_text = "";
    draw_uploading(&mut f, "전송 중", &v);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(
        f.data().as_slice(),
        include_bytes!("golden/upload_preparing.bin")
    );
}

#[test]
fn percent_above_100_is_clamped() {
    let mut a = Frame4::new();
    let mut b = Frame4::new();
    let mut v = view();
    v.pct = 100;
    draw_uploading(&mut a, "전송 중", &v);
    v.pct = 999;
    draw_uploading(&mut b, "전송 중", &v);
    assert_eq!(a.data(), b.data());
}
