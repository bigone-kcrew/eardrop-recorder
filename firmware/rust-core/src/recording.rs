//! Mockable recording data path. Not connected to I2S, tasks or SD hardware.
//! PCM is mono 16-bit little endian. The caller supplies both buffers, which
//! must live outside a small device task stack.
use crate::{wav_header, wav_recover, WavInfo};

pub trait Sink {
    type Error;
    /// Write all bytes or return an error, including on a short write.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;
    fn seek(&mut self, offset: u64) -> Result<(), Self::Error>;
    fn flush(&mut self) -> Result<(), Self::Error>;
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> { Io(E), InvalidBuffer, Unaligned, TooLarge, Stopped }
#[derive(Debug, PartialEq, Eq)]
pub struct ResultInfo { pub bytes: u32, pub dropped_bytes: u64, pub duration_s: u32 }

pub struct Session<'a, S: Sink> {
    sink: S, ring: &'a mut [u8], scratch: &'a mut [u8], read: usize, len: usize,
    rate: u32, bytes: u32, dropped: u64, stopped: bool,
}
impl<'a, S: Sink> Session<'a, S> {
    pub fn start(mut sink: S, ring: &'a mut [u8], scratch: &'a mut [u8], rate: u32) -> Result<Self, Error<S::Error>> {
        if ring.is_empty() || ring.len()%2 != 0 || scratch.is_empty() || scratch.len()%2 != 0 || rate == 0 { return Err(Error::InvalidBuffer); }
        sink.write_all(&wav_header(rate, 0)).map_err(Error::Io)?;
        Ok(Self { sink, ring, scratch, read: 0, len: 0, rate, bytes: 0, dropped: 0, stopped: false })
    }
    /// A complete reader block is dropped on overflow, as in the current firmware.
    pub fn push(&mut self, pcm: &[u8]) -> Result<(), Error<S::Error>> {
        if self.stopped { return Err(Error::Stopped); }
        if pcm.len()%2 != 0 { return Err(Error::Unaligned); }
        if pcm.len() > self.ring.len() - self.len { self.dropped += pcm.len() as u64; return Ok(()); }
        let write = (self.read + self.len) % self.ring.len();
        let first = pcm.len().min(self.ring.len()-write);
        self.ring[write..write+first].copy_from_slice(&pcm[..first]);
        self.ring[..pcm.len()-first].copy_from_slice(&pcm[first..]);
        self.len += pcm.len(); Ok(())
    }
    /// Write complete output blocks. `drain` also writes the final partial block.
    pub fn write_pending(&mut self, drain: bool) -> Result<(), Error<S::Error>> {
        if self.stopped { return Err(Error::Stopped); }
        while self.len >= self.scratch.len() || (drain && self.len != 0) {
            let n = self.len.min(self.scratch.len());
            let count = u32::try_from(n).map_err(|_| Error::TooLarge)?;
            let next = self.bytes.checked_add(count).ok_or(Error::TooLarge)?;
            // RIFF size field includes 36 header bytes.
            if next > u32::MAX - 36 { return Err(Error::TooLarge); }
            let first = n.min(self.ring.len()-self.read);
            self.scratch[..first].copy_from_slice(&self.ring[self.read..self.read+first]);
            self.scratch[first..n].copy_from_slice(&self.ring[..n-first]);
            if let Err(err) = self.sink.write_all(&self.scratch[..n]) { self.stopped = true; return Err(Error::Io(err)); }
            self.bytes = next; self.read = (self.read+n)%self.ring.len(); self.len -= n;
        }
        Ok(())
    }
    pub fn checkpoint(&mut self) -> Result<(), Error<S::Error>> {
        if self.stopped { return Err(Error::Stopped); }
        let update = self.sink.flush().and_then(|()| self.sink.seek(0))
            .and_then(|()| self.sink.write_all(&wav_header(self.rate,self.bytes)))
            .and_then(|()| self.sink.flush()).and_then(|()| self.sink.seek(44 + self.bytes as u64));
        if let Err(err) = update { self.stopped = true; return Err(Error::Io(err)); }
        Ok(())
    }
    pub fn finish(mut self) -> Result<(S, ResultInfo), Error<S::Error>> {
        self.write_pending(true)?; self.checkpoint()?;
        let info = ResultInfo { bytes:self.bytes, dropped_bytes:self.dropped, duration_s:self.bytes / 2 / self.rate };
        Ok((self.sink,info))
    }
    pub fn into_sink(self) -> S { self.sink }
}
/// Mirror current firmware recovery: a valid nonzero header length is retained.
pub fn recover_header(header: &[u8;44], file_bytes: u64) -> Option<([u8;44], WavInfo)> {
    let info = wav_recover(header,file_bytes);
    if !info.ok { return None; }
    Some((wav_header(info.sample_rate,info.data_bytes), info))
}

