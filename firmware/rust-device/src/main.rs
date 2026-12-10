//! Build-only ESP-IDF scaffold. This is not recorder firmware.
fn main() {
    esp_idf_svc::sys::link_patches();
    let header = eardrop_firmware_core::wav_header(16_000, 0);
    let info = eardrop_firmware_core::wav_recover(&header, 44);
    println!("Eardrop Rust scaffold: WAV header valid = {}", info.ok);
}
