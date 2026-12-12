//! The caller supplies a bounded microphone read, a fresh WAV file, and a
//! backing buffer which outlives both workers. A zero read ends capture.
use super::workers;
use eardrop_firmware_core::{
    audio_ring::Ring,
    wav_writer::{File, Writer},
};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Info {
    pub bytes: u32,
    pub dropped_bytes: u64,
}

pub fn record<F>(
    memory: &mut [u8],
    file: F,
    rate: u32,
    stop: &AtomicBool,
    mut read_pcm: impl FnMut(&mut [u8]) -> io::Result<usize> + Send,
) -> io::Result<Info>
where
    F: File<Error = io::Error> + Send,
{
    let mut ring = Ring::new(memory).ok_or_else(|| io::Error::other("invalid recording buffer"))?;
    let (mut producer, mut consumer) = ring
        .split()
        .ok_or_else(|| io::Error::other("recording buffer in use"))?;
    let mut writer = Writer::new(file, rate).map_err(wav_error)?;
    let mut dropped_bytes = 0;
    let dropped = &mut dropped_bytes;

    // Move producer into the reader so it closes the ring on *every* exit.
    workers::scoped_workers(
        move |cancel| {
            let mut block = vec![0; 1024];
            while !stop.load(Ordering::Acquire) && !cancel.load(Ordering::Acquire) {
                let n = match read_pcm(&mut block) {
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => continue,
                    result => result?,
                };
                if n == 0 {
                    break;
                }
                if n > block.len() || n % 2 != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid PCM16 block",
                    ));
                }
                producer.push(&block[..n]);
            }
            *dropped = producer.dropped_bytes();
            Ok(())
        },
        |cancel| {
            let mut block = vec![0; 16 * 1024];
            let mut filled = 0;
            let mut checkpoint = Instant::now();
            loop {
                if cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                filled += consumer.pop(&mut block[filled..]);
                let drained = consumer.is_drained();
                let sync_due = checkpoint.elapsed() >= Duration::from_secs(10);
                if filled > 0 && (filled == block.len() || drained || sync_due) {
                    writer.write(&block[..filled]).map_err(wav_error)?;
                    filled = 0;
                }
                if sync_due {
                    writer.checkpoint().map_err(wav_error)?;
                    checkpoint = Instant::now();
                }
                if drained {
                    return Ok(());
                }
                if filled < block.len() {
                    thread::sleep(Duration::from_millis(1));
                }
            }
        },
    )
    .map_err(|err| match err {
        workers::WorkerError::Io(e) | workers::WorkerError::Spawn(e) => e,
        workers::WorkerError::Panic => io::Error::other("recording worker panicked"),
    })?;
    // Only commit header and sync after both workers have joined successfully.
    let bytes = writer.finish().map_err(wav_error)?;
    Ok(Info {
        bytes,
        dropped_bytes,
    })
}

fn wav_error(error: eardrop_firmware_core::wav_writer::Error<io::Error>) -> io::Error {
    match error {
        eardrop_firmware_core::wav_writer::Error::Io(e) => e,
        other => io::Error::other(format!("WAV writer: {other:?}")),
    }
}
