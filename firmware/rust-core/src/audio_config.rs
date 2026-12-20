//! Pure parameters shared by the experimental ES8311/I2S setup.

/// Match the existing C++ clamp and 6 dB step selection.
pub fn microphone_gain_index(gain_db: i32) -> u8 {
    (gain_db / 6).clamp(0, 7) as u8
}

/// The existing codec setup uses MCLK = 256 * sample rate.
pub fn master_clock_hz(sample_rate: u32) -> u32 {
    sample_rate.wrapping_mul(256)
}
