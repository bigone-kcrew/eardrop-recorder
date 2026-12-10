use eardrop_firmware_core::progress::{upload_progress, UploadProgress};

#[test]
fn existing_progress_examples() {
    assert_eq!(upload_progress(1000, 4000, 10000), UploadProgress { pct: 25, rate_bps: 100, eta_sec: 30 });
    assert_eq!(upload_progress(0, 4000, 0), UploadProgress { pct: 0, rate_bps: 0, eta_sec: -1 });
    assert_eq!(upload_progress(4000, 4000, 5000), UploadProgress { pct: 100, rate_bps: 800, eta_sec: 0 });
    assert_eq!(upload_progress(10, 0, 1000), UploadProgress { pct: 0, rate_bps: 10, eta_sec: 0 });
}

#[test]
fn missing_elapsed_and_completed_known_length() {
    assert_eq!(upload_progress(500, 1000, 0), UploadProgress { pct: 50, rate_bps: 0, eta_sec: -1 });
    assert_eq!(upload_progress(1000, 1000, 0), UploadProgress { pct: 100, rate_bps: 0, eta_sec: 0 });
    assert_eq!(upload_progress(1500, 1000, 0), UploadProgress { pct: 100, rate_bps: 0, eta_sec: 0 });
    assert_eq!(upload_progress(0, 0, 0), UploadProgress { pct: 0, rate_bps: 0, eta_sec: -1 });
}
