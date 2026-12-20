use eardrop_firmware_core::{pin_check, pin_failure_text, pin_normalize, PinFailure};

#[test]
fn normalizes_colons_spaces_and_uppercase_only() {
    let spaced = ["AB"; 32].join(": ");
    assert_eq!(pin_normalize(&spaced).map(|p| p.to_vec()), Some([b'a', b'b'].repeat(32)));
    assert!(pin_normalize(&"A".repeat(63)).is_none());
    assert!(pin_normalize(&"a".repeat(65)).is_none());
    assert!(pin_normalize(&format!("{}g", "a".repeat(63))).is_none());
    assert!(pin_normalize(&format!("{}\n", "a".repeat(64))).is_none());
    assert!(pin_normalize(&format!("{}é", "a".repeat(63))).is_none());
}

#[test]
fn checks_pins_without_turning_invalid_input_into_ca_fallback() {
    let pin = "a".repeat(64);
    assert_eq!(pin_check("", ""), PinFailure::None);
    assert_eq!(pin_check(" : ", &pin), PinFailure::Invalid);
    assert_eq!(pin_check("wrong", &pin), PinFailure::Invalid);
    assert_eq!(pin_check(&pin, ""), PinFailure::MissingCertificate);
    assert_eq!(pin_check(&pin, &"a".repeat(63)), PinFailure::MissingCertificate);
    assert_eq!(pin_check(&pin, &format!("{}b", "a".repeat(63))), PinFailure::Mismatch);
    assert_eq!(pin_check(&pin, &format!("b{}", "a".repeat(63))), PinFailure::Mismatch);
    assert_eq!(pin_check(&"A".repeat(64), &pin), PinFailure::None);
    assert_eq!(pin_check(&pin, &"A".repeat(64)), PinFailure::Mismatch);
}

#[test]
fn error_text_matches_existing_firmware() {
    assert_eq!(pin_failure_text(PinFailure::None), "");
    assert_eq!(pin_failure_text(PinFailure::Invalid), "인증서 지문 설정 오류");
    assert_eq!(pin_failure_text(PinFailure::MissingCertificate), "인증서 확인 실패");
    assert_eq!(pin_failure_text(PinFailure::Mismatch), "인증서 지문 불일치");
}
