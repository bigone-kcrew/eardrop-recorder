//! Host-testable firmware core. Not yet connected to the device firmware.
#![no_std]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button { Boot, Pwr }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture { None, Short, Long }

#[derive(Default)]
pub struct GestureDetector {
    down: bool,
    released: bool,
    down_at: u32,
}

impl GestureDetector {
    pub fn update(&mut self, now_ms: u32, pressed: bool) -> Gesture {
        self.released = false;
        if pressed {
            if !self.down {
                self.down = true;
                self.down_at = now_ms;
            }
            return Gesture::None;
        }
        if !self.down { return Gesture::None; }
        self.down = false;
        self.released = true;
        let held = now_ms.wrapping_sub(self.down_at);
        match held {
            30..=999 => Gesture::Short,
            1500.. => Gesture::Long,
            _ => Gesture::None,
        }
    }

    pub fn just_released(&self) -> bool { self.released }
}

#[derive(Default)]
pub struct ComboHold {
    active: bool,
    fired: bool,
    since: u32,
}

impl ComboHold {
    pub fn update(&mut self, now_ms: u32, boot: bool, pwr: bool) -> bool {
        self.update_with_hold(now_ms, boot, pwr, 3000)
    }

    pub fn update_with_hold(&mut self, now_ms: u32, boot: bool, pwr: bool, hold_ms: u32) -> bool {
        if !(boot && pwr) {
            self.active = false;
            self.fired = false;
            return false;
        }
        if !self.active {
            self.active = true;
            self.since = now_ms;
        }
        if !self.fired && now_ms.wrapping_sub(self.since) >= hold_ms {
            self.fired = true;
            return true;
        }
        false
    }
}

#[derive(Default)]
pub struct ButtonPair {
    boot: GestureDetector,
    pwr: GestureDetector,
    boot_taint: bool,
    pwr_taint: bool,
}

impl ButtonPair {
    pub fn update(&mut self, now_ms: u32, boot_down: bool, pwr_down: bool) -> Option<(Button, Gesture)> {
        if boot_down && pwr_down {
            self.boot_taint = true;
            self.pwr_taint = true;
        }
        let boot = self.boot.update(now_ms, boot_down);
        let mut result = None;
        if self.boot.just_released() {
            if !self.boot_taint && boot != Gesture::None { result = Some((Button::Boot, boot)); }
            self.boot_taint = false;
        }
        let pwr = self.pwr.update(now_ms, pwr_down);
        if self.pwr.just_released() {
            if !self.pwr_taint && pwr != Gesture::None && result.is_none() {
                result = Some((Button::Pwr, pwr));
            }
            self.pwr_taint = false;
        }
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinFailure {
    None,
    Invalid,
    MissingCertificate,
    Mismatch,
}

/// Accept exactly 64 ASCII hex digits, with optional spaces and colons.
pub fn pin_normalize(pin: &str) -> Option<[u8; 64]> {
    let mut result = [0; 64];
    let mut count = 0;
    for byte in pin.bytes() {
        let digit = match byte {
            b' ' | b':' => continue,
            b'A'..=b'F' => byte + (b'a' - b'A'),
            b'0'..=b'9' | b'a'..=b'f' => byte,
            _ => return None,
        };
        if count == result.len() {
            return None;
        }
        result[count] = digit;
        count += 1;
    }
    if count == result.len() { Some(result) } else { None }
}

/// Match current firmware semantics: empty expected pin selects CA verification.
pub fn pin_check(expected: &str, computed_hex: &str) -> PinFailure {
    if expected.is_empty() { return PinFailure::None; }
    let expected = match pin_normalize(expected) {
        Some(pin) => pin,
        None => return PinFailure::Invalid,
    };
    let computed = computed_hex.as_bytes();
    if computed.len() != 64 { return PinFailure::MissingCertificate; }
    // Inspect all 64 bytes, matching the existing firmware's comparison.
    let mut diff = 0u8;
    for (left, right) in expected.iter().zip(computed.iter()) {
        diff |= left ^ right;
    }
    if diff == 0 { PinFailure::None } else { PinFailure::Mismatch }
}

pub fn pin_failure_text(failure: PinFailure) -> &'static str {
    match failure {
        PinFailure::None => "",
        PinFailure::Invalid => "인증서 지문 설정 오류",
        PinFailure::MissingCertificate => "인증서 확인 실패",
        PinFailure::Mismatch => "인증서 지문 불일치",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavInfo {
    pub ok: bool,
    pub sample_rate: u32,
    pub data_bytes: u32,
}

/// Create the device's 44-byte, 16-bit mono PCM WAV header.
pub fn wav_header(sample_rate: u32, data_bytes: u32) -> [u8; 44] {
    let mut out = [0u8; 44];
    out[..4].copy_from_slice(b"RIFF");
    out[4..8].copy_from_slice(&data_bytes.wrapping_add(36).to_le_bytes());
    out[8..16].copy_from_slice(b"WAVEfmt ");
    out[16..20].copy_from_slice(&16u32.to_le_bytes());
    out[20..22].copy_from_slice(&1u16.to_le_bytes());
    out[22..24].copy_from_slice(&1u16.to_le_bytes());
    out[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    out[28..32].copy_from_slice(&sample_rate.wrapping_mul(2).to_le_bytes());
    out[32..34].copy_from_slice(&2u16.to_le_bytes());
    out[34..36].copy_from_slice(&16u16.to_le_bytes());
    out[36..40].copy_from_slice(b"data");
    out[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    out
}

/// Recover the data length using the existing firmware's file-size rules.
pub fn wav_recover(hdr: &[u8; 44], file_bytes: u64) -> WavInfo {
    let invalid = WavInfo { ok: false, sample_rate: 0, data_bytes: 0 };
    if file_bytes < 44 || &hdr[..4] != b"RIFF" || &hdr[8..16] != b"WAVEfmt " || &hdr[36..40] != b"data" {
        return invalid;
    }
    let claimed = u32::from_le_bytes([hdr[40], hdr[41], hdr[42], hdr[43]]) as u64;
    let available = file_bytes - 44;
    let size = if claimed == 0 || claimed > available { available } else { claimed };
    WavInfo {
        ok: true,
        sample_rate: u32::from_le_bytes([hdr[24], hdr[25], hdr[26], hdr[27]]),
        data_bytes: (size & !1) as u32,
    }
}

pub mod ui_state;

pub mod upload_plan;

pub mod progress;

pub mod power_hold;

pub mod audio_config;

pub mod es8311;

pub mod storage_name;

pub mod screen;

pub mod qr;

pub mod epaper;

pub mod recording;

pub mod upload_session;

pub mod upload_json;

pub mod pinned_tls;

pub mod recording_lifecycle;

pub mod recording_ownership;

pub mod audio_ring;

pub mod wav_writer;
