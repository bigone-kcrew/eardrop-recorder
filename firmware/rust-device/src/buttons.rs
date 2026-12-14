//! Experimental GPIO input only; not wired into recorder control or wake handling.
use esp_idf_svc::hal::gpio::{Input, PinDriver, Gpio0, Gpio18, Pull};
use esp_idf_svc::sys::EspError;

pub struct Buttons {
    boot: PinDriver<'static, Input>,
    pwr: PinDriver<'static, Input>,
}

impl Buttons {
    pub fn new(boot_pin:Gpio0<'static>, pwr_pin:Gpio18<'static>) -> Result<Self, EspError> {
        // Existing firmware hw.h/power_hal.cpp: BOOT=GPIO0, PWR=GPIO18,
        // INPUT_PULLUP; both are active low.
        let boot = PinDriver::input(boot_pin, Pull::Up)?;
        let pwr = PinDriver::input(pwr_pin, Pull::Up)?;
        Ok(Self { boot, pwr })
    }

    pub fn pressed(&self) -> (bool, bool) {
        (self.boot.is_low(), self.pwr.is_low())
    }
}
