//! Build-only TLS adapter; never invoked by the scaffold.
//! Pinned TLS and HTTP request handling are deliberately unavailable until
//! peer DER verification on the same connection is implemented and tested.
#![allow(dead_code)]
use eardrop_firmware_core::upload_session::{Connection, Reply, Request, Transport};
use crate::pinned_tls;
use esp_idf_svc::hal::delay::FreeRtos;

#[derive(Debug)]
pub enum Error { UnsupportedPin, Tls(pinned_tls::Error), HttpUnavailable }
pub struct TlsTransport<'a> { pub host:&'a str, pub port:u16, pub abort:bool }
pub struct TlsConnection { _tls:pinned_tls::Verified }
impl Connection for TlsConnection {
    type Error=Error;
    fn peer_sha256(&self)->Option<&str> { None }
    fn send(&mut self,_token:&str,_request:Request<'_>)->Result<Reply,Error> {
        // No request is written, including no Authorization header.
        Err(Error::HttpUnavailable)
    }
}
impl Transport for TlsTransport<'_> {
    type Error=Error;
    type Connection<'a>=TlsConnection where Self:'a;
    fn connect(&mut self,pin_mode:bool)->Result<TlsConnection,Error> {
        // Fail before creating any socket when leaf DER cannot be retrieved.
        if pin_mode {return Err(Error::UnsupportedPin)}
        let tls = pinned_tls::connect_with_ca(self.host, self.port).map_err(Error::Tls)?;
        Ok(TlsConnection{_tls:tls})
    }
    fn wait(&mut self,millis:u32)->bool {
        let mut left=millis;
        while left>0 && !self.abort { let step=left.min(50); FreeRtos::delay_ms(step); left-=step; }
        !self.abort
    }
    fn aborted(&self)->bool { self.abort }
}
