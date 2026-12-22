//! Opt-in board integration. The default build only samples the buttons.
use crate::{
    audio,
    board_status::{battery_percent, Clock},
    buttons::Buttons,
    recording_scaffold,
    runtime_config::{Network, Settings},
    storage::{Storage, StorageError},
    tls_transport::TlsTransport,
};
use crate::{
    panel_status::{ListEntry, Screens, Standby, View},
    queue,
};
use eardrop_firmware_core::screen::{CaptureStatus, WifiState};
use eardrop_firmware_core::{
    ui_state::{ActType, Mode, PressCounter, UiMachine, UiState},
    upload_session, Button, ComboHold, Gesture, GestureDetector,
};
use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::{
        adc::{
            attenuation,
            oneshot::{
                config::{AdcChannelConfig, Calibration},
                AdcChannelDriver, AdcDriver,
            },
        },
        delay::{FreeRtos, TickType},
        gpio::PinDriver,
        i2c::{I2cConfig, I2cDriver},
        peripherals::Peripherals,
        units::Hertz,
    },
    ipv4,
    netif::{EspNetif, NetifConfiguration, NetifStack},
    sys,
    wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi, WifiDriver},
};
use std::{
    error::Error,
    io,
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::{Duration, Instant},
};

// ESP-IDF 5.4 declares these in driver/usb_serial_jtag_vfs.h, which
// esp-idf-sys 0.39 does not include in its generated bindings.
extern "C" {
    fn usb_serial_jtag_vfs_use_driver();
    fn usb_serial_jtag_vfs_use_nonblocking();
}
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn storage_error(error: StorageError) -> io::Error {
    io::Error::other(error)
}
fn write_new_meta(sd: &mut Storage, name: &str, value: &serde_json::Value) -> Result<()> {
    sd.write_new(name, &serde_json::to_vec(value)?)
        .map_err(storage_error)?;
    Ok(())
}

