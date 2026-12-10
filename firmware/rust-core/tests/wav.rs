use eardrop_firmware_core::{wav_header, wav_recover, WavInfo};

#[test]
fn header_matches_little_endian_pcm_bytes() {
    let header = wav_header(16000, 3200);
    assert_eq!(header, [
        b'R', b'I', b'F', b'F', 0xa4, 0x0c, 0, 0,
        b'W', b'A', b'V', b'E', b'f', b'm', b't', b' ', 16, 0, 0, 0,
        1, 0, 1, 0, 0x80, 0x3e, 0, 0, 0x00, 0x7d, 0, 0,
        2, 0, 16, 0, b'd', b'a', b't', b'a', 0x80, 0x0c, 0, 0,
    ]);
}

#[test]
fn recovery_obeys_file_length_claim_and_sample_alignment() {
    let zero = wav_header(16000, 0);
    assert_eq!(wav_recover(&zero, 44 + 64001), WavInfo { ok: true, sample_rate: 16000, data_bytes: 64000 });
    let too_large = wav_header(48000, 1_000_000);
    assert_eq!(wav_recover(&too_large, 44 + 64000), WavInfo { ok: true, sample_rate: 48000, data_bytes: 64000 });
    assert_eq!(wav_recover(&wav_header(16000, 3200), 44 + 4000).data_bytes, 3200);
    assert_eq!(wav_recover(&wav_header(16000, 3201), 44 + 3201).data_bytes, 3200);
}

#[test]
fn rejects_short_file_and_wrong_signatures() {
    let header = wav_header(16000, 0);
    assert!(!wav_recover(&header, 43).ok);
    for offset in [0, 8, 12, 36] {
        let mut broken = header;
        broken[offset] ^= 1;
        assert!(!wav_recover(&broken, 44).ok);
    }
}

#[test]
fn integer_overflow_matches_existing_unsigned_logic() {
    let header = wav_header(u32::MAX, u32::MAX);
    assert_eq!(&header[4..8], &35u32.to_le_bytes());
    assert_eq!(&header[28..32], &(u32::MAX - 1).to_le_bytes());
    assert_eq!(wav_recover(&wav_header(16000, 0), 44 + u32::MAX as u64 + 1).data_bytes, 0);
}
