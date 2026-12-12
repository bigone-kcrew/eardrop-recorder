// Exercise the same scoped worker implementation as the ESP-IDF scaffold.
#[path = "../../rust-device/src/recording_workers.rs"]
mod workers;

use eardrop_firmware_core::{wav_header, wav_writer};
use std::io::{self, Cursor, Seek, Write};
use std::sync::atomic::AtomicBool;

#[path = "../../rust-device/src/capture.rs"]
mod capture;

#[derive(Default)]
struct File(Cursor<Vec<u8>>);
impl wav_writer::File for &mut File {
    type Error = io::Error;
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }
    fn seek(&mut self, offset: u64) -> io::Result<()> {
        self.0.seek(io::SeekFrom::Start(offset)).map(|_| ())
    }
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn source_eof_drains_final_pcm_before_committing_header() {
    let mut out = File::default();
    let mut calls = 0;
    let info = capture::record(
        &mut [0; 32],
        &mut out,
        16_000,
        &AtomicBool::new(false),
        |block| {
            calls += 1;
            if calls == 3 {
                return Ok(0);
            }
            block[..4].fill(calls);
            Ok(4)
        },
    )
    .unwrap();
    let mut expected = wav_header(16_000, 8).to_vec();
    expected.extend([1, 1, 1, 1, 2, 2, 2, 2]);
    assert_eq!(out.0.into_inner(), expected);
    assert_eq!((info.bytes, info.dropped_bytes), (8, 0));
}

#[test]
fn failed_capture_preserves_recoverable_placeholder() {
    let mut out = File::default();
    assert!(capture::record(
        &mut [0; 32],
        &mut out,
        16_000,
        &AtomicBool::new(false),
        |_| Err(io::Error::other("synthetic microphone error"))
    )
    .is_err());
    assert_eq!(out.0.into_inner(), wav_header(16_000, 0));
}
