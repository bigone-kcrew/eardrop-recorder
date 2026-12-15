//! Compile-only recording building blocks. Not invoked by device main.
//! Not a complete recorder: caller must coordinate ownership, cancellation,
//! WAV headers, task completion, SD errors, and PSRAM/I2S hardware validation.
#![allow(dead_code)]
use core::ptr::NonNull;
use esp_idf_svc::{hal::i2s::{I2sBiDir,I2sDriver},sys::{self,EspError}};
use std::io::{self,Write};

pub const RING_BYTES:usize=1024*1024;
const CAPS:u32=sys::MALLOC_CAP_SPIRAM | sys::MALLOC_CAP_8BIT;
#[derive(Debug)] pub enum MemoryError { InsufficientPsram, AllocationFailed }
struct Psram { ptr:NonNull<u8> }
impl Psram {
    fn allocate()->Result<Self,MemoryError> {
        // Fragmentation can still prevent allocation even if total free is large.
        if unsafe {sys::heap_caps_get_largest_free_block(CAPS)} < RING_BYTES {return Err(MemoryError::InsufficientPsram)}
        let ptr=NonNull::new(unsafe {sys::heap_caps_malloc(RING_BYTES,CAPS)}.cast::<u8>()).ok_or(MemoryError::AllocationFailed)?;
        // SAFETY: allocation contains exactly RING_BYTES writable bytes.
        unsafe {core::ptr::write_bytes(ptr.as_ptr(),0,RING_BYTES)};
        Ok(Self{ptr})
    }
    fn bytes(&mut self)->&mut [u8] {
        // SAFETY: unique owner, valid initialized allocation, borrow ties lifetime.
        unsafe {core::slice::from_raw_parts_mut(self.ptr.as_ptr(),RING_BYTES)}
    }
}
impl Drop for Psram {fn drop(&mut self){unsafe {sys::heap_caps_free(self.ptr.as_ptr().cast())}}}
/// Keep the backing buffer in scope until all scoped workers have joined.
/// Never detach a worker or force-delete it while it borrows the allocation.
pub fn with_psram<R>(f:impl FnOnce(&mut [u8])->R)->Result<R,MemoryError> {
    let mut memory=Psram::allocate()?; Ok(f(memory.bytes()))
}
/// Adapter only; caller supplies a file opened with create_new and verified
/// recording path. No deletion, marker removal, or mount occurs here.
pub struct FatWavFile(pub std::fs::File);
impl eardrop_firmware_core::wav_writer::File for FatWavFile {
    type Error=io::Error;
    fn write_all(&mut self,data:&[u8])->io::Result<()>{self.0.write_all(data)}
    fn seek(&mut self,offset:u64)->io::Result<()>{
        use std::io::Seek;
        self.0.seek(io::SeekFrom::Start(offset)).map(|_|())
    }
    fn sync(&mut self)->io::Result<()>{self.0.flush()?;self.0.sync_all()}
}
#[path = "recording_workers.rs"]
pub mod workers;

#[path = "capture.rs"]
mod capture;

#[derive(Debug)]
pub enum RecordError {
    Memory(MemoryError),
    InsufficientStorage,
    Storage(crate::storage::StorageError),
    Device(EspError),
    File(io::Error),
}

/// The caller has initialized the codec and the recording directory. Keep the
/// SD mount and I2S borrowed until capture stops and the WAV header is synced.
pub fn record_wav(
    i2s: &mut I2sDriver<'_,I2sBiDir>,
    sd: &mut crate::storage::Storage,
    name: &str,
    rate: u32,
    agc_enabled: bool,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<(capture::Info, f64), RecordError> {
    use esp_idf_svc::hal::delay::TickType;
    let free = sd.free_bytes().map_err(RecordError::Storage)?;
    let budget = capture::pcm_budget(free).ok_or(RecordError::InsufficientStorage)?;
    with_psram(|memory| {
        let file = sd.create_recording(name).map_err(RecordError::Storage)?;
        i2s.rx_enable().map_err(RecordError::Device)?;
        let deadline = TickType::new_millis(100).ticks();
        let mut agc = crate::agc::Agc::default();
        let recording = capture::record(memory, FatWavFile(file), rate, budget, stop, |bytes| {
            match i2s.read(bytes, deadline) {
                Err(err) if err.code() == sys::ESP_ERR_TIMEOUT => Err(io::ErrorKind::TimedOut.into()),
                Ok(size) if agc_enabled && size <= bytes.len() && size % 2 == 0 => {
                    agc.apply(&mut bytes[..size], rate);
                    Ok(size)
                }
                other => other.map_err(io::Error::other),
            }
        });
        let disable = i2s.rx_disable();
        let info = recording.map_err(RecordError::File)?;
        disable.map_err(RecordError::Device)?;
        Ok((info, agc.mean()))
    }).map_err(RecordError::Memory)?
}
