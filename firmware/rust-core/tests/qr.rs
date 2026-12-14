use eardrop_firmware_core::qr::{encode, format_bits, gf_mul, rs_remainder, wifi_payload};

#[test]
fn known_galois_and_reed_solomon_values() {
    assert_eq!(gf_mul(2, 0x80), 0x1d);
    let data = [
        32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17,
    ];
    assert_eq!(
        rs_remainder(&data, 10),
        [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]
    );
    assert_eq!(format_bits(0, 0), 0x5412);
    assert_eq!(format_bits(1, 0), 0x77c4);
}
#[test]
fn matrices_match_cpp_encoder_at_multiple_versions() {
    for (payload, golden) in [
        (
            "hello".to_owned(),
            &include_bytes!("golden/qr_short.bin")[..],
        ),
        ("a".repeat(60), &include_bytes!("golden/qr_medium.bin")[..]),
        ("a".repeat(120), &include_bytes!("golden/qr_long.bin")[..]),
    ] {
        let q = encode(&payload).unwrap();
        assert_eq!(q.size as u8, golden[0]);
        assert_eq!(q.modules.as_slice(), &golden[1..]);
    }
    assert!(encode(&"a".repeat(200)).is_none());
}
#[test]
fn wifi_fields_escape_all_delimiters() {
    assert_eq!(
        wifi_payload("a;b", "p:w\\"),
        "WIFI:T:WPA;S:a\\;b;P:p\\:w\\\\;;"
    );
}
