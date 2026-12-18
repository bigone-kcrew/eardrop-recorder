//! Upload one recording using a fresh CA- or pin-verified TLS stream per
//! request from the board upload worker.
#![allow(dead_code)]
use crate::{pinned_tls, upload_http};
use eardrop_firmware_core::{
    upload_session::{Connection, Error as UploadError, Reply, Request, Transport},
    PinFailure,
};
use esp_idf_svc::hal::delay::FreeRtos;
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug)]
pub enum Error {
    Tls(pinned_tls::Error),
    Http(io::Error),
}

pub struct TlsTransport<'a> {
    pub host: &'a str,
    pub port: u16,
    pub base_path: &'a str,
    pub wav: &'a mut dyn crate::queue::WavInput,
    pub abort: &'a AtomicBool,
    pub on_progress: &'a mut dyn FnMut(u64, u64),
}
pub struct TlsConnection<'a> {
    tls: pinned_tls::Verified,
    abort: &'a AtomicBool,
    host: &'a str,
    port: u16,
    base_path: &'a str,
    wav: &'a mut dyn crate::queue::WavInput,
}
impl Connection for TlsConnection<'_> {
    type Error = Error;
    fn peer_sha256(&self) -> Option<&str> {
        self.tls.peer_sha256()
    }
    fn send(&mut self, token: &str, request: Request<'_>) -> Result<Reply, Error> {
        upload_http::send(
            &mut self.tls,
            self.wav,
            self.host,
            self.port,
            self.base_path,
            token,
            request,
            self.abort,
        )
        .map_err(Error::Http)
    }
}
impl Transport for TlsTransport<'_> {
    type Error = Error;
    type Connection<'a>
        = TlsConnection<'a>
    where
        Self: 'a;

    fn connect(&mut self, pin: &str) -> Result<TlsConnection<'_>, UploadError<Error>> {
        let tls = if pin.is_empty() {
            pinned_tls::connect_with_ca(self.host, self.port)
        } else {
            pinned_tls::connect(self.host, self.port, pin)
        }
        .map_err(|error| match error {
            pinned_tls::Error::Pin(failure) => UploadError::Pin(failure),
            pinned_tls::Error::InvalidPin => UploadError::Pin(PinFailure::Invalid),
            pinned_tls::Error::MissingCertificate => {
                UploadError::Pin(PinFailure::MissingCertificate)
            }
            other => UploadError::Network(Error::Tls(other)),
        })?;
        Ok(TlsConnection {
            tls,
            abort: self.abort,
            host: self.host,
            port: self.port,
            base_path: self.base_path,
            wav: self.wav,
        })
    }
    fn wait(&mut self, millis: u32) -> bool {
        let mut left = millis;
        while left > 0 && !self.aborted() {
            let step = left.min(50);
            FreeRtos::delay_ms(step);
            left -= step;
        }
        !self.aborted()
    }
    fn progress(&mut self, offset: u64, total: u64) { (self.on_progress)(offset, total); }
    fn aborted(&self) -> bool {
        self.abort.load(Ordering::Acquire)
    }
}
