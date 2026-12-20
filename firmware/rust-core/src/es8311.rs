//! ES8311 register sequence for the recorder's 16-bit, 256× MCLK, analog mic mode.
//!
//! SPDX-FileCopyrightText: 2015-2022 Espressif Systems (Shanghai) CO LTD
//! SPDX-License-Identifier: Apache-2.0
//! Adapted from firmware/recorder/src/vendor/es8311.cpp, also available at
//! https://github.com/waveshareteam/ESP32-S3-ePaper-1.54G/blob/main/Example/Arduino_3.2.0/examples/07_Audio_out/es8311.cpp
//! Partial Rust port modified to inject I/O, validate rates before I/O, and
//! propagate all I/O failures. License: ../LICENSE-ES8311-Apache-2.0
//! I/O is injected; this module does not access hardware on its own.
use crate::audio_config::microphone_gain_index;

pub trait RegisterIo {
    type Error;
    fn read(&mut self, register: u8) -> Result<u8, Self::Error>;
    fn write(&mut self, register: u8, value: u8) -> Result<(), Self::Error>;
    fn delay_ms(&mut self, milliseconds: u32) -> Result<(), Self::Error>;
}
#[derive(Debug, PartialEq, Eq)]
pub enum CodecError<E> { UnsupportedRate, Io(E) }

/// Configure the supported recorder rates only. All I/O errors stop initialization.
pub fn initialize<T: RegisterIo>(io: &mut T, rate: u32, gain_db: i32) -> Result<(), CodecError<T::Error>> {
    if !matches!(rate, 16000 | 32000 | 48000) { return Err(CodecError::UnsupportedRate); }
    // The coefficient table entries at rate*256 have identical dividers for
    // the three supported rates: pre_div=1, pre_multi=0, bclk_div=4, OSR=16.
    io.write(0x00, 0x1f).map_err(CodecError::Io)?;
    io.delay_ms(20).map_err(CodecError::Io)?;
    io.write(0x00, 0x00).map_err(CodecError::Io)?;
    io.write(0x00, 0x80).map_err(CodecError::Io)?;
    io.write(0x01, 0x3f).map_err(CodecError::Io)?;
    let reg06 = io.read(0x06).map_err(CodecError::Io)? & !0x20;
    io.write(0x06, reg06).map_err(CodecError::Io)?;
    let reg02 = io.read(0x02).map_err(CodecError::Io)? & 0x07;
    io.write(0x02, reg02).map_err(CodecError::Io)?;
    io.write(0x03, 0x10).map_err(CodecError::Io)?;
    io.write(0x04, 0x10).map_err(CodecError::Io)?;
    io.write(0x05, 0x00).map_err(CodecError::Io)?;
    let reg06 = (io.read(0x06).map_err(CodecError::Io)? & 0xe0) | 0x03;
    io.write(0x06, reg06).map_err(CodecError::Io)?;
    let reg07 = io.read(0x07).map_err(CodecError::Io)? & 0xc0;
    io.write(0x07, reg07).map_err(CodecError::Io)?;
    io.write(0x08, 0xff).map_err(CodecError::Io)?;
    let reg00 = io.read(0x00).map_err(CodecError::Io)? & 0xbf;
    io.write(0x00, reg00).map_err(CodecError::Io)?;
    for (reg, value) in [(0x09,0x0c), (0x0a,0x0c), (0x0d,1), (0x0e,2), (0x12,0),
        (0x13,0x10), (0x1c,0x6a), (0x37,8), (0x17,0xc8), (0x14,0x1a),
        (0x16,microphone_gain_index(gain_db))] {
        io.write(reg, value).map_err(CodecError::Io)?;
    }
    Ok(())
}
