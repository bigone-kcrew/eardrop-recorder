use crate::{buttons::Buttons, device_setup, panel_status::{Screens, View}};
use esp_idf_svc::{
    hal::{delay::FreeRtos, i2c::I2cDriver},
    http::server::{Configuration as HttpConfig, EspHttpServer, Method},
    io::{EspIOError, Write},
    sys,
    wifi::{AccessPointConfiguration, AuthMethod, BlockingWifi, Configuration, EspWifi},
};
use serde::Deserialize;
use serde_json::Value;
use std::{error::Error, path::Path, sync::mpsc, time::{Duration, Instant}};

const PAGE: &str = include_str!("phone_setup.html");
const LIMIT: usize = 8192;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    time: Option<u64>,
    settings: Option<Value>,
}

pub fn run(
    wifi: &mut BlockingWifi<EspWifi<'_>>,
    buttons: &Buttons,
    screens: &Screens,
    bus: &mut I2cDriver<'_>,
    root: &Path,
) -> Result<bool, Box<dyn Error>> {
    if wifi.is_started()? { wifi.stop()?; }
    let mut random = [0u8; 28];
    unsafe { sys::esp_fill_random(random.as_mut_ptr().cast(), random.len()) };
    let ssid = format!("EARDROP-{:02X}{:02X}", random[0], random[1]);
    let alphabet = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let password: String = random[2..12].iter().map(|byte| alphabet[usize::from(byte & 31)] as char).collect();
    let token: String = random[12..].iter().map(|byte| format!("{byte:02x}")).collect();
    wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
        ssid: ssid.as_str().try_into().expect("SSID length is fixed"),
        password: password.as_str().try_into().expect("password length is fixed"),
        auth_method: AuthMethod::WPA2Personal,
        max_connections: 2,
        ..Default::default()
    }))?;
    let result = (|| {
        wifi.start()?;
        let (send, receive) = mpsc::sync_channel::<(Update, mpsc::Sender<Result<(), &'static str>>)>(1);
        let page = PAGE.replace("__SESSION_TOKEN__", &token);
        let mut server = EspHttpServer::new(&HttpConfig { max_open_sockets: 3, ..Default::default() })?;
        server.fn_handler("/", Method::Get, move |request| {
            request.into_response(200, None, &[
                ("Content-Type", "text/html; charset=utf-8"),
                ("Cache-Control", "no-store"),
                ("X-Frame-Options", "DENY"),
            ])?.write_all(page.as_bytes())?;
            Ok::<(), EspIOError>(())
        })?;
        server.fn_handler("/apply", Method::Post, move |mut request| {
            let size = request.header("Content-Length").and_then(|s| s.parse::<usize>().ok());
            let (status, message) = if request.header("X-Eardrop-Setup") != Some(token.as_str()) {
                (403, "설정 페이지를 다시 열어 주세요.")
            } else if let Some(size) = size.filter(|n| (1..=LIMIT).contains(n)) {
                let mut body = vec![0; size];
                let mut offset = 0;
                while offset < size {
                    let n = request.read(&mut body[offset..])?;
                    if n == 0 { break; }
                    offset += n;
                }
                match serde_json::from_slice::<Update>(&body[..offset]) {
                    Ok(update) if offset == size && (update.time.is_some() || update.settings.is_some()) => {
                        let (reply, result) = mpsc::channel();
                        if send.try_send((update, reply)).is_err() {
                            (503, "다른 설정을 처리 중입니다.")
                        } else {
                            match result.recv_timeout(Duration::from_secs(5)) {
                                Ok(Ok(())) => (200, "설정을 적용했습니다."),
                                Ok(Err(error)) => (400, error),
                                Err(_) => (503, "적용 결과를 확인하지 못했습니다."),
                            }
                        }
                    }
                    _ => (400, "시각 또는 설정을 확인하세요."),
                }
            } else {
                (400, "설정 크기를 확인하세요.")
            };
            request.into_response(status, None, &[
                ("Content-Type", "text/plain; charset=utf-8"),
                ("Cache-Control", "no-store"),
            ])?.write_all(message.as_bytes())?;
            Ok::<(), EspIOError>(())
        })?;
        screens.set(View::PhoneSetup { ssid, password });
        let until = Instant::now() + Duration::from_secs(300);
        while Instant::now() < until {
            if let Ok((update, reply)) = receive.try_recv() {
                let result = device_setup::apply(update.time, update.settings.as_ref(), bus, root);
                let restart = result.is_ok() && update.settings.is_some();
                let _ = reply.send(result);
                if restart {
                    FreeRtos::delay_ms(500);
                    return Ok(true);
                }
            }
            let (boot, pwr) = buttons.pressed();
            if boot || pwr { break; }
            FreeRtos::delay_ms(20);
        }
        Ok(false)
    })();
    let stopped = wifi.stop();
    match result {
        Ok(true) => Ok(true),
        Ok(restart) => { stopped?; Ok(restart) }
        Err(error) => Err(error),
    }
}

