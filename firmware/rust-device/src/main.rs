//! Build-only ESP-IDF scaffold. This is not recorder firmware.
mod audio;
mod agc;
#[cfg(feature = "recording-experiment")]
mod board_status;
#[cfg(feature = "recording-experiment")]
mod device_setup;
#[cfg(feature = "recording-experiment")]
mod sd_catalog;
#[cfg(feature = "recording-experiment")]
mod phone_setup;
#[cfg(feature = "recording-experiment")]
mod portal_dns;
mod buttons;
mod display;
mod pinned_tls;
mod power;
#[cfg(feature = "recording-experiment")]
mod recorder_experiment;
mod recording_scaffold;
mod storage;
mod tls_transport;
mod upload_http;

#[cfg(feature = "recording-experiment")]
mod panel_status;
mod queue;
#[cfg(feature = "recording-experiment")]
mod runtime;
#[cfg(feature = "recording-experiment")]
mod runtime_config;

esp_idf_svc::sys::esp_app_desc!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    esp_idf_svc::sys::link_patches();
    eardrop_firmware_core::power_hold::assert_power_hold(&mut power::Gpio17Hold)?;
    let peripherals = esp_idf_svc::hal::peripherals::Peripherals::take()?;
    #[cfg(feature = "recording-experiment")]
    return runtime::run(peripherals);
    #[cfg(not(feature = "recording-experiment"))]
    {
        let buttons = buttons::Buttons::new(peripherals.pins.gpio0, peripherals.pins.gpio18)?;
        let (boot, pwr) = buttons.pressed();
        println!("Eardrop Rust GPIO build experiment: boot={boot}, pwr={pwr}");
        Ok(())
    }
}
