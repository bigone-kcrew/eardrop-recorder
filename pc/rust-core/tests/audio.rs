use eardrop_compat::audio::{decode_file, decode_file_bounded, DecodeLimits};
use std::{f32::consts::PI, fs, path::Path, sync::atomic::AtomicBool};
use tempfile::tempdir;

fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(channels.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * channels as u32 * 2).to_le_bytes());
    b.extend((channels * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for s in samples {
        b.extend(s.to_le_bytes());
    }
    b
}
fn write(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
}
#[test]
fn bounded_decode_respects_output_limit_and_cancellation_without_changes() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("audio.wav");
    let data = wav(48000, 1, &[1, 2, 3, 4, 5, 6]);
    write(&path, &data);
    let limits = DecodeLimits {
        file_bytes: 100,
        source_frames: 6,
        output_frames: 2,
    };
    let cancel = AtomicBool::new(false);
    assert_eq!(
        decode_file_bounded(&path, limits, &cancel)
            .unwrap()
            .samples
            .len(),
        2
    );
    assert!(decode_file_bounded(
        &path,
        DecodeLimits {
            output_frames: 1,
            ..limits
        },
        &cancel
    )
    .is_err());
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(decode_file_bounded(&path, limits, &cancel).is_err());
    assert_eq!(fs::read(&path).unwrap(), data);
}

#[test]
fn bounded_decode_checks_file_and_restored_device_data() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("interrupted.wav");
    let mut data = wav(16000, 1, &[1, 2, 3, 4]);
    data[4..8].copy_from_slice(&36u32.to_le_bytes());
    data[40..44].copy_from_slice(&0u32.to_le_bytes());
    write(&path, &data);
    let limits = DecodeLimits {
        file_bytes: data.len() as u64,
        source_frames: 4,
        output_frames: 4,
    };
    let cancel = AtomicBool::new(false);
    assert_eq!(
        decode_file_bounded(&path, limits, &cancel)
            .unwrap()
            .samples
            .len(),
        4
    );
    assert!(decode_file_bounded(
        &path,
        DecodeLimits {
            file_bytes: limits.file_bytes - 1,
            ..limits
        },
        &cancel
    )
    .is_err());
    assert!(decode_file_bounded(
        &path,
        DecodeLimits {
            source_frames: 3,
            ..limits
        },
        &cancel
    )
    .is_err());
    assert_eq!(fs::read(&path).unwrap(), data);
}
#[test]
fn wav_16khz_mono_and_stereo_normalize_samples() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("audio.wav");
    write(&p, &wav(16000, 1, &[-32768, 0, 16384, 32767]));
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.sample_rate, 16000);
    assert_eq!(audio.samples.len(), 4);
    assert!((audio.samples[0] + 1.).abs() < 1e-6);
    assert!((audio.samples[2] - 0.5).abs() < 1e-6);
    write(&p, &wav(16000, 2, &[8192, 8192, -16384, 0]));
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.samples.len(), 2);
    assert!((audio.samples[0] - 0.25).abs() < 1e-6);
    assert!((audio.samples[1] + 0.25).abs() < 1e-6);
}
#[test]
fn resamples_stereo_48khz_and_preserves_timing() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("audio.wav");
    let mut s = Vec::new();
    for i in 0..48000 {
        let x = ((i as f32 * 2. * PI * 440. / 48000.).sin() * 10000.) as i16;
        s.extend([x, x]);
    }
    write(&p, &wav(48000, 2, &s));
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.samples.len(), 16000);
    let correlation = audio
        .samples
        .iter()
        .enumerate()
        .map(|(i, x)| x * (i as f32 * 2. * PI * 440. / 16000.).sin())
        .sum::<f32>()
        / 16000.;
    assert!(correlation > 0.1, "correlation={correlation}");
}
#[test]
fn downsample_filters_high_frequency_aliases() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("audio.wav");
    let s: Vec<i16> = (0..48000)
        .map(|i| ((i as f32 * 2. * PI * 12000. / 48000.).sin() * 25000.) as i16)
        .collect();
    write(&p, &wav(48000, 1, &s));
    let audio = decode_file(&p).unwrap();
    let rms = (audio.samples[512..audio.samples.len() - 512]
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        / (audio.samples.len() - 1024) as f32)
        .sqrt();
    assert!(rms < 0.04, "alias rms={rms}");
}
#[test]
fn synthetic_aac_mp4_decodes_to_16khz() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("synthetic.m4a");
    write(&p, include_bytes!("fixtures/synthetic-sine-aac.m4a"));
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.sample_rate, 16000);
    assert!((14500..=17500).contains(&audio.samples.len()));
    assert!(audio.samples.iter().map(|v| v * v).sum::<f32>() / audio.samples.len() as f32 > 0.0005);
}
#[test]
fn invalid_and_empty_inputs_return_safe_errors() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("secret-name.wav");
    write(&p, b"not audio");
    let error = decode_file(&p).unwrap_err().to_string();
    assert!(!error.contains("secret-name"));
    write(&p, &wav(16000, 1, &[]));
    assert!(decode_file(&p).is_err());
    assert!(decode_file(&dir.path().join("missing.wav")).is_err());
}

#[test]
fn short_and_non_integer_rate_inputs_keep_expected_duration() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("audio.wav");
    write(&p, &wav(44100, 1, &[16384]));
    assert_eq!(decode_file(&p).unwrap().samples.len(), 1);
    write(&p, &wav(44100, 1, &vec![1024; 44101]));
    assert_eq!(decode_file(&p).unwrap().samples.len(), 16001);
}

#[test]
fn zero_length_device_wav_header_keeps_recorded_pcm() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("unfinished.wav");
    let mut content = wav(16000, 1, &[8192, -8192, 16384]);
    content[4..8].copy_from_slice(&36u32.to_le_bytes());
    content[40..44].copy_from_slice(&0u32.to_le_bytes());
    write(&p, &content);
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.samples.len(), 3);
    assert!((audio.samples[0] - 0.25).abs() < 1e-6);
    assert_eq!(fs::read(&p).unwrap(), content);
}

#[test]
fn rejects_impractical_sample_rate_without_large_allocation() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("bad-rate.wav");
    write(&p, &wav(1, 1, &[123]));
    assert!(decode_file(&p).is_err());
}

#[test]
fn recorder_wav_with_overstated_length_recovers_complete_samples_without_writing() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("interrupted.wav");
    let mut content = wav(16000, 1, &[8192, -8192, 16384]);
    content[4..8].copy_from_slice(&236u32.to_le_bytes());
    content[40..44].copy_from_slice(&200u32.to_le_bytes());
    write(&p, &content);
    let audio = decode_file(&p).unwrap();
    assert_eq!(audio.samples.len(), 3);
    assert_eq!(fs::read(&p).unwrap(), content);
}

#[test]
fn resampling_compensates_filter_delay_for_timestamps() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("impulse.wav");
    let mut samples = vec![0i16; 48000];
    samples[24000] = 30000;
    write(&p, &wav(48000, 1, &samples));
    let audio = decode_file(&p).unwrap();
    let peak = audio
        .samples
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.abs().partial_cmp(&b.abs()).unwrap())
        .unwrap()
        .0;
    assert!(
        (7999..=8001).contains(&peak),
        "unexpected peak position {peak}"
    );
}
