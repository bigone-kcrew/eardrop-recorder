#[path = "../../rust-device/src/agc.rs"]
mod agc;

#[test]
fn preserves_silence_raises_quiet_audio_and_limits_peaks() {
    let mut agc = agc::Agc::default();
    let mut silence = [0; 1024];
    agc.apply(&mut silence, 16000);
    assert_eq!(silence, [0; 1024]);
    assert_eq!(agc.mean(), 1.0);
    let mut quiet = 120i16.to_le_bytes().repeat(512);
    agc.apply(&mut quiet, 16000);
    assert!(i16::from_le_bytes(quiet[1022..].try_into().unwrap()) > 120);
    let mut peak = 29000i16.to_le_bytes().repeat(512);
    agc.apply(&mut peak, 16000);
    assert!(peak.chunks_exact(2).all(|v| i16::from_le_bytes(v.try_into().unwrap()) <= 29205));
}
