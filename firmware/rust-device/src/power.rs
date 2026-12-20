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

#[cfg(feature = "recording-experiment")]
const BUTTON_WAKE: u64 = (1 << 0) | (1 << 18);

#[cfg(feature = "recording-experiment")]
pub fn wake_buttons() -> (bool, bool) {
    // EXT1 status is zero for a cold boot or timer wake.
    let pins = unsafe { sys::esp_sleep_get_ext1_wakeup_status() };
    (pins & 1 != 0, pins & (1 << 18) != 0)
}

#[cfg(feature = "recording-experiment")]
pub fn prepare_sleep() -> Result<(), EspError> {
    // GPIO0 and GPIO18 are the board's active-low RTC wake inputs.
    unsafe {
        esp!(sys::rtc_gpio_pullup_en(0))?;
        esp!(sys::rtc_gpio_pullup_en(18))?;
        esp!(sys::rtc_gpio_pulldown_dis(0))?;
        esp!(sys::rtc_gpio_pulldown_dis(18))?;
        esp!(sys::esp_sleep_enable_ext1_wakeup(BUTTON_WAKE, sys::esp_sleep_ext1_wakeup_mode_t_ESP_EXT1_WAKEUP_ANY_LOW))?;
        esp!(sys::esp_sleep_enable_timer_wakeup(24 * 60 * 60 * 1_000_000))?;
    }
    Ok(())
}

#[cfg(feature = "recording-experiment")]
pub fn sleep(power_off: bool) -> Result<(), EspError> {
    use esp_idf_svc::hal::delay::FreeRtos;
    unsafe {
        // The audio and display workers have stopped, and both rails are off.
        esp!(sys::gpio_hold_en(AUDIO_POWER))?;
        esp!(sys::gpio_hold_en(EPD_POWER))?;
        if power_off {
            esp!(sys::gpio_set_level(VBAT_HOLD, 0))?;
            FreeRtos::delay_ms(100);
            // USB can keep the board powered even after releasing VBAT.
            esp!(sys::gpio_set_level(VBAT_HOLD, 1))?;
        }
        esp!(sys::gpio_hold_en(VBAT_HOLD))?;
        sys::gpio_deep_sleep_hold_en();
        sys::esp_deep_sleep_start();
    }
    Ok(())
}
