//! Experimental pinned connection. Never called by the scaffold.
//! The custom TLS config affects only this session; CA connections are separate.
//! HTTP integration and real-device validation are not implemented.
#![allow(dead_code)]
mod hostname;
use core::{ffi::c_void, ptr::NonNull};
use eardrop_firmware_core::{pin_check, PinFailure};
use esp_idf_svc::sys;

#[derive(Debug)]
pub enum Error { InvalidPin, Allocate, Handshake, MissingCertificate, Hash, Pin(PinFailure), Write }
struct Pending { raw:NonNull<sys::esp_tls> }
pub struct Verified { pending:Pending }
impl Drop for Pending {
    fn drop(&mut self) { unsafe { sys::esp_tls_conn_destroy(self.raw.as_ptr()); } }
}
// Called only by the config belonging to this individual pin-mode session.
// No application bytes are exposed until the post-handshake DER check passes.
unsafe extern "C" fn pinned_attach(config:*mut c_void)->sys::esp_err_t {
    if config.is_null() {return -1;}
    unsafe { sys::mbedtls_ssl_conf_authmode(config.cast::<sys::mbedtls_ssl_config>(), 0); }
    0
}
// ESP-IDF also uses host as a C string while logging and connecting. Keep the
// CString alive for the whole synchronous call in both trust modes.
fn handshake(host: &str, port: u16, config: &sys::esp_tls_cfg) -> Result<Pending, Error> {
    let (host, hostlen) = hostname::for_esp_tls(host).ok_or(Error::Handshake)?;
    let raw = NonNull::new(unsafe { sys::esp_tls_init() }).ok_or(Error::Allocate)?;
    let pending = Pending { raw };
    let connected = unsafe {
        sys::esp_tls_conn_new_sync(host.as_ptr(), hostlen, i32::from(port), config, raw.as_ptr())
    };
    if connected != 1 { return Err(Error::Handshake); }
    Ok(pending)
}

pub fn connect_with_ca(host: &str, port: u16) -> Result<Verified, Error> {
    let mut config: sys::esp_tls_cfg = Default::default();
    config.crt_bundle_attach = Some(sys::esp_crt_bundle_attach);
    config.skip_common_name = false;
    config.is_plain_tcp = false;
    config.timeout_ms = 30_000;
    let pending = handshake(host, port, &config)?;
    Ok(Verified { pending })
}

pub fn connect(host:&str,port:u16,pin:&str)->Result<Verified,Error> {
    if pin.is_empty() || eardrop_firmware_core::pin_normalize(pin).is_none() {return Err(Error::InvalidPin)}
    let mut config:sys::esp_tls_cfg=Default::default();
    config.crt_bundle_attach=Some(pinned_attach);
    config.timeout_ms=30_000;
    let pending=handshake(host,port,&config)?;
    let raw=pending.raw;
    let ssl=unsafe {sys::esp_tls_get_ssl_context(raw.as_ptr())}.cast::<sys::mbedtls_ssl_context>();
    if ssl.is_null() {return Err(Error::MissingCertificate)}
    let cert=unsafe {sys::mbedtls_ssl_get_peer_cert(ssl)};
    if cert.is_null() {return Err(Error::MissingCertificate)}
    // The DER belongs to the session. Hash it before any further TLS API call.
    let der=unsafe {&(*cert).raw};
    if der.p.is_null() || der.len==0 {return Err(Error::MissingCertificate)}
    let mut hash=[0u8;32];
    if unsafe {sys::mbedtls_sha256(der.p,der.len,hash.as_mut_ptr(),0)}!=0 {return Err(Error::Hash)}
    let mut hex=[0u8;64]; let digits=b"0123456789abcdef";
    for (i,b) in hash.into_iter().enumerate() {hex[i*2]=digits[(b>>4) as usize];hex[i*2+1]=digits[(b&15) as usize];}
    let computed=core::str::from_utf8(&hex).map_err(|_|Error::Hash)?;
    let result=pin_check(pin,computed);
    if result!=PinFailure::None {return Err(Error::Pin(result))}
    Ok(Verified{pending})
}
impl Verified {
    pub fn write(&mut self,bytes:&[u8])->Result<usize,Error> {
        let n=unsafe {sys::esp_tls_conn_write(self.pending.raw.as_ptr(),bytes.as_ptr().cast(),bytes.len())};
        if n<0 {Err(Error::Write)} else {Ok(n as usize)}
    }
}
