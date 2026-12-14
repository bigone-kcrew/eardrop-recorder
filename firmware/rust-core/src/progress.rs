//! Transfer progress calculations, matching the original firmware.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadProgress {
    pub pct: i32,
    pub rate_bps: u32,
    pub eta_sec: i32,
}

pub fn upload_progress(done: u64, total: u64, elapsed_ms: u32) -> UploadProgress {
    let mut result = UploadProgress { pct: 0, rate_bps: 0, eta_sec: -1 };
    if total > 0 {
        result.pct = if done >= total { 100 } else { (done.wrapping_mul(100) / total) as i32 };
    }
    if elapsed_ms > 0 && done > 0 {
        result.rate_bps = (done.wrapping_mul(1000) / u64::from(elapsed_ms)) as u32;
        if total <= done {
            result.eta_sec = 0;
        } else if result.rate_bps > 0 {
            result.eta_sec = ((total - done) / u64::from(result.rate_bps)) as i32;
        }
    } else if total > 0 && done >= total {
        result.eta_sec = 0;
    }
    result
}
