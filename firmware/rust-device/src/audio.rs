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

#[cfg(feature = "recording-experiment")]
pub fn play_tones(
    i2s: &mut I2sDriver<'_, I2sBiDir>,
    bus: &mut esp_idf_svc::hal::i2c::I2cDriver<'_>,
    rate: u32,
    frequencies: &[u32],
) -> std::io::Result<()> {
    use eardrop_firmware_core::es8311::RegisterIo;
    use esp_idf_svc::hal::delay::{FreeRtos, TickType};
    use std::{f32::consts::{PI, TAU}, io};
    let mut codec = CodecRegisters { bus };
    let mute = codec.read(0x31).map_err(io::Error::other)?;
    codec.write(0x32, 77).map_err(io::Error::other)?;
    i2s.tx_enable().map_err(io::Error::other)?;
    let result = (|| {
        codec.write(0x31, mute & !0x60).map_err(io::Error::other)?;
        let frames = rate * 100 / 1000;
        let mut block = [0u8; 256];
        for &frequency in frequencies {
            let step = TAU * frequency as f32 / rate as f32;
            for start in (0..frames).step_by(block.len() / 2) {
                let count = (frames - start).min((block.len() / 2) as u32) as usize;
                for (index, sample) in block[..count * 2].chunks_exact_mut(2).enumerate() {
                    let position = start as f32 + index as f32;
                    let envelope = (PI * position / (frames - 1) as f32).sin();
                    let value = (6500. * envelope * envelope * (step * position).sin()) as i16;
                    sample.copy_from_slice(&value.to_le_bytes());
                }
                let mut written = 0;
                while written < count * 2 {
                    let bytes = i2s.write(&block[written..count * 2], TickType::new_millis(200).ticks())
                        .map_err(io::Error::other)?;
                    if bytes == 0 { return Err(io::ErrorKind::WriteZero.into()); }
                    written += bytes;
                }
            }
            FreeRtos::delay_ms(130);
        }
        Ok(())
    })();
    let disable = i2s.tx_disable().map_err(io::Error::other);
    let _ = codec.write(0x31, mute | 0x60);
    result.and(disable)
}

#[cfg(feature = "recording-experiment")]
pub fn play_wav(
    i2s: &mut I2sDriver<'_, I2sBiDir>,
    bus: &mut esp_idf_svc::hal::i2c::I2cDriver<'_>,
    mut file: std::fs::File,
    rate: u32,
    volume: u8,
    mut stopped: impl FnMut() -> bool,
) -> std::io::Result<()> {
    use eardrop_firmware_core::es8311::RegisterIo;
    use esp_idf_svc::hal::delay::TickType;
    use std::io::{self, Read};

    let mut header = [0; 44];
    file.read_exact(&mut header)?;
    let wav = eardrop_firmware_core::wav_recover(&header, file.metadata()?.len());
    if !wav.ok || !matches!(wav.sample_rate, 16000 | 32000 | 48000) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    initialize_codec(bus, rate, 0).map_err(|_| io::Error::other("playback codec"))?;
    let mut codec = CodecRegisters { bus };
    let mute = codec.read(0x31).map_err(io::Error::other)?;
    codec.write(0x31, mute & !0x60).map_err(io::Error::other)?;
    codec.write(0x32, (u16::from(volume.clamp(10, 100)) * 255 / 100) as u8).map_err(io::Error::other)?;
    i2s.tx_enable().map_err(io::Error::other)?;
    let result = (|| {
        let mut input = [0; 512];
        let mut output = Vec::with_capacity(input.len() * 3);
        let mut left = wav.data_bytes;
        let mut phase = 0;
        while left > 0 && !stopped() {
            let size = left.min(input.len() as u32) as usize;
            file.read_exact(&mut input[..size])?;
            output.clear();
            for sample in input[..size].chunks_exact(2) {
                phase += rate;
                while phase >= wav.sample_rate {
                    output.extend_from_slice(sample);
                    phase -= wav.sample_rate;
                }
            }
            let mut written = 0;
            while written < output.len() {
                let count = i2s.write(&output[written..], TickType::new_millis(200).ticks()).map_err(io::Error::other)?;
                if count == 0 { return Err(io::ErrorKind::WriteZero.into()); }
                written += count;
            }
            left -= size as u32;
        }
        if left == 0 { esp_idf_svc::hal::delay::FreeRtos::delay_ms(100); }
        Ok(())
    })();
    let disable = i2s.tx_disable().map_err(io::Error::other);
    let _ = codec.write(0x31, mute | 0x60);
    result.and(disable)
}
