//! Waveshare panel adapter owned by the recording experiment display worker.
//! Pin/protocol derived from vendor/DEV_Config.cpp and EPD_1in54g.cpp;
//! see WAVESHARE-LICENSE.txt. The hardware has not been tested.
#![allow(dead_code)]
use eardrop_firmware_core::epaper::Io;
use esp_idf_svc::{hal::delay::FreeRtos, sys::{self, esp, EspError}};

const POWER: sys::gpio_num_t = 6;
const BUSY: sys::gpio_num_t = 8;
const RESET: sys::gpio_num_t = 9;
const DC: sys::gpio_num_t = 10;
const CS: sys::gpio_num_t = 11;
const CLOCK: sys::gpio_num_t = 12;
const MOSI: sys::gpio_num_t = 13;

pub struct Panel;
impl Panel {
    /// Caller must exclusively own these pins. This does not power on the panel.
    pub fn new() -> Result<Self, EspError> {
        for pin in [POWER, RESET, DC, CS, CLOCK, MOSI] {
            // SAFETY: constants name the panel GPIOs on the supported board.
            esp!(unsafe { sys::gpio_set_direction(pin, sys::gpio_mode_t_GPIO_MODE_OUTPUT) })?;
        }
        esp!(unsafe { sys::gpio_set_direction(BUSY, sys::gpio_mode_t_GPIO_MODE_INPUT) })?;
        Self::set(CS, true)?; Self::set(CLOCK, false)?;
        Self::set(POWER, true)?;
        Ok(Self)
    }
    fn set(pin: sys::gpio_num_t, high: bool) -> Result<(), EspError> {
        // SAFETY: only fixed panel GPIOs are passed by this module.
        esp!(unsafe { sys::gpio_set_level(pin, u32::from(high)) })
    }
    fn byte(&mut self, dc: bool, mut value: u8) -> Result<(), EspError> {
        Self::set(DC, dc)?; Self::set(CS, false)?;
        for _ in 0..8 {
            Self::set(MOSI, value & 0x80 != 0)?; value <<= 1;
            Self::set(CLOCK, true)?; Self::set(CLOCK, false)?;
        }
        Self::set(CS, true)
    }
}
impl Io for Panel {
    type Error = EspError;
    fn power_on(&mut self) -> Result<(), EspError> {
        Self::set(POWER, false)?; FreeRtos::delay_ms(50); Ok(())
    }
    fn power_off(&mut self) -> Result<(), EspError> {
        FreeRtos::delay_ms(2000); Self::set(POWER, true)
    }
    fn reset(&mut self) -> Result<(), EspError> {
        Self::set(RESET,true)?; FreeRtos::delay_ms(200);
        Self::set(RESET,false)?; FreeRtos::delay_ms(2);
        Self::set(RESET,true)?; FreeRtos::delay_ms(200); Ok(())
    }
    fn command(&mut self, byte:u8) -> Result<(),EspError> { self.byte(false,byte) }
    fn data(&mut self, byte:u8) -> Result<(),EspError> { self.byte(true,byte) }
    fn ready(&mut self) -> Result<bool,EspError> {
        // SAFETY: BUSY is configured as the panel input above.
        Ok(unsafe { sys::gpio_get_level(BUSY) } != 0)
    }
    fn delay_ms(&mut self, ms:u32) { FreeRtos::delay_ms(ms); }
}
#[cfg(feature = "recording-experiment")]
pub fn run(screens:&crate::panel_status::Screens, dual:bool, sample_rate:u32, shutdown:&std::sync::atomic::AtomicBool) {
    use eardrop_firmware_core::{epaper,screen::Frame4};
    use std::{sync::atomic::Ordering,time::{Duration,Instant}};
    let Ok(mut frame)=Frame4::try_new() else {return};
    let Ok(mut panel)=Panel::new() else {return};
    let mut shown=None;
    let mut ready=Instant::now();
    while !shutdown.load(Ordering::Acquire) {
        if Instant::now()>=ready {
            if let Some(view)=screens.changed(shown.as_ref()) {
                crate::panel_status::render(&mut frame,&view,dual,sample_rate);
                // Existing vendor sequence sleeps the controller and releases
                // panel power after every completed or failed refresh.
                if epaper::refresh(&mut panel,frame.data(),false).is_err(){
                    println!("Panel refresh failed");
                    return;
                }
                screens.acknowledge(&view);
                shown=Some(view);
                ready=Instant::now()+Duration::from_secs(3);
            }
        }
        FreeRtos::delay_ms(100);
    }
}
