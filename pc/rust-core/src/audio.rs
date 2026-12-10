//! Experimental WAV/PCM and M4A/AAC-LC decoding for local synthetic tests.
//! Not connected to STT. The returned mono buffer is kept in memory.
use rubato::{FftFixedInOut, Resampler};
use std::{
    fmt,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SymphoniaError,
    formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

pub const TARGET_RATE: u32 = 16_000;
#[derive(Debug)]
pub struct Audio {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct AudioError(&'static str);
impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for AudioError {}

/// Decode one file as mono floating point PCM at 16 kHz. Paths are never included in errors.
/// This prototype supports WAV/PCM and ISO MP4/AAC-LC, with mono or stereo channels.
pub fn decode_file(path: &Path) -> Result<Audio, AudioError> {
    let mut file = File::open(path).map_err(|_| AudioError("오디오 파일을 열지 못했습니다."))?;
    if let Some((samples, rate)) = unfinished_device_wav(&mut file)? {
        return Ok(Audio {
            sample_rate: TARGET_RATE,
            samples: if rate == TARGET_RATE {
                samples
            } else {
                resample(&samples, rate)?
            },
        });
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| AudioError("지원하지 않는 오디오 형식이거나 파일이 손상되었습니다."))?
        .format;
    let track = format
        .default_track()
        .ok_or(AudioError("오디오 트랙을 찾지 못했습니다."))?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| AudioError("지원하지 않는 오디오 코덱입니다."))?;
    let mut mono = Vec::<f32>::new();
    let mut sample_rate = None;
    let mut channel_count = None;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(_) => return Err(AudioError("오디오를 읽는 중 오류가 발생했습니다.")),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder
            .decode(&packet)
            .map_err(|_| AudioError("오디오를 디코딩하지 못했습니다."))?;
        let spec = *audio.spec();
        let channels = spec.channels.count();
        if !(8_000..=192_000).contains(&spec.rate) {
            return Err(AudioError("지원하지 않는 샘플레이트입니다."));
        }
        if channels == 0 || channels > 2 {
            return Err(AudioError("모노 또는 스테레오 오디오만 지원합니다."));
        }
        if let Some(old) = sample_rate {
            if old != spec.rate {
                return Err(AudioError(
                    "재생 중 샘플레이트가 바뀌는 파일은 지원하지 않습니다.",
                ));
            }
        } else {
            sample_rate = Some(spec.rate);
        }
        if let Some(old) = channel_count {
            if old != channels {
                return Err(AudioError(
                    "재생 중 채널 수가 바뀌는 파일은 지원하지 않습니다.",
                ));
            }
        } else {
            channel_count = Some(channels);
        }
        let mut samples = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
        samples.copy_interleaved_ref(audio);
        for frame in samples.samples().chunks_exact(channels) {
            let value = frame.iter().copied().sum::<f32>() / channels as f32;
            if !value.is_finite() {
                return Err(AudioError("오디오 샘플이 올바르지 않습니다."));
            }
            mono.push(value);
        }
    }
    if mono.is_empty() {
        return Err(AudioError("오디오 샘플이 없습니다."));
    }
    let rate = sample_rate.ok_or(AudioError("샘플레이트를 확인하지 못했습니다."))?;
    if rate == 0 {
        return Err(AudioError("샘플레이트가 올바르지 않습니다."));
    }
    let samples = if rate == TARGET_RATE {
        mono
    } else {
        resample(&mono, rate)?
    };
    Ok(Audio {
        sample_rate: TARGET_RATE,
        samples,
    })
}

// The recorder leaves a zero-size canonical PCM header if power is lost while
// recording. Recover its complete 16-bit samples in memory without altering it.
fn unfinished_device_wav(file: &mut File) -> Result<Option<(Vec<f32>, u32)>, AudioError> {
    let mut h = [0u8; 44];
    let read = file.read_exact(&mut h);
    if read.is_err() {
        file.seek(SeekFrom::Start(0))
            .map_err(|_| AudioError("오디오를 읽는 중 오류가 발생했습니다."))?;
        return Ok(None);
    }
    let number = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
    let rate = number(24);
    let is_device = &h[..4] == b"RIFF"
        && number(4) == 36
        && &h[8..16] == b"WAVEfmt "
        && number(16) == 16
        && h[20..24] == [1, 0, 1, 0]
        && [16_000, 32_000, 48_000].contains(&rate)
        && number(28) == rate * 2
        && h[32..36] == [2, 0, 16, 0]
        && &h[36..40] == b"data"
        && number(40) == 0;
    if !is_device
        || file
            .metadata()
            .map_err(|_| AudioError("오디오를 읽는 중 오류가 발생했습니다."))?
            .len()
            <= 44
    {
        file.seek(SeekFrom::Start(0))
            .map_err(|_| AudioError("오디오를 읽는 중 오류가 발생했습니다."))?;
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|_| AudioError("오디오를 읽는 중 오류가 발생했습니다."))?;
    let samples: Vec<f32> = bytes
        .chunks_exact(2)
        .map(|v| i16::from_le_bytes([v[0], v[1]]) as f32 / 32768.0)
        .collect();
    if samples.is_empty() {
        return Err(AudioError("오디오 샘플이 없습니다."));
    }
    Ok(Some((samples, rate)))
}

fn resample(input: &[f32], rate: u32) -> Result<Vec<f32>, AudioError> {
    let target = ((input.len() as u128 * TARGET_RATE as u128 + rate as u128 - 1) / rate as u128)
        .try_into()
        .map_err(|_| AudioError("오디오 길이가 너무 깁니다."))?;
    let mut resampler = FftFixedInOut::<f32>::new(rate as usize, TARGET_RATE as usize, 1024, 1)
        .map_err(|_| AudioError("오디오 샘플레이트를 변환할 수 없습니다."))?;
    let chunk = resampler.input_frames_next();
    let delay = resampler.output_delay();
    let mut converted = Vec::<f32>::new();
    for frame in input.chunks(chunk) {
        let output = if frame.len() == chunk {
            resampler.process(&[frame], None)
        } else {
            resampler.process_partial(Some(&[frame]), None)
        }
        .map_err(|_| AudioError("오디오 샘플레이트 변환에 실패했습니다."))?;
        converted.extend_from_slice(&output[0]);
    }
    let required = delay
        .checked_add(target)
        .ok_or(AudioError("오디오 길이가 너무 깁니다."))?;
    while converted.len() < required {
        let output = resampler
            .process_partial::<&[f32]>(None, None)
            .map_err(|_| AudioError("오디오 샘플레이트 변환에 실패했습니다."))?;
        if output[0].is_empty() {
            return Err(AudioError("오디오 샘플레이트 변환에 실패했습니다."));
        }
        converted.extend_from_slice(&output[0]);
    }
    Ok(converted[delay..required].to_vec())
}
