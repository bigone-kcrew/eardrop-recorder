//! Build-only ESP-IDF scaffold. This is not recorder firmware.
mod audio;
mod buttons;
mod display;
mod power;
mod recording_scaffold;
#[cfg(feature = "recording-experiment")]
mod recorder_experiment;
mod pinned_tls;
mod storage;
mod tls_transport;
mod upload_http;

fn main() -> Result<(), esp_idf_svc::sys::EspError> {
    esp_idf_svc::sys::link_patches();
    eardrop_firmware_core::power_hold::assert_power_hold(&mut power::Gpio17Hold)?;
    let peripherals = esp_idf_svc::hal::peripherals::Peripherals::take()?;
    let buttons = buttons::Buttons::new(peripherals.pins)?;
    let (boot, pwr) = buttons.pressed();
    println!("Eardrop Rust GPIO build experiment: boot={boot}, pwr={pwr}");
    Ok(())
}
