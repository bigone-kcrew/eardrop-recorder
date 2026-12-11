//! Compile-only recording building blocks. Not invoked by device main.
//! Not a complete recorder: caller must coordinate ownership, cancellation,
//! WAV headers, task completion, SD errors, and PSRAM/I2S hardware validation.
#![allow(dead_code)]
use core::ptr::NonNull;
use eardrop_firmware_core::audio_ring::{Producer,Consumer};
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
/// A single I2S read; the caller owns and powers I2S and supplies stack-safe scratch.
/// Audio is PCM16: an odd byte count must fail rather than silently misalign.
pub fn capture_once(i2s:&mut I2sDriver<'_,I2sBiDir>,producer:&mut Producer<'_,'_>,scratch:&mut [u8],timeout:u32)->Result<(),CaptureError> {
    let n=i2s.read(scratch,timeout).map_err(CaptureError::I2s)?;
    if n%2!=0 {return Err(CaptureError::Unaligned)}
    producer.push(&scratch[..n]); Ok(())
}
#[derive(Debug)] pub enum CaptureError { I2s(EspError),Unaligned }
/// The reader task must explicitly call this BEFORE FreeRTOS task deletion.
pub fn close_reader(producer:Producer<'_,'_>)->u64 {
    let dropped=producer.dropped_bytes(); drop(producer); dropped
}
/// Pop first; disk writes occur after ring memory access has finished.
pub fn write_once(consumer:&mut Consumer<'_,'_>,file:&mut impl Write,scratch:&mut [u8])->io::Result<usize> {
    let n=consumer.pop(scratch);if n>0 {file.write_all(&scratch[..n])?} Ok(n)
}
/// Call only after producer dropped and all queued audio was written.
pub fn finish_writer(consumer:&Consumer<'_,'_>,file:&mut impl Write)->io::Result<bool> {
    if !consumer.is_drained(){return Ok(false)} file.flush()?;Ok(true)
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
/// A scoped worker failure requests cancellation of the other worker. Both
/// functions MUST poll cancellation and use bounded I/O; scope waits for both.
/// Never call FreeRTOS force-delete: borrowed buffers remain live until join.
#[derive(Debug)] pub enum WorkerError<E>{Io(E),Panic}
pub fn scoped_workers<E:Send>(
    reader:impl FnOnce(&core::sync::atomic::AtomicBool)->Result<(),E>+Send,
    writer:impl FnOnce(&core::sync::atomic::AtomicBool)->Result<(),E>+Send,
)->Result<(),WorkerError<E>> {
    use core::sync::atomic::{AtomicBool,Ordering};
    struct CancelOnFailure<'a> { cancel:&'a AtomicBool, success:bool }
    impl Drop for CancelOnFailure<'_> {fn drop(&mut self){if !self.success{self.cancel.store(true,Ordering::Release)}}}
    let cancel=AtomicBool::new(false);
    std::thread::scope(|s| {
        let r=s.spawn(||{let mut guard=CancelOnFailure{cancel:&cancel,success:false};let result=reader(&cancel);guard.success=result.is_ok();result});
        let w=s.spawn(||{let mut guard=CancelOnFailure{cancel:&cancel,success:false};let result=writer(&cancel);guard.success=result.is_ok();result});
        let a=r.join();if a.is_err(){cancel.store(true,Ordering::Release)}
        let b=w.join();
        match (a,b) {(Err(_),_)|(_,Err(_))=>Err(WorkerError::Panic),
          (Ok(Err(e)),_)|(_,Ok(Err(e)))=>Err(WorkerError::Io(e)),_=>Ok(())}
    })
}
