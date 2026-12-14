//! Experimental power hold release. Not complete power initialization.
use eardrop_firmware_core::power_hold::PowerHoldIo;
use esp_idf_svc::sys::{self, esp, EspError};

const VBAT_HOLD: sys::gpio_num_t = 17;
const AUDIO_POWER: sys::gpio_num_t = 42;
const EPD_POWER: sys::gpio_num_t = 6;

pub struct Gpio17Hold;

impl PowerHoldIo for Gpio17Hold {
    type Error = EspError;

    fn set_output(&mut self) -> Result<(), Self::Error> {
        // SAFETY: GPIO17 is the board's dedicated battery hold output. This
        // scaffold must never be flashed before power and sleep validation.
        esp!(unsafe { sys::gpio_set_direction(VBAT_HOLD, sys::gpio_mode_t_GPIO_MODE_OUTPUT) })
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        // SAFETY: GPIO17 is configured as the board battery hold output.
        esp!(unsafe { sys::gpio_set_level(VBAT_HOLD, 1) })
    }

    fn release_hold(&mut self) -> Result<(), Self::Error> {
        // SAFETY: GPIO17 was selected specifically; no other GPIO is changed.
        esp!(unsafe { sys::gpio_hold_dis(VBAT_HOLD) })
    }

    fn release_audio_hold(&mut self) -> Result<(), Self::Error> {
        // SAFETY: GPIO42 is the board's dedicated audio power pin.
        esp!(unsafe { sys::gpio_hold_dis(AUDIO_POWER) })
    }

    fn release_epd_hold(&mut self) -> Result<(), Self::Error> {
        // SAFETY: GPIO6 is the board's dedicated display power pin.
        esp!(unsafe { sys::gpio_hold_dis(EPD_POWER) })
    }

    fn disable_deep_hold(&mut self) -> Result<(), Self::Error> {
        // SAFETY: disable only the global deep-sleep hold, as in early_init.
        unsafe { sys::gpio_deep_sleep_hold_dis() };
        Ok(())
    }
}