/// Reconstruct an interrupted *recorder-owned* PCM file using its physical size.
/// Only call when a durable recording-in-progress marker identifies this exact
/// file. An absent metadata file alone does not establish ownership. The caller
/// must retain the original and confirm this candidate before changing it.
/// Canonical 44-byte mono PCM16 only; even trailing bytes can still be corruption
/// or unflushed/preallocated data, so filesystem length cannot prove validity.
#[derive(Debug, PartialEq, Eq)]
pub enum RecoveryError { UnverifiedOwnership, InvalidFormat, InvalidSize }
pub fn interrupted_recovery_candidate(
    header: &[u8; 44], file_bytes: u64, verified_in_progress: bool,
) -> Result<([u8; 44], WavInfo), RecoveryError> {
    if !verified_in_progress { return Err(RecoveryError::UnverifiedOwnership); }
    if file_bytes < 44 || file_bytes - 44 > u64::from(u32::MAX - 36) {
        return Err(RecoveryError::InvalidSize);
    }
    let rate = u32::from_le_bytes(header[24..28].try_into().unwrap());
    let canonical = wav_header(rate, 0);
    // Ignore only RIFF and data sizes: they may be stale after an interruption.
    if rate == 0 || rate > u32::MAX / 2 || header[..4] != canonical[..4]
        || header[8..40] != canonical[8..40] {
        return Err(RecoveryError::InvalidFormat);
    }
    let bytes = ((file_bytes - 44) & !1) as u32;
    Ok((wav_header(rate, bytes), WavInfo { ok: true, sample_rate: rate, data_bytes: bytes }))
}

/// The implementation must durably create/replace a marker atomically and
/// durably remove it; marker data must identify one exact newly-created file.
/// Neither operation may follow an untrusted path or overwrite an existing WAV.
pub trait MarkedSink: Sink {
    fn create_marker_atomic(&mut self) -> Result<(), Self::Error>;
    fn remove_marker_durable(&mut self) -> Result<(), Self::Error>;
}
/// A marker is created before the WAV header; only a flushed final header
/// permits marker removal. A failed start or finish leaves recovery evidence.
pub struct MarkedSession<'a, S: MarkedSink>(Session<'a, S>);
impl<'a, S: MarkedSink> MarkedSession<'a, S> {
    pub fn start(mut sink: S, ring: &'a mut [u8], scratch: &'a mut [u8], rate: u32) -> Result<Self, Error<S::Error>> {
        if ring.is_empty() || ring.len()%2 != 0 || scratch.is_empty() || scratch.len()%2 != 0 || rate == 0 {
            return Err(Error::InvalidBuffer);
        }
        sink.create_marker_atomic().map_err(Error::Io)?;
        Session::start(sink, ring, scratch, rate).map(Self)
    }
    pub fn push(&mut self, pcm: &[u8]) -> Result<(), Error<S::Error>> { self.0.push(pcm) }
    pub fn write_pending(&mut self, drain: bool) -> Result<(), Error<S::Error>> { self.0.write_pending(drain) }
    pub fn checkpoint(&mut self) -> Result<(), Error<S::Error>> { self.0.checkpoint() }
    pub fn finish(self) -> Result<(S, ResultInfo), Error<S::Error>> {
        let (mut sink, info) = self.0.finish()?;
        sink.remove_marker_durable().map_err(Error::Io)?;
        Ok((sink, info))
    }
}
