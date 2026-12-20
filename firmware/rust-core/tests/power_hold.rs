use eardrop_firmware_core::power_hold::{assert_power_hold, PowerHoldIo};

#[derive(Default)]
struct Fake { calls: Vec<&'static str>, fail_at: Option<usize> }
impl PowerHoldIo for Fake {
    type Error = &'static str;
    fn set_output(&mut self) -> Result<(), Self::Error> { self.step("output") }
    fn set_high(&mut self) -> Result<(), Self::Error> { self.step("high") }
    fn release_hold(&mut self) -> Result<(), Self::Error> { self.step("release") }
    fn release_audio_hold(&mut self) -> Result<(), Self::Error> { self.step("audio") }
    fn release_epd_hold(&mut self) -> Result<(), Self::Error> { self.step("epd") }
    fn disable_deep_hold(&mut self) -> Result<(), Self::Error> { self.step("deep") }
}
impl Fake {
    fn step(&mut self, name: &'static str) -> Result<(), &'static str> {
        self.calls.push(name);
        if self.fail_at == Some(self.calls.len()) { Err("failed") } else { Ok(()) }
    }
}
#[test]
fn preserves_existing_high_before_and_after_release_order() {
    let mut fake = Fake::default();
    assert_eq!(assert_power_hold(&mut fake), Ok(()));
    assert_eq!(fake.calls, ["output", "high", "release", "audio", "epd", "deep", "output", "high"]);
}
#[test]
fn stops_on_first_failure() {
    for at in 1..=8 {
        let mut fake = Fake { fail_at: Some(at), ..Default::default() };
        assert_eq!(assert_power_hold(&mut fake), Err("failed"));
        assert_eq!(fake.calls.len(), at);
    }
}
