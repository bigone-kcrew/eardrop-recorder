use eardrop_firmware_core::screen::{draw_setup, Frame4, QrMatrix, SetupError};

#[test]
fn synthetic_wifi_payload_and_render_match_cpp_end_to_end() {
    let mut frame = Frame4::new();
    eardrop_firmware_core::screen::draw_setup_wifi(
        &mut frame,
        "EARDROP-TEST",
        "example12",
        "192.168.4.1",
    )
    .unwrap();
    assert_eq!(
        frame.data().as_slice(),
        include_bytes!("golden/setup_screen.bin")
    );
}

#[test]
fn synthetic_setup_with_cpp_generated_matrix_matches_cpp_screen() {
    let data = include_bytes!("golden/setup_matrix.bin");
    let qr = QrMatrix {
        size: data[0] as usize,
        modules: &data[1..],
    };
    let mut frame = Frame4::new();
    assert_eq!(
        draw_setup(
            &mut frame,
            "EARDROP-TEST",
            "example12",
            "192.168.4.1",
            Some(qr)
        ),
        Ok(())
    );
    assert_eq!(frame.missing_glyphs(), 0);
    assert_eq!(
        frame.data().as_slice(),
        include_bytes!("golden/setup_screen.bin")
    );
}
#[test]
fn rejects_malformed_qr_before_writing_frame() {
    let mut frame = Frame4::new();
    let data = [0; 20];
    assert_eq!(
        draw_setup(
            &mut frame,
            "x",
            "x",
            "x",
            Some(QrMatrix {
                size: 21,
                modules: &data
            })
        ),
        Err(SetupError::InvalidQr)
    );
    assert!(frame.data().iter().all(|&b| b == 0x55));
    assert_eq!(
        draw_setup(
            &mut frame,
            "x",
            "x",
            "x",
            Some(QrMatrix {
                size: usize::MAX,
                modules: &data
            })
        ),
        Err(SetupError::InvalidQr)
    );
}
