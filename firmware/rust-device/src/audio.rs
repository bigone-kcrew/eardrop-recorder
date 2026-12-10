//! Compile-only I2S driver construction; ES8311 and recording are not implemented.
use esp_idf_svc::hal::{
    gpio::Pins,
    i2s::{
        config::{Config, DataBitWidth, SlotMode, StdClkConfig, StdConfig, StdGpioConfig, StdSlotConfig},
        I2sBiDir, I2sDriver, I2S0,
    },
};
use esp_idf_svc::sys::EspError;

/// Configure I2S0 with the existing board pin map and 16-bit mono left slot.
/// Do not call on a device until ES8311/power ordering is implemented and tested.
#[allow(dead_code)]
pub fn prepare_i2s(i2s: I2S0<'static>, pins: Pins, sample_rate: u32) -> Result<I2sDriver<'static, I2sBiDir>, EspError> {
    let config = StdConfig::new(
        Config::default(),
        StdClkConfig::from_sample_rate_hz(sample_rate),
        StdSlotConfig::philips_slot_default(DataBitWidth::Bits16, SlotMode::Mono),
        StdGpioConfig::default(),
    );
    // BCLK=15, DIN=16, DOUT=45, MCLK=14, WS=38 (hw.h).
    I2sDriver::new_std_bidir(i2s, &config, pins.gpio15, pins.gpio16, pins.gpio45, Some(pins.gpio14), pins.gpio38)
}
