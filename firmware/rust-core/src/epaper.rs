//! Experimental 1.54-inch four-color panel protocol; no device access here.
//! Derived from Waveshare `firmware/recorder/src/vendor/EPD_1in54g.cpp`.
//! Permission and warranty notice: `firmware/rust-device/WAVESHARE-LICENSE.txt`.

pub const FRAME_BYTES: usize = 10_000;
pub trait Io {
    type Error;
    fn power_on(&mut self) -> Result<(), Self::Error>;
    fn power_off(&mut self) -> Result<(), Self::Error>;
    fn reset(&mut self) -> Result<(), Self::Error>;
    fn command(&mut self, byte: u8) -> Result<(), Self::Error>;
    fn data(&mut self, byte: u8) -> Result<(), Self::Error>;
    fn ready(&mut self) -> Result<bool, Self::Error>;
    fn delay_ms(&mut self, ms: u32);
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> { Io(E), Timeout, FrameSize }
fn wait<I: Io>(io: &mut I) -> Result<(), Error<I::Error>> {
    io.delay_ms(100);
    for _ in 0..12_000 {
        if io.ready().map_err(Error::Io)? { return Ok(()); }
        io.delay_ms(5);
    }
    Err(Error::Timeout)
}
fn write<I: Io>(io: &mut I, command: u8, data: &[u8]) -> Result<(), Error<I::Error>> {
    io.command(command).map_err(Error::Io)?;
    for &byte in data { io.data(byte).map_err(Error::Io)?; }
    Ok(())
}
pub fn initialize<I: Io>(io: &mut I, fast: bool) -> Result<(), Error<I::Error>> {
    io.reset().map_err(Error::Io)?;
    for (cmd, data) in [(0x4d, &b"\x78"[..]), (0x00, &b"\x0f\x29"[..]),
        (0x06, &b"\x0d\x12\x30\x20\x19\x2a\x22"[..]), (0x50, &b"\x37"[..]),
        (0x61, &b"\x00\xc8\x00\xc8"[..]), (0xe9, &b"\x01"[..]), (0x30, &b"\x08"[..])] {
        write(io, cmd, data)?;
    }
    write(io, 0x04, &[])?;
    wait(io)?;
    if fast {
        write(io, 0xe0, &[2])?; write(io, 0xe6, &[0x5d])?;
        write(io, 0xa5, &[0])?; wait(io)?;
    }
    Ok(())
}
pub fn display<I: Io>(io: &mut I, frame: &[u8]) -> Result<(), Error<I::Error>> {
    if frame.len() != FRAME_BYTES { return Err(Error::FrameSize); }
    write(io, 0x10, frame)?;
    write(io, 0x12, &[0])?;
    wait(io)
}
pub fn sleep<I: Io>(io: &mut I) -> Result<(), Error<I::Error>> {
    write(io, 0x02, &[0])?; wait(io)?; write(io, 0x07, &[0xa5])
}

/// Always attempt power-off, even if power-on or a panel operation fails.
/// Preserve both errors when cleanup itself fails.
#[derive(Debug, PartialEq, Eq)]
pub struct RefreshError<E> {
    pub operation: Option<Error<E>>,
    pub power_off: Option<E>,
}
pub fn refresh<I: Io>(io: &mut I, frame: &[u8], fast: bool) -> Result<(), RefreshError<I::Error>> {
    // Reject invalid input before touching the panel or power supply.
    if frame.len() != FRAME_BYTES {
        return Err(RefreshError { operation: Some(Error::FrameSize), power_off: None });
    }
    let operation = io.power_on().map_err(Error::Io)
        .and_then(|()| initialize(io, fast))
        .and_then(|()| display(io, frame))
        .and_then(|()| sleep(io))
        .err();
    let power_off = io.power_off().err();
    if operation.is_some() || power_off.is_some() {
        Err(RefreshError { operation, power_off })
    } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;
    #[derive(Default)] struct Mock { events: Vec<(u8,u8)>, ready: bool, delays: u32, fail_reset: bool, fail_off: bool }
    impl Io for Mock {
        type Error = ();
        fn power_on(&mut self)->Result<(),()>{ self.events.push((3,1)); Ok(()) }
        fn power_off(&mut self)->Result<(),()>{ self.events.push((3,0)); if self.fail_off {Err(())} else {Ok(())} }
        fn reset(&mut self)->Result<(),()>{ self.events.push((2,0)); if self.fail_reset {Err(())} else {Ok(())} }
        fn command(&mut self,b:u8)->Result<(),()>{self.events.push((0,b));Ok(())}
        fn data(&mut self,b:u8)->Result<(),()>{self.events.push((1,b));Ok(())}
        fn ready(&mut self)->Result<bool,()>{Ok(self.ready)}
        fn delay_ms(&mut self,ms:u32){self.delays+=ms;}
    }
    #[test] fn init_and_sleep_match_vendor_sequence() {
        let mut m=Mock{ready:true,..Default::default()}; initialize(&mut m,false).unwrap(); sleep(&mut m).unwrap();
        assert_eq!(m.events, [(2,0),(0,0x4d),(1,0x78),(0,0),(1,0x0f),(1,0x29),
          (0,6),(1,0x0d),(1,0x12),(1,0x30),(1,0x20),(1,0x19),(1,0x2a),(1,0x22),
          (0,0x50),(1,0x37),(0,0x61),(1,0),(1,0xc8),(1,0),(1,0xc8),(0,0xe9),(1,1),
          (0,0x30),(1,8),(0,4),(0,2),(1,0),(0,7),(1,0xa5)]);
    }
    #[test] fn invalid_size_and_timeout_stop_operations() {
        let mut m=Mock::default(); assert_eq!(display(&mut m,&[0]),Err(Error::FrameSize));
        assert!(m.events.is_empty()); assert_eq!(initialize(&mut m,false),Err(Error::Timeout));
        assert_eq!(m.delays,60_100); assert_eq!(m.events.last(),Some(&(0,4)));
    }
    #[test] fn frame_is_sent_then_refresh() {
        let mut m=Mock{ready:true,..Default::default()}; let frame=std::vec![0x55;FRAME_BYTES];
        display(&mut m,&frame).unwrap(); assert_eq!(m.events.len(),FRAME_BYTES+3);
        assert_eq!(m.events[0],(0,0x10)); assert_eq!(m.events[FRAME_BYTES+1],(0,0x12));
    }
    #[test] fn refresh_always_turns_off_power() {
        let frame = std::vec![0x55; FRAME_BYTES];
        let mut ok = Mock { ready:true, ..Default::default() };
        assert_eq!(refresh(&mut ok, &frame, false), Ok(()));
        assert_eq!(ok.events.first(), Some(&(3,1))); assert_eq!(ok.events.last(), Some(&(3,0)));
        let mut timeout = Mock::default();
        assert_eq!(refresh(&mut timeout, &frame, false), Err(RefreshError { operation: Some(Error::Timeout), power_off: None }));
        assert_eq!(timeout.events.last(), Some(&(3,0)));
        let mut reset_failure = Mock { fail_reset:true, fail_off:true, ..Default::default() };
        assert_eq!(refresh(&mut reset_failure, &frame, false), Err(RefreshError { operation: Some(Error::Io(())), power_off: Some(()) }));
        assert_eq!(reset_failure.events, [(3,1),(2,0),(3,0)]);
    }

}
