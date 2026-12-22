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
use std::{error::Error, net::{Ipv4Addr, UdpSocket}, path::Path, sync::mpsc, time::{Duration, Instant}};

pub const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 4, 1);

const PAGE: &str = include_str!("phone_setup.html");
const LIMIT: usize = 8192;

enum Command {
    Apply(Update),
    Files(FilesRequest),
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum FilesRequest {
    List { after: String },
    Read { path: String, #[serde(rename = "recording_id")] id: String, total: u64, offset: u64 },
    Rename { path: String, #[serde(rename = "recording_id")] id: String, title: String },
    Delete { path: String, #[serde(rename = "recording_id")] id: String },
}

type Response = Result<Value, &'static str>;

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
        let dns = UdpSocket::bind((AP_IP, 53))?;
        dns.set_nonblocking(true)?;
        let (send, receive) = mpsc::sync_channel::<(Command, mpsc::Sender<Response>)>(1);
        let page = PAGE.replace("__SESSION_TOKEN__", &token);
        let mut server = EspHttpServer::new(&HttpConfig { max_open_sockets: 3, uri_match_wildcard: true, ..Default::default() })?;
        server.fn_handler("/", Method::Get, move |request| {
            request.into_response(200, None, &[
                ("Content-Type", "text/html; charset=utf-8"),
                ("Cache-Control", "no-store"),
                ("X-Frame-Options", "DENY"),
            ])?.write_all(page.as_bytes())?;
            Ok::<(), EspIOError>(())
        })?;
        let files_token = token.clone();
        let send_files = send.clone();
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
                        if send.try_send((Command::Apply(update), reply)).is_err() {
                            (503, "다른 설정을 처리 중입니다.")
                        } else {
                            match result.recv_timeout(Duration::from_secs(5)) {
                                Ok(Ok(_)) => (200, "설정을 적용했습니다."),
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
        server.fn_handler("/files", Method::Post, move |mut request| {
            if request.header("X-Eardrop-Setup") != Some(files_token.as_str()) {
                request.into_status_response(403)?;
                return Ok::<(), EspIOError>(());
            }
            let size = request.header("Content-Length").and_then(|s| s.parse::<usize>().ok());
            let Some(size) = size.filter(|size| (1..=1024).contains(size)) else {
                request.into_status_response(400)?;
                return Ok(());
            };
            let mut data = vec![0; size];
            use esp_idf_svc::io::Read;
            if request.read_exact(&mut data).is_err() {
                request.into_status_response(400)?;
                return Ok(());
            }
            let command = match serde_json::from_slice::<FilesRequest>(&data) {
                Ok(files) => Command::Files(files),
                Err(_) => {
                    request.into_status_response(400)?;
                    return Ok(());
                }
            };
            let (reply, result) = mpsc::channel();
            let result = if send_files.try_send((command, reply)).is_ok() {
                result.recv_timeout(Duration::from_secs(5)).unwrap_or(Err("SD 응답 시간 초과"))
            } else { Err("다른 작업을 처리 중입니다.") };
            let (status, body) = match result {
                Ok(value) => (200, value),
                Err(error) => (400, serde_json::json!({"error":error})),
            };
            request.into_response(status, None, &[("Content-Type", "application/json"), ("Cache-Control", "no-store")])?
                .write_all(body.to_string().as_bytes())?;
            Ok(())
        })?;
        let location = format!("http://{AP_IP}/");
        server.fn_handler("/*", Method::Get, move |request| {
            request.into_response(303, None, &[
                ("Location", location.as_str()), ("Cache-Control", "no-store"),
                ("Content-Type", "text/plain; charset=utf-8"),
            ])?.write_all(b"Open the Eardrop setup page.")?;
            Ok::<(), EspIOError>(())
        })?;
        screens.set(View::PhoneSetup { ssid, password });
        let until = Instant::now() + Duration::from_secs(300);
        let mut released = false;
        let mut packet = [0; 512];
        while Instant::now() < until {
            for _ in 0..4 {
                let Ok((length, peer)) = dns.recv_from(&mut packet) else { break; };
                if let Some(length) = crate::portal_dns::answer(&mut packet, length, AP_IP.octets()) {
                    let _ = dns.send_to(&packet[..length], peer);
                }
            }
            if let Ok((command, reply)) = receive.try_recv() {
                let (result, restart) = match command {
                    Command::Apply(update) => {
                        let result = device_setup::apply(update.time, update.settings.as_ref(), bus, root);
                        let restart = result.is_ok() && update.settings.is_some();
                        (result.map(|()| Value::Null), restart)
                    }
                    Command::Files(files) => {
                        let result = match files {
                            FilesRequest::List { after } => crate::sd_catalog::list(root, &after),
                            FilesRequest::Read { path, id, total, offset } =>
                                crate::sd_catalog::chunk(root, &path, &id, total, offset),
                            FilesRequest::Rename { path, id, title } => crate::sd_catalog::rename(root, &path, &id, &title),
                            FilesRequest::Delete { path, id } => crate::sd_catalog::delete(root, &path, &id),
                        };
                        (result.map_err(|_| "SD 파일 작업을 처리하지 못했습니다."), false)
                    }
                };
                let _ = reply.send(result);
                if restart {
                    FreeRtos::delay_ms(500);
                    return Ok(true);
                }
            }
            let (boot, pwr) = buttons.pressed();
            if released && (boot || pwr) { break; }
            released |= !boot && !pwr;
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
