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
        u64::MAX,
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
        u64::MAX,
        &AtomicBool::new(false),
        |_| Err(io::Error::other("synthetic microphone error"))
    )
    .is_err());
    assert_eq!(out.0.into_inner(), wav_header(16_000, 0));
}

#[test]
fn sd_reserve_blocks_small_cards_and_finalizes_on_a_sample_boundary() {
    const MIB: u64 = 1024 * 1024;
    assert_eq!(capture::pcm_budget(150 * MIB - 1), None);
    assert_eq!(capture::pcm_budget(150 * MIB), Some(130 * MIB - 44));
    let mut out = File::default();
    let info = capture::record(
        &mut [0; 32],
        &mut out,
        16000,
        5,
        &AtomicBool::new(false),
        |block| {
            block[..6].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
            Ok(6)
        },
    )
    .unwrap();
    assert!(info.storage_limit_reached);
    assert_eq!(info.bytes, 4);
    assert_eq!(&out.0.get_ref()[44..], &[1, 2, 3, 4]);
}

#[test]
fn write_failure_after_partial_pcm_preserves_file_for_recovery() {
    struct Full(File);
    impl wav_writer::File for &mut Full {
        type Error = io::Error;
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            if self.0 .0.position() == 44 {
                self.0 .0.write_all(&bytes[..3])?;
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.0 .0.write_all(bytes)
        }
        fn seek(&mut self, n: u64) -> io::Result<()> {
            self.0 .0.seek(io::SeekFrom::Start(n)).map(|_| ())
        }
        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut out = Full(File::default());
    let err = capture::record(
        &mut [0; 32],
        &mut out,
        16000,
        4,
        &AtomicBool::new(false),
        |block| {
            block[..4].fill(3);
            Ok(4)
        },
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::StorageFull);
    let bytes = out.0 .0.into_inner();
    assert_eq!(&bytes[..44], &wav_header(16000, 0));
    let recovered =
        eardrop_firmware_core::wav_recover(bytes[..44].try_into().unwrap(), bytes.len() as u64);
    assert_eq!(recovered.data_bytes, 2);
}
