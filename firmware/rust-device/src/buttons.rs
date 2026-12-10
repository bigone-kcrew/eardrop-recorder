//! Experimental GPIO input only; not wired into recorder control or wake handling.
use esp_idf_svc::hal::gpio::{Input, PinDriver, Pins, Pull};
use esp_idf_svc::sys::EspError;

pub struct Buttons {
    boot: PinDriver<'static, Input>,
    pwr: PinDriver<'static, Input>,
}

impl Buttons {
    pub fn new(pins: Pins) -> Result<Self, EspError> {
        // Existing firmware hw.h/power_hal.cpp: BOOT=GPIO0, PWR=GPIO18,
        // INPUT_PULLUP; both are active low.
        let boot = PinDriver::input(pins.gpio0, Pull::Up)?;
        let pwr = PinDriver::input(pins.gpio18, Pull::Up)?;
        Ok(Self { boot, pwr })
    }

    pub fn pressed(&self) -> (bool, bool) {
        (self.boot.is_low(), self.pwr.is_low())
    }
}
