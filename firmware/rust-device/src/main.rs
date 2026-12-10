//! Build-only ESP-IDF scaffold. This is not recorder firmware.
mod buttons;

fn main() -> Result<(), esp_idf_svc::sys::EspError> {
    esp_idf_svc::sys::link_patches();
    let peripherals = esp_idf_svc::hal::peripherals::Peripherals::take()?;
    let buttons = buttons::Buttons::new(peripherals.pins)?;
    let (boot, pwr) = buttons.pressed();
    println!("Eardrop Rust GPIO build experiment: boot={boot}, pwr={pwr}");
    Ok(())
}
