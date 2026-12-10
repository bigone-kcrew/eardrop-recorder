//! Testable early power hold release sequence, independent of GPIO access.

pub trait PowerHoldIo {
    type Error;
    fn set_output(&mut self) -> Result<(), Self::Error>;
    fn set_high(&mut self) -> Result<(), Self::Error>;
    fn release_hold(&mut self) -> Result<(), Self::Error>;
    fn release_audio_hold(&mut self) -> Result<(), Self::Error>;
    fn release_epd_hold(&mut self) -> Result<(), Self::Error>;
    fn disable_deep_hold(&mut self) -> Result<(), Self::Error>;
}

/// Match the GPIO17-specific order of the existing early power initialization.
pub fn assert_power_hold<T: PowerHoldIo>(io: &mut T) -> Result<(), T::Error> {
    io.set_output()?;
    io.set_high()?;
    io.release_hold()?;
    io.release_audio_hold()?;
    io.release_epd_hold()?;
    io.disable_deep_hold()?;
    io.set_output()?;
    io.set_high()?;
    Ok(())
}
