//! Compile-only I2S driver construction; ES8311 and recording are not implemented.
use esp_idf_svc::hal::{
    gpio::{Gpio14,Gpio15,Gpio16,Gpio38,Gpio45},
    i2s::{
        config::{Config, DataBitWidth, SlotMode, StdClkConfig, StdConfig, StdGpioConfig, StdSlotConfig},
        I2sBiDir, I2sDriver, I2S0,
    },
};
use esp_idf_svc::sys::EspError;

/// Configure I2S0 with the existing board pin map and 16-bit mono left slot.
/// Do not call on a device until ES8311/power ordering is implemented and tested.
#[allow(dead_code)]
pub fn prepare_i2s(i2s: I2S0<'static>, bclk:Gpio15<'static>, din:Gpio16<'static>, dout:Gpio45<'static>, mclk:Gpio14<'static>, ws:Gpio38<'static>, sample_rate: u32) -> Result<I2sDriver<'static, I2sBiDir>, EspError> {
    let config = StdConfig::new(
        Config::default(),
        StdClkConfig::from_sample_rate_hz(sample_rate),
        StdSlotConfig::philips_slot_default(DataBitWidth::Bits16, SlotMode::Mono),
        StdGpioConfig::default(),
    );
    // BCLK=15, DIN=16, DOUT=45, MCLK=14, WS=38 (hw.h).
    I2sDriver::new_std_bidir(i2s, &config, bclk, din, dout, Some(mclk), ws)
}

// I2C adapter remains uncalled until power sequencing and hardware tests exist.
struct CodecRegisters<'a, 'd> {
    bus: &'a mut esp_idf_svc::hal::i2c::I2cDriver<'d>,
}

impl eardrop_firmware_core::es8311::RegisterIo for CodecRegisters<'_, '_> {
    type Error = EspError;

    fn read(&mut self, register: u8) -> Result<u8, Self::Error> {
        let timeout = esp_idf_svc::hal::delay::TickType::new_millis(1000).ticks();
        let mut value = [0];
        // The existing Arduino Wire driver sends STOP after the register address.
        self.bus.write(0x18, &[register], timeout)?;
        self.bus.read(0x18, &mut value, timeout)?;
        Ok(value[0])
    }

    fn write(&mut self, register: u8, value: u8) -> Result<(), Self::Error> {
        let timeout = esp_idf_svc::hal::delay::TickType::new_millis(1000).ticks();
        self.bus.write(0x18, &[register, value], timeout)
    }

    fn delay_ms(&mut self, milliseconds: u32) -> Result<(), Self::Error> {
        esp_idf_svc::hal::delay::FreeRtos::delay_ms(milliseconds);
        Ok(())
    }
}

#[allow(dead_code)]
pub fn initialize_codec(
    bus: &mut esp_idf_svc::hal::i2c::I2cDriver<'_>, rate: u32, gain_db: i32,
) -> Result<(), eardrop_firmware_core::es8311::CodecError<EspError>> {
    eardrop_firmware_core::es8311::initialize(&mut CodecRegisters { bus }, rate, gain_db)
}
