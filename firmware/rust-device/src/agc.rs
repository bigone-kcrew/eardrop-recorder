//! Legacy block RMS automatic gain control for little-endian PCM16.
pub struct Agc {
    gain: f32,
    sum: f64,
    blocks: u64,
}

impl Default for Agc {
    fn default() -> Self { Self { gain: 1.0, sum: 0.0, blocks: 0 } }
}

impl Agc {
    pub fn apply(&mut self, pcm: &mut [u8], sample_rate: u32) {
        let samples = pcm.len() / 2;
        if samples == 0 || sample_rate == 0 { return; }
        let mut power = 0f64;
        let mut peak = 0f32;
        for bytes in pcm.chunks_exact(2) {
            let sample = f32::from(i16::from_le_bytes([bytes[0], bytes[1]]));
            power += f64::from(sample) * f64::from(sample);
            peak = peak.max(sample.abs());
        }
        let rms = (power / samples as f64).sqrt() as f32;
        let mut next = self.gain;
        if rms >= 58.0 {
            let target = (3277.0 / rms).clamp(1.0, 10.0);
            let rise = 10f32.powf(0.25 * samples as f32 / sample_rate as f32);
            next = target.min(self.gain * rise);
        }
        let limit = if peak == 0.0 { 10.0 } else { (29205.0 / peak).max(1.0) };
        let start = self.gain.min(limit);
        next = next.min(limit);
        let step = (next - start) / samples as f32;
        for (index, bytes) in pcm.chunks_exact_mut(2).enumerate() {
            let sample = i16::from_le_bytes([bytes[0], bytes[1]]);
            let output = (f32::from(sample) * (start + step * (index + 1) as f32)).round() as i16;
            bytes.copy_from_slice(&output.to_le_bytes());
        }
        self.gain = next;
        self.sum += f64::from(next);
        self.blocks += 1;
    }

    pub fn mean(&self) -> f64 {
        if self.blocks == 0 { 1.0 } else { self.sum / self.blocks as f64 }
    }
}