fn recording_id() -> String {
    let mut bytes = [0u8; 16];
    unsafe { sys::esp_fill_random(bytes.as_mut_ptr().cast(), bytes.len()) };
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn settings(sd: &mut Storage) -> Result<Settings> {
    match sd.read_small("config.json") {
        Ok(data) => {
            let cfg: Settings = serde_json::from_slice(&data)
                .map_err(|_| io::Error::other("invalid SD configuration"))?;
            if !matches!(cfg.sample_rate, 16000 | 32000 | 48000) {
                return Err(io::Error::other("unsupported recording rate").into());
            }
            Ok(cfg)
        }
        Err(StorageError::File(e)) if e.kind() == io::ErrorKind::NotFound => {
            let config = crate::runtime_config::default_sd_config()?;
            match sd.create_config(&config) {
                Ok(()) => Ok(Settings::default()),
                Err(StorageError::File(e)) if e.kind() == io::ErrorKind::AlreadyExists => settings(sd),
                Err(_) => {
                    println!("Could not save default SD configuration");
                    Ok(Settings::default())
                }
            }
        }
        Err(e) => Err(io::Error::other(format!("read SD config.json: {e}")).into()),
    }
}

fn connect(wifi: &mut BlockingWifi<EspWifi<'_>>, networks: &[Network]) -> Result<()> {
    if wifi.is_connected()? && wifi.is_up()? {
        return Ok(());
    }
    for network in networks {
        let (Ok(ssid), Ok(password)) = (
            network.ssid.as_str().try_into(),
            network.pass.as_str().try_into(),
        ) else {
            continue;
        };
        if wifi.is_started()? {
            wifi.stop()?;
        }
        let auth_method = if network.pass.is_empty() {
            AuthMethod::None
        } else {
            AuthMethod::WPA2Personal
        };
        wifi.set_configuration(&Configuration::Client(ClientConfiguration {
            ssid,
            password,
            auth_method,
            ..Default::default()
        }))?;
        if wifi
            .start()
            .and_then(|_| wifi.connect())
            .and_then(|_| wifi.wait_netif_up())
            .is_ok()
        {
            return Ok(());
        }
    }
    Err(io::Error::other("configured Wi-Fi unavailable").into())
}

fn sha_file(wav: &mut dyn queue::WavInput, busy: &AtomicBool) -> Result<String> {
    // ESP-IDF's software SHA context is initialized and freed even on I/O error.
    struct Hash(sys::mbedtls_sha256_context);
    impl Drop for Hash {
        fn drop(&mut self) {
            unsafe { sys::mbedtls_sha256_free(&mut self.0) }
        }
    }
    let mut hash = Hash(Default::default());
    unsafe { sys::mbedtls_sha256_init(&mut hash.0) };
    if unsafe { sys::mbedtls_sha256_starts(&mut hash.0, 0) } != 0 {
        return Err(io::Error::other("SHA init failed").into());
    }
    let mut block = vec![0; 4096];
    loop {
        if busy.load(Ordering::Acquire) {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        let n = wav.read(&mut block)?;
        if n == 0 {
            break;
        }
        if unsafe { sys::mbedtls_sha256_update(&mut hash.0, block.as_ptr(), n) } != 0 {
            return Err(io::Error::other("SHA update failed").into());
        }
    }
    let mut digest = [0; 32];
    if unsafe { sys::mbedtls_sha256_finish(&mut hash.0, digest.as_mut_ptr()) } != 0 {
        return Err(io::Error::other("SHA finalization failed").into());
    }
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn read_clock(bus: &mut I2cDriver<'_>) -> Option<Clock> {
    let mut registers = [0; 7];
    bus.write_read(0x51, &[0x04], &mut registers, TickType::new_millis(50).ticks())
        .ok()?;
    Clock::from_registers(registers)
}

#[derive(Clone, Copy)]
struct UploadSample {
    mode_meeting: bool,
    done: u64,
    total: u64,
    since: Instant,
    rate: u32,
    eta: i32,
}

#[derive(Clone, Copy, Default)]
struct TransferStatus {
    active: Option<UploadSample>,
    pending: Option<u32>,
    ack_count: u32,
    wifi: WifiState,
}

struct Uploader {
    sd: queue::SdGate,
    shutdown: AtomicBool,
    changed: AtomicBool,
    status: Mutex<TransferStatus>,
}

impl Uploader {
    fn run(&self, wifi: &Mutex<BlockingWifi<EspWifi<'_>>>, cfg: &Settings) {
        let root = std::path::Path::new(crate::storage::MOUNT_PATH);
        let mut cursor = String::new();
        let mut ready = Instant::now();
        while !self.shutdown.load(Ordering::Acquire) {
            if self.changed.swap(false, Ordering::AcqRel) {
                ready = Instant::now();
            }
            if self.sd.busy.load(Ordering::Acquire) || Instant::now() < ready {
                FreeRtos::delay_ms(100);
                continue;
            }
            let next = self.sd.upload(|| {
                let (next, count) = queue::next_and_count(root, &cursor, &self.sd.busy)?;
                self.status.lock().unwrap().pending = Some(count);
                Ok(if cfg.usb_only { None } else { next })
            });
            match next {
                Ok(Some(base)) => {
                    let attempt = queue::process(root, &base, &self.sd, |mode, meta, size, wav| {
                        if self.sd.busy.load(Ordering::Acquire) || self.shutdown.load(Ordering::Acquire) {
                            return Err(io::ErrorKind::Interrupted.into());
                        }
                        let server = if mode == "personal" || !cfg.dual_server_buttons {
                            &cfg.personal
                        } else {
                            &cfg.meeting
                        };
                        let (host, port, base_path) =
                            server.endpoint().ok_or(io::ErrorKind::InvalidInput)?;
                        self.status.lock().unwrap().active = Some(UploadSample {
                            mode_meeting: mode == "meeting", done: 0, total: 0,
                            since: Instant::now(), rate: 0, eta: -1,
                        });
                        let connected = {
                            let mut wifi = wifi.lock().unwrap();
                            !self.sd.busy.load(Ordering::Acquire) && connect(&mut wifi, &cfg.wifi).is_ok()
                        };
                        self.status.lock().unwrap().wifi = if connected {
                            WifiState::Ok
                        } else {
                            WifiState::Failed
                        };
                        if !connected {
                            return Err(io::ErrorKind::NotConnected.into());
                        }
                        let sha =
                            sha_file(wav, &self.sd.busy).map_err(|_| io::ErrorKind::Interrupted)?;

                        let mut baseline: Option<(u64, Instant)> = None;
                        let mut progress = |offset: u64, total: u64| {
                            let (start, when) = baseline.get_or_insert((offset, Instant::now()));
                            let elapsed = when.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
                            let stats = eardrop_firmware_core::progress::upload_progress(
                                offset.saturating_sub(*start), total.saturating_sub(*start), elapsed);
                            if let Some(active) = &mut self.status.lock().unwrap().active {
                                active.done = offset;
                                active.total = total;
                                active.rate = stats.rate_bps;
                                active.eta = stats.eta_sec;
                            }
                        };
                        let mut t = TlsTransport {
                            host,
                            port,
                            base_path,
                            wav,
                            abort: &self.sd.busy,
                            on_progress: &mut progress,
                        };
                        match upload_session::upload(
                            &mut t,
                            &server.pin,
                            &server.token,
                            mode,
                            meta,
                            &sha,
                            size,
                        ) {
                            Ok(()) => Ok(queue::Outcome::Ack),
                            Err(upload_session::Error::Conflict) => Ok(queue::Outcome::Conflict),
                            Err(_) => Err(io::Error::other("upload remains pending")),
                        }
                    });
                    self.status.lock().unwrap().active = None;
                    // Move past a malformed recording or a failing server so that
                    // one file cannot indefinitely block other devices or modes.
                    if let Ok(Some(outcome)) = &attempt {
                        let mut status = self.status.lock().unwrap();
                        status.pending = status.pending.map(|n| n.saturating_sub(1));
                        if matches!(outcome, queue::Outcome::Ack) {
                            status.ack_count = status.ack_count.wrapping_add(1);
                        }
                    }
                    cursor = base;
                    ready = Instant::now()
                        + if attempt.is_ok() {
                            Duration::from_secs(1)
                        } else {
                            Duration::from_secs(10)
                        };
                }
                Ok(None) => {
                    cursor.clear();
                    ready = Instant::now() + Duration::from_secs(60);
                }
                Err(_) => {
                    // A failed scan does not establish a new queue count.
                    ready = Instant::now() + Duration::from_secs(5);
                }
            }
        }
    }
}

fn recordings(root: &std::path::Path, sd: &mut Storage, busy: &AtomicBool) -> io::Result<Vec<ListEntry>> {
    let mut rows = Vec::new();
    queue::scan_recordings(root, busy, |base| {
        let Ok(raw) = sd.read_small(&format!("{base}.json")) else { return Ok(()); };
        let Ok(meta) = serde_json::from_slice::<serde_json::Value>(&raw) else { return Ok(()); };
        let path = format!("{base}.wav");
        let stamp = meta["start"].as_str().unwrap_or("");
        let date = if let (Some(day), Some(time)) = (stamp.get(5..10), stamp.get(11..16)) {
            format!("{} {time}", day.replace('-', "/"))
        } else { "--:--".into() };
        let seconds = meta["duration_s"].as_f64().unwrap_or_default() as u64;
        let duration = if seconds >= 3600 { format!("{}h{:02}m", seconds / 3600, seconds / 60 % 60) }
            else { format!("{}:{:02}", seconds / 60, seconds % 60) };
        let state = if root.join(format!("{base}.conflict")).try_exists()? { 3 }
            else if root.join(format!("{base}.sent")).try_exists()? { 0 } else { 1 };
        let modified = std::fs::metadata(root.join(&path)).and_then(|file| file.modified()).ok();
        rows.push((stamp.to_owned(), modified, ListEntry { path, date, duration,
            mode: if meta["mode"] == "meeting" { 'm' } else { 'p' }, state, playing: false }));
        Ok(())
    })?;
    rows.sort_unstable_by(|a, b| (b.0.as_str(), b.1, b.2.path.as_str()).cmp(&(a.0.as_str(), a.1, a.2.path.as_str())));
    Ok(rows.into_iter().map(|(_, _, row)| row).collect())
}

fn show_recordings(screens: &Screens, rows: &[ListEntry], page: usize, playing: Option<usize>) {
    let mut visible = rows.iter().skip(page * 6).take(6).cloned().collect::<Vec<_>>();
    if let Some(row) = playing.and_then(|index| visible.get_mut(index)) { row.playing = true; }
    screens.set(View::List { rows: visible, page, pages: rows.len().div_ceil(6).max(1) });
}

pub fn run(p: Peripherals) -> Result<()> {
    let wake = crate::power::wake_buttons();
    if wake != (false, false) {
        // Reclaim RTC wake inputs for the digital button drivers.
        unsafe {
            sys::rtc_gpio_deinit(0);
            sys::rtc_gpio_deinit(18);
        }
    }
    let pins = p.pins;
    let mut buttons = Buttons::new(pins.gpio0, pins.gpio18)?;
    let mut led = PinDriver::output(pins.gpio3)?;
    led.set_high()?;
    let mut power = PinDriver::output(pins.gpio42)?;
    power.set_high()?;
    let mut speaker = PinDriver::output(pins.gpio46)?;
    speaker.set_low()?;
    let mut sd =
        Storage::mount(p.sdmmc1, pins.gpio39, pins.gpio41, pins.gpio40).map_err(storage_error)?;
    let sd_root = std::path::Path::new(crate::storage::MOUNT_PATH);
    crate::device_setup::recover_config(sd_root)?;
    let cfg = settings(&mut sd)?;
    let mut usb = esp_idf_svc::hal::usb_serial::UsbSerialDriver::new(
        p.usb_serial, pins.gpio19, pins.gpio20,
        &esp_idf_svc::hal::usb_serial::UsbSerialConfig::new().rx_buffer_size(2048),
    );
    let mut combo = ComboHold::default();
    let mut combo_held = false;
    let mut setup: Option<(Instant, Option<crate::device_setup::Setup>)> = None;
    let mut setup_request = crate::device_setup::Setup::default();
    let mut approve_until = None;
    let mut format_request: Option<(u32, Instant)> = None;
    let mut format_hold: Option<Instant> = None;
    let mut format_released = false;
    sd.prepare_unsynced().map_err(|error| io::Error::other(format!("create SD rec/unsynced: {error}")))?;
    let mut bus = I2cDriver::new(
        p.i2c0,
        pins.gpio47,
        pins.gpio48,
        &I2cConfig::new().baudrate(Hertz(100_000)),
    )?;
    let mut i2s = audio::prepare_i2s(
        p.i2s0,
        pins.gpio15,
        pins.gpio16,
        pins.gpio45,
        pins.gpio14,
        pins.gpio38,
        cfg.sample_rate,
    )?;
    let mut battery = AdcChannelDriver::new(
        AdcDriver::new(p.adc1)?,
        pins.gpio4,
        &AdcChannelConfig {
            attenuation: attenuation::DB_12,
            calibration: Calibration::Curve,
            ..Default::default()
        },
    )?;
    let mut battery_mv = move || -> std::result::Result<u32, sys::EspError> {
        let mut sum = 0u32;
        for _ in 0..16 {
            sum += u32::from(battery.read()?);
            FreeRtos::delay_ms(2);
        }
        Ok((sum / 16) * 2)
    };
    let events = EspSystemEventLoop::take()?;
    let wifi = WifiDriver::new(p.modem, events.clone(), None)?;
    let ap = EspNetif::new_with_conf(&NetifConfiguration {
        ip_configuration: Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
            subnet: ipv4::Subnet { gateway: crate::phone_setup::AP_IP, mask: ipv4::Mask(24) },
            dns: Some(crate::phone_setup::AP_IP),
            ..Default::default()
        })),
        ..NetifConfiguration::wifi_default_router()
    })?;
    let wifi = EspWifi::wrap_all(wifi, EspNetif::new(NetifStack::Sta)?, ap)?;
    let wifi = Mutex::new(BlockingWifi::wrap(wifi, events)?);
    let uploader = Uploader {
        sd: queue::SdGate::default(),
        shutdown: AtomicBool::new(false),
        changed: AtomicBool::new(false),
        status: Mutex::new(TransferStatus::default()),
    };
    let mut standby = Standby {
        free_bytes: sd.free_bytes().ok(),
        ..Standby::default()
    };
    let screens = Screens::new();
    let mut status_refresh = Instant::now();
    let mut feedback_until = None;
    let mut last_ack_count = 0;
    let mut previous_standby = None;
    let mut prior_battery = None;
    let mut prior_wifi = WifiState::Unknown;
    // The USB console and settings replies share the same endpoint. Route
    // console output through the installed driver instead of writing its FIFO.
    match &usb {
        Ok(_) => {
            unsafe { usb_serial_jtag_vfs_use_driver() };
            println!("USB management driver ready");
        }
        Err(error) => println!("USB management driver unavailable: {error}"),
    }
    let mut sleep_request = None;
    let result = std::thread::scope(|scope| -> Result<()> {
        struct Shutdown<'a>(&'a Uploader);
        impl Drop for Shutdown<'_> {
            fn drop(&mut self) {
                self.0.shutdown.store(true, Ordering::Release);
                self.0.sd.busy.store(true, Ordering::Release);
            }
        }
        let _shutdown = Shutdown(&uploader);
        // The recording loop stays usable if display-worker allocation fails.
        let screen_state = &screens;
        let shutdown = &uploader.shutdown;
        let dual = cfg.dual_server_buttons;
        let sample_rate = cfg.sample_rate;
        // ESP-IDF's default pthread stack is too small for these workers.
        if std::thread::Builder::new()
            .name("eardrop-panel".into())
            .stack_size(8 * 1024)
            .spawn_scoped(scope, move || {
                println!("Panel worker started");
                crate::display::run(screen_state, dual, sample_rate, shutdown)
            })
            .is_err()
        {
            println!("Panel worker unavailable");
        }
        let queue_cfg = &cfg;
        let queue_worker = &uploader;
        let queue_wifi = &wifi;
        let mut upload_worker = Some(std::thread::Builder::new()
            .name("eardrop-upload".into())
            .stack_size(20 * 1024)
            .spawn_scoped(scope, move || {
                println!("Upload worker started");
                queue_worker.run(queue_wifi, queue_cfg)
            })?);
        println!("Recorder ready");
        let mut ui = UiMachine::default();
        ui.set_dual_server_buttons(cfg.dual_server_buttons);
        let clock = Instant::now();
        let mut boot = GestureDetector::default();
        let mut pwr = GestureDetector::default();
        let mut select = PressCounter::new(1200);
        let mut page_key = PressCounter::new(500);
        let mut rows = Vec::new();
        let mut page = 0;
        let mut list_refresh = Instant::now();
        let mut last_activity = Instant::now();
        let mut wake_action = match wake {
            (true, false) => Some(Button::Boot),
            (false, true) => Some(Button::Pwr),
            _ => None,
        };
        let mut recovering = true;
        let mut upload_drawn = None;
        loop {
            FreeRtos::delay_ms(20);
            let now = clock.elapsed().as_millis() as u32;
            let (b, w) = (&mut buttons).pressed();
            if b || w { last_activity = Instant::now(); }
            if b && w { wake_action = None; }
            if wake_action.is_some() && (b || w) && !(b && w) { continue; }
            if let Some((id, until)) = format_request {
                let connected = unsafe { sys::usb_serial_jtag_is_connected() };
                if !connected || w || Instant::now() >= until {
                    if let Ok(driver) = usb.as_mut() {
                        crate::device_setup::write_reply(driver, &serde_json::json!({
                            "id":id,"ok":false,"error":"SD 포맷이 취소됐습니다."
                        }));
                    }
                    format_request = None;
                    format_hold = None;
                    setup = None;
                    previous_standby = None;
                    boot = GestureDetector::default();
                    pwr = GestureDetector::default();
                    while { let (boot, pwr) = buttons.pressed(); boot || pwr } { FreeRtos::delay_ms(20); }
                } else if !format_released {
                    format_released = !b;
                } else if b {
                    format_hold.get_or_insert_with(Instant::now);
                } else if format_hold.is_some_and(|start| start.elapsed() >= Duration::from_secs(3)) {
                    screens.set(View::Formatting);
                    // Stop and join the uploader before formatting. It may own an
                    // open WAV even after its last SD operation releases the gate.
                    uploader.shutdown.store(true, Ordering::Release);
                    upload_worker.take().unwrap().join().map_err(|_| io::Error::other("upload worker failed"))?;
                    let result = sd.format_card();
                    if let Ok(driver) = usb.as_mut() {
                        crate::device_setup::write_reply(driver, &serde_json::json!({
                            "id":id,"ok":result.is_ok(),"error":"SD 포맷에 실패했습니다."
                        }));
                        unsafe { sys::usb_serial_jtag_wait_tx_done(TickType::new_millis(500).ticks()) };
                    }
                    FreeRtos::delay_ms(350);
                    unsafe { sys::esp_restart() };
                } else {
                    format_hold = None;
                }
                continue;
            }
            if let Some(until) = approve_until {
                if Instant::now() >= until || w || !unsafe { sys::usb_serial_jtag_is_connected() } {
                    approve_until = None;
                    previous_standby = None;
                    while { let (boot, pwr) = buttons.pressed(); boot || pwr } {
                        FreeRtos::delay_ms(20);
                    }
                } else if b {
                    approve_until = None;
                    if let Ok(driver) = usb.as_mut() {
                        crate::device_setup::clear_input(driver);
                        setup = Some((Instant::now() + Duration::from_secs(60), Some(crate::device_setup::Setup::default())));
                        screens.set(View::UsbSetup);
                    }
                }
                continue;
            }
            if let Some((until, manager)) = setup.as_mut() {
                if Instant::now() < *until {
                    if let (Some(manager), Ok(driver)) = (manager.as_mut(), usb.as_mut()) {
                        let _sd = uploader.sd.recording();
                        match manager.poll(driver, &mut bus, sd_root, cfg.usb_only) {
                            crate::device_setup::ResultAction::Restart => {
                                FreeRtos::delay_ms(350);
                                unsafe { sys::esp_restart() };
                            }
                            crate::device_setup::ResultAction::ClockSet => {
                                *until = Instant::now();
                            }
                            crate::device_setup::ResultAction::CopiesCompleted => {
                                uploader.changed.store(true, Ordering::Release);
                                *until = Instant::now() + Duration::from_secs(60);
                            }
                            crate::device_setup::ResultAction::StorageUsed => {
                                *until = Instant::now() + Duration::from_secs(60);
                            }
                            crate::device_setup::ResultAction::Format(id) => {
                                format_request = Some((id, Instant::now() + Duration::from_secs(30)));
                                format_released = false;
                                screens.set(View::FormatApproval);
                            }
                            _ => {}
                        }
                    }
                    continue;
                }
                setup = None;
                status_refresh = Instant::now();
                previous_standby = None;
                println!("USB setup closed");
            }
            let usb_connected = unsafe { sys::usb_serial_jtag_is_connected() };
            let hold_ms = if usb_connected { 2000 } else { 3000 };
            if combo.update_with_hold(now, b, w, hold_ms) {
                ui.force_idle();
                boot = GestureDetector::default();
                pwr = GestureDetector::default();
                // USB configuration still starts after release. Phone setup
                // starts immediately and ignores the buttons used to open it.
                if usb_connected {
                    combo_held = true;
                } else {
                    let _sd = uploader.sd.recording();
                    let mut wifi = wifi.lock().unwrap();
                    match crate::phone_setup::run(&mut wifi, &buttons, &screens, &mut bus, sd_root) {
                        Ok(true) => unsafe { sys::esp_restart() },
                        Ok(false) => {}
                        Err(error) => {
                            println!("Phone setup failed: {error}");
                            screens.set(View::PhoneSetupFailed);
                            FreeRtos::delay_ms(5000);
                        }
                    }
                    while { let (boot, pwr) = buttons.pressed(); boot || pwr } {
                        FreeRtos::delay_ms(20);
                    }
                    status_refresh = Instant::now();
                    previous_standby = None;
                    uploader.changed.store(true, Ordering::Release);
                    continue;
                }
            }
            if b && w {
                boot = GestureDetector::default();
                pwr = GestureDetector::default();
                continue;
            }
            if combo_held {
                if b || w { continue; }
                combo_held = false;
                if let Ok(driver) = usb.as_mut() {
                    screens.set(View::UsbSetup);
                    // Discard commands sent before physical authorization.
                    crate::device_setup::clear_input(driver);
                    setup = Some((Instant::now() + Duration::from_secs(60), Some(crate::device_setup::Setup::default())));
                    println!("USB setup open");
                } else {
                    screens.set(View::UsbSetupFailed);
                    setup = Some((Instant::now() + Duration::from_secs(15), None));
                    println!("USB setup unavailable");
                }
                continue;
            }
            if ui.state() == UiState::Idle && !b && !w {
                if let Ok(driver) = usb.as_mut() {
                    if driver.is_connected() {
                        use crate::device_setup::ResultAction;
                        match setup_request.poll_idle(driver, sd_root, &uploader.sd, cfg.usb_only) {
                            ResultAction::CopiesCompleted => uploader.changed.store(true, Ordering::Release),
                            ResultAction::Approval => {
                                approve_until = Some(Instant::now() + Duration::from_secs(30));
                                boot = GestureDetector::default();
                                pwr = GestureDetector::default();
                                screens.set(View::UsbSetupApproval);
                                continue;
                            }
                            ResultAction::Format(id) => {
                                format_request = Some((id, Instant::now() + Duration::from_secs(30)));
                                format_released = false;
                                screens.set(View::FormatApproval);
                                continue;
                            }
                            _ => {}
                        }
                    }
                }
            }
            let bg = boot.update(now, b);
            let wg = pwr.update(now, w);
            let action = if let Some(button) = wake_action.take() {
                ui.on_gesture(now, button, Gesture::Short)
            } else if bg != Gesture::None && !w {
                ui.on_gesture(now, Button::Boot, bg)
            } else if wg != Gesture::None && !b {
                ui.on_gesture(now, Button::Pwr, wg)
            } else {
                Default::default()
            };
            let power_off = action.kind == ActType::PowerOff;
            let usb_connected = unsafe { sys::usb_serial_jtag_is_connected() };
            let idle_sleep = action.kind == ActType::None && ui.state() == UiState::Idle
                && !b && !w && !usb_connected && uploader.status.lock().unwrap().active.is_none()
                && last_activity.elapsed() >= Duration::from_secs(300);
            if power_off || idle_sleep {
                let _card = uploader.sd.recording();
                if let Err(error) = crate::power::prepare_sleep() {
                    println!("Sleep setup failed: {error}");
                    last_activity = Instant::now();
                    continue;
                }
                screens.set(if power_off { View::PowerOff } else { View::Sleeping });
                let until = Instant::now() + Duration::from_secs(25);
                while Instant::now() < until && !screens.sleep_drawn() { FreeRtos::delay_ms(50); }
                uploader.shutdown.store(true, Ordering::Release);
                sleep_request = Some(power_off);
                return Ok(());
            }
            if recovering && action.kind == ActType::None && !b && !w {
                let _card = uploader.sd.recording();
                match queue::recover_orphans(sd_root, &cfg.device_id, recording_id) {
                    Ok(count) if count > 0 => {
                        println!("Recovered {count} interrupted recording(s)");
                        uploader.changed.store(true, Ordering::Release);
                    }
                    Ok(_) => {}
                    Err(error) => println!("Recording recovery stopped: {error}"),
                }
                recovering = false;
            }
            match action.kind {
                ActType::OpenList => {
                    upload_drawn = None;
                    power.set_low()?;
                    FreeRtos::delay_ms(20);
                    if audio::initialize_codec(&mut bus, cfg.sample_rate, 0).is_ok() {
                        speaker.set_high()?;
                        let _ = audio::play_tones(&mut i2s, &mut bus, cfg.sample_rate, &[440]);
                        speaker.set_low()?;
                    }
                    power.set_high()?;
                    let _lock = uploader.sd.recording();
                    rows = recordings(sd_root, &mut sd, &AtomicBool::new(false)).unwrap_or_default();
                    page = 0;
                    select.reset();
                    page_key.reset();
                    show_recordings(&screens, &rows, page, None);
                    list_refresh = Instant::now() + Duration::from_secs(15);
                    continue;
                }
                ActType::CloseList => { previous_standby = None; }
                ActType::SelectItem => select.on_short(now),
                ActType::PageKey => page_key.on_short(now),
                ActType::SendNow => {
                    uploader.changed.store(true, Ordering::Release);
                    ui.force_idle();
                    upload_drawn = None;
                    previous_standby = None;
                }
                _ => {}
            }
            if ui.state() == UiState::List {
                let pages = rows.len().div_ceil(6).max(1);
                match page_key.poll(now) {
                    1 => { page = (page + 1) % pages; show_recordings(&screens, &rows, page, None); }
                    2.. => { page = (page + pages - 1) % pages; show_recordings(&screens, &rows, page, None); }
                    _ => {}
                }
                let choice = select.poll(now);
                if (1..=6).contains(&choice) {
                    let index = (choice - 1) as usize;
                    if let Some(row) = rows.get(page * 6 + index) {
                        let _lock = uploader.sd.recording();
                        if let Ok(file) = sd.open_wav(&row.path) {
                            show_recordings(&screens, &rows, page, Some(index));
                            power.set_low()?;
                            FreeRtos::delay_ms(20);
                            speaker.set_high()?;
                            if audio::initialize_codec(&mut bus, cfg.sample_rate, 0).is_ok() {
                                let _ = audio::play_tones(&mut i2s, &mut bus, cfg.sample_rate, &[320; 6][..index + 1]);
                            }
                            let played = audio::play_wav(&mut i2s, &mut bus, file, cfg.sample_rate, cfg.play_volume, || {
                                let (boot, pwr) = buttons.pressed();
                                boot || pwr
                            });
                            speaker.set_low()?;
                            power.set_high()?;
                            if played.is_err() { println!("Playback failed"); }
                            last_activity = Instant::now();
                            show_recordings(&screens, &rows, page, None);
                        }
                    }
                }
                if Instant::now() >= list_refresh {
                    let _lock = uploader.sd.recording();
                    if let Ok(current) = recordings(sd_root, &mut sd, &AtomicBool::new(false)) {
                        rows = current;
                        page = page.min(rows.len().div_ceil(6).max(1) - 1);
                        show_recordings(&screens, &rows, page, None);
                    }
                    list_refresh = Instant::now() + Duration::from_secs(15);
                }
                continue;
            }
            let mode = if action.kind == ActType::StartRecording {
                action.mode
            } else {
                let time = Instant::now();
                let transfer = *uploader.status.lock().unwrap();
                if time >= status_refresh {
                    if let Some(rtc) = read_clock(&mut bus) {
                        standby.date = Some((rtc.month, rtc.day, rtc.weekday()));
                        standby.time = Some((rtc.hour, rtc.minute));
                    }
                    standby.update_battery(battery_mv().ok().map(battery_percent), &mut prior_battery);
                    if transfer.wifi == prior_wifi {
                        standby.wifi = transfer.wifi;
                    }
                    prior_wifi = transfer.wifi;
                    status_refresh = time + Duration::from_secs(15);
                }
                if transfer.ack_count != last_ack_count {
                    standby.last_sent = read_clock(&mut bus).map(|rtc| (rtc.hour, rtc.minute));
                    last_ack_count = transfer.ack_count;
                }
                standby.pending_count = transfer.pending;
                if let Some(upload) = transfer.active.filter(|upload| upload.since.elapsed() >= Duration::from_secs(3)) {
                    if upload_drawn.is_none_or(|last: Instant| last.elapsed() >= Duration::from_secs(30)) {
                        screens.set(View::Upload { meeting: upload.mode_meeting, done: upload.done,
                            total: upload.total, pending: transfer.pending.unwrap_or_default(),
                            rate: upload.rate, eta: upload.eta });
                        upload_drawn = Some(time);
                    }
                    continue;
                }
                if upload_drawn.take().is_some() { previous_standby = None; }
                if feedback_until.is_some_and(|until| time >= until) {
                    standby.saved = false;
                    feedback_until = None;
                    previous_standby = None;
                }
                if previous_standby.is_none_or(|previous| standby.needs_refresh(previous))
                    && (feedback_until.is_none() || standby.saved)
                {
                    if let Some(rtc) = read_clock(&mut bus) {
                        standby.date = Some((rtc.month, rtc.day, rtc.weekday()));
                        standby.time = Some((rtc.hour, rtc.minute));
                    }
                    if let Some(before) = previous_standby {
                        println!(
                            "Standby refresh: battery={} wifi={} pending={} date={} sent={} storage={} saved={}",
                            standby.battery_pct != before.battery_pct,
                            standby.wifi != before.wifi,
                            standby.pending_count != before.pending_count,
                            standby.date != before.date,
                            standby.last_sent != before.last_sent,
                            standby.free_bytes != before.free_bytes,
                            standby.saved != before.saved,
                        );
                    } else {
                        println!("Standby refresh: entering standby");
                    }
                    screens.set(View::Standby(standby));
                    previous_standby = Some(standby);
                }
                continue;
            };
            standby.saved = false;
            previous_standby = None;
            feedback_until = Some(Instant::now() + Duration::from_secs(15));
            if battery_mv()? <= 3500 {
                screens.set(View::Status(CaptureStatus::LowBattery));
                println!("Recording blocked: low battery");
                continue;
            }
            let _resume_upload = uploader.sd.recording();
            let mode_name = if mode == Mode::Personal {
                "personal"
            } else {
                "meeting"
            };
            let suffix = if mode == Mode::Personal { 'p' } else { 'm' };
            let id = recording_id();
            let base = format!("rec/unsynced/{id}-{suffix}");
            if !sd.base_available(&base).map_err(storage_error)? {
                continue;
            }
            let name = format!("{base}.wav");
            power.set_low()?;
            FreeRtos::delay_ms(20);
            if audio::initialize_codec(&mut bus, cfg.sample_rate, cfg.mic_gain_db).is_err() {
                power.set_high()?;
                screens.set(View::Status(CaptureStatus::Failed));
                println!("Recording blocked: codec initialization failed");
                continue;
            }
            speaker.set_high()?;
            let _ = audio::play_tones(&mut i2s, &mut bus, cfg.sample_rate, &[360, 520]);
            speaker.set_low()?;
            let recorded_at = read_clock(&mut bus);
            let stop = AtomicBool::new(false);
            let mut markers = Vec::new();
            let started = Instant::now();
            ui.on_recording_started(clock.elapsed().as_millis() as u32);
            led.set_low()?;
            screens.set(View::Recording {
                mode,
                minutes: 0,
                markers: 0,
            });
            let done = AtomicBool::new(false);
            let record = std::thread::scope(|scope| -> std::result::Result<_, io::Error> {
                // The FAT mount remains on its owning thread. Only GPIO/ADC polling
                // moves to a scoped worker while the recording function borrows SD.
                struct SignalOnExit<'a>(&'a AtomicBool);
                impl Drop for SignalOnExit<'_> {
                    fn drop(&mut self) {
                        self.0.store(true, Ordering::Release);
                    }
                }
                let control = std::thread::Builder::new()
                    .name("eardrop-buttons".into())
                    .stack_size(8 * 1024)
                    .spawn_scoped(scope, || {
                        let _stop_on_exit = SignalOnExit(&stop);
                        let mut last_battery = Instant::now();
                        let mut marker_flash = None;
                        let mut led_on = true;
                        let mut last_screen = View::Recording {
                            mode,
                            minutes: 0,
                            markers: 0,
                        };
                        while !done.load(Ordering::Acquire) {
                            let now = clock.elapsed().as_millis() as u32;
                            let (b, w) = (&mut buttons).pressed();
                            let action = ui.on_gesture(now, Button::Boot, boot.update(now, b));
                            if action.kind == ActType::StopRecording
                                || started.elapsed() >= Duration::from_secs(4 * 3600)
                            {
                                break;
                            }
                            if ui.on_gesture(now, Button::Pwr, pwr.update(now, w)).kind
                                == ActType::AddMarker
                                && markers.len() < 4096
                            {
                                markers.push(started.elapsed().as_secs());
                                marker_flash = Some(Instant::now());
                            }
                            let marker_ms = marker_flash.map(|when| when.elapsed().as_millis());
                            let on = if let Some(ms) = marker_ms.filter(|ms| *ms < 480) {
                                ms / 80 % 2 == 0
                            } else {
                                marker_flash = None;
                                started.elapsed().as_millis() / 500 % 2 == 0
                            };
                            if on != led_on {
                                let _ = if on { led.set_low() } else { led.set_high() };
                                led_on = on;
                            }
                            let new_view = View::Recording {
                                mode,
                                minutes: (started.elapsed().as_secs() / 60) as u16,
                                markers: markers.len() as u16,
                            };
                            if new_view != last_screen {
                                screens.set(new_view.clone());
                                last_screen = new_view;
                            }
                            if last_battery.elapsed() >= Duration::from_secs(5) {
                                if battery_mv().unwrap_or(0) <= 3400 {
                                    break;
                                }
                                last_battery = Instant::now();
                            }
                            FreeRtos::delay_ms(20);
                        }
                    })?;
                let signal = SignalOnExit(&done);
                let result = recording_scaffold::record_wav(
                    &mut i2s,
                    &mut sd,
                    &name,
                    cfg.sample_rate,
                    cfg.agc,
                    &stop,
                );
                drop(signal);
                control
                    .join()
                    .map_err(|_| io::Error::other("recording controls failed"))?;
                Ok(result)
            });
            led.set_high()?;
            if let Ok(Ok((info, _))) = &record {
                speaker.set_high()?;
                let notes: &[u32] = if info.dropped_bytes > 0 { &[520, 360, 320] } else { &[520, 360] };
                let _ = audio::play_tones(&mut i2s, &mut bus, cfg.sample_rate, notes);
                speaker.set_low()?;
            }
            power.set_high()?;
            ui.on_recording_stopped();
            last_activity = Instant::now();
            standby.free_bytes = sd.free_bytes().ok();
            feedback_until = Some(Instant::now() + Duration::from_secs(15));
            let Ok(Ok((info, mean_gain))) = record else {
                screens.set(View::Status(CaptureStatus::Failed));
                println!("Recording interrupted; SD file retained");
                continue;
            };
            let meta = serde_json::json!({
                "recording_id":id, "mode":mode_name, "device_id":cfg.device_id,
                "time_valid":recorded_at.is_some(), "start":recorded_at.map(Clock::iso_kst).unwrap_or_default(),
                "duration_s":u64::from(info.bytes)/(u64::from(cfg.sample_rate)*2),
                "sample_rate":cfg.sample_rate, "mic_gain_db":cfg.mic_gain_db,
                "markers":markers, "agc":{"on":cfg.agc,"mean_gain":mean_gain},
                "dropped_bytes":info.dropped_bytes, "recovered":false, "fw_version":"rust-experiment"
            });
            if write_new_meta(&mut sd, &format!("{base}.json"), &meta).is_err() {
                screens.set(View::Status(CaptureStatus::Failed));
                println!("Metadata save failed; WAV retained");
                continue;
            }
            standby.saved = true;
            {
                let mut transfer = uploader.status.lock().unwrap();
                transfer.pending = transfer.pending.map(|n| n.saturating_add(1));
            }
            println!("Recording saved");
            if info.storage_limit_reached {
                println!("Stopped at SD reserve");
            }
            uploader.changed.store(true, Ordering::Release);
        }
    });
    if usb.is_ok() {
        unsafe { usb_serial_jtag_vfs_use_nonblocking() };
    }
    result?;
    if let Some(power_off) = sleep_request {
        power.set_high()?;
        drop(usb);
        drop(sd);
        crate::power::sleep(power_off)?;
    }
    Ok(())
}
