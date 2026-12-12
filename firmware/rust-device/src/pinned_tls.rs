//! Experimental pinned connection. Never called by the scaffold.
//! The custom TLS config affects only this session; CA connections are separate.
//! Real-device handshakes and peer certificate verification need field tests.
#![allow(dead_code)]
mod hostname;
use core::{ffi::c_void, ptr::NonNull};
use eardrop_firmware_core::{pin_check, PinFailure};
use esp_idf_svc::sys;

#[derive(Debug)]
pub enum Error {
    InvalidPin,
    Allocate,
    Handshake,
    MissingCertificate,
    Hash,
    Pin(PinFailure),
}
struct Pending {
    raw: NonNull<sys::esp_tls>,
}
pub struct Verified {
    pending: Pending,
    peer_hex: Option<[u8; 64]>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        unsafe {
            sys::esp_tls_conn_destroy(self.raw.as_ptr());
        }
    }
}
// Called only by the config belonging to this individual pin-mode session.
// No application bytes are exposed until the post-handshake DER check passes.
unsafe extern "C" fn pinned_attach(config: *mut c_void) -> sys::esp_err_t {
    if config.is_null() {
        return -1;
    }
    unsafe {
        sys::mbedtls_ssl_conf_authmode(config.cast::<sys::mbedtls_ssl_config>(), 0);
    }
    0
}
// ESP-IDF also uses host as a C string while logging and connecting. Keep the
// CString alive for the whole synchronous call in both trust modes.
fn handshake(host: &str, port: u16, config: &sys::esp_tls_cfg) -> Result<Pending, Error> {
    let (host, hostlen) = hostname::for_esp_tls(host).ok_or(Error::Handshake)?;
    let raw = NonNull::new(unsafe { sys::esp_tls_init() }).ok_or(Error::Allocate)?;
    let pending = Pending { raw };
    let connected = unsafe {
        sys::esp_tls_conn_new_sync(
            host.as_ptr(),
            hostlen,
            i32::from(port),
            config,
            raw.as_ptr(),
        )
    };
    if connected != 1 {
        return Err(Error::Handshake);
    }
    Ok(pending)
}

pub fn connect_with_ca(host: &str, port: u16) -> Result<Verified, Error> {
    let mut config: sys::esp_tls_cfg = Default::default();
    config.crt_bundle_attach = Some(sys::esp_crt_bundle_attach);
    config.skip_common_name = false;
    config.is_plain_tcp = false;
    config.timeout_ms = 30_000;
    let pending = handshake(host, port, &config)?;
    Ok(Verified {
        pending,
        peer_hex: None,
    })
}

pub fn connect(host: &str, port: u16, pin: &str) -> Result<Verified, Error> {
    if pin.is_empty() || eardrop_firmware_core::pin_normalize(pin).is_none() {
        return Err(Error::InvalidPin);
    }
    let mut config: sys::esp_tls_cfg = Default::default();
    config.crt_bundle_attach = Some(pinned_attach);
    config.timeout_ms = 30_000;
    let pending = handshake(host, port, &config)?;
    let raw = pending.raw;
    let ssl =
        unsafe { sys::esp_tls_get_ssl_context(raw.as_ptr()) }.cast::<sys::mbedtls_ssl_context>();
    if ssl.is_null() {
        return Err(Error::MissingCertificate);
    }
    let cert = unsafe { sys::mbedtls_ssl_get_peer_cert(ssl) };
    if cert.is_null() {
        return Err(Error::MissingCertificate);
    }
    // The DER belongs to the session. Hash it before any further TLS API call.
    let der = unsafe { &(*cert).raw };
    if der.p.is_null() || der.len == 0 {
        return Err(Error::MissingCertificate);
    }
    let mut hash = [0u8; 32];
    if unsafe { sys::mbedtls_sha256(der.p, der.len, hash.as_mut_ptr(), 0) } != 0 {
        return Err(Error::Hash);
    }
    let mut hex = [0u8; 64];
    let digits = b"0123456789abcdef";
    for (i, b) in hash.into_iter().enumerate() {
        hex[i * 2] = digits[(b >> 4) as usize];
        hex[i * 2 + 1] = digits[(b & 15) as usize];
    }
    let computed = core::str::from_utf8(&hex).map_err(|_| Error::Hash)?;
    let result = pin_check(pin, computed);
    if result != PinFailure::None {
        return Err(Error::Pin(result));
    }
    Ok(Verified {
        pending,
        peer_hex: Some(hex),
    })
}
impl Verified {
    pub fn peer_sha256(&self) -> Option<&str> {
        self.peer_hex
            .as_ref()
            .and_then(|hex| core::str::from_utf8(hex).ok())
    }
}
impl std::io::Read for Verified {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = unsafe {
            sys::esp_tls_conn_read(
                self.pending.raw.as_ptr(),
                out.as_mut_ptr().cast(),
                out.len(),
            )
        };
        usize::try_from(n).map_err(|_| std::io::Error::other("TLS read failed"))
    }
}
impl std::io::Write for Verified {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = unsafe {
            sys::esp_tls_conn_write(
                self.pending.raw.as_ptr(),
                bytes.as_ptr().cast(),
                bytes.len(),
            )
        };
        usize::try_from(n).map_err(|_| std::io::Error::other("TLS write failed"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
