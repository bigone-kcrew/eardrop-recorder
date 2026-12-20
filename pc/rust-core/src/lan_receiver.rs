//! Explicit TLS preview on one selected IPv4 address and one dedicated store.
use crate::{http::tls_config_from_pem, listener::Listener, receiver::Receiver};
use eardrop_storage_guard::AuthFile;
use serde_json::Value;
use std::{io, net::SocketAddrV4, path::Path, sync::Arc, time::Duration};

mod pairing;
#[cfg(windows)]
mod windows_acl;
pub(crate) use pairing::paired_device;
pub use pairing::{DeviceCredentials, PairingStore};

fn valid_bind(bind: SocketAddrV4) -> io::Result<()> {
    let ip = bind.ip();
    if ip.is_loopback() || ip.is_private() || ip.is_link_local() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "select a local IPv4 interface",
        ))
    }
}

pub struct LanReceiver {
    pub address: std::net::SocketAddr,
    listener: Listener,
}

impl LanReceiver {
    /// The caller owns a trusted local directory and supplies the TLS identity.
    /// Never pass legacy application directories or a public/wildcard address.
    pub fn start(
        root: &Path,
        bind: SocketAddrV4,
        cert_pem: &[u8],
        key_pem: &[u8],
    ) -> io::Result<Self> {
        valid_bind(bind)?;
        let tls = Arc::new(tls_config_from_pem(cert_pem, key_pem)?);
        let file = AuthFile::open(&root.join("tokens.json"))?;
        let tokens = serde_json::from_slice::<Value>(&file.read(1024 * 1024)?)?;
        let entries = tokens.as_array().ok_or(io::ErrorKind::InvalidData)?;
        if entries.is_empty()
            || entries.iter().any(|entry| {
                !matches!(entry["mode"].as_str(), Some("personal" | "meeting"))
                    || !entry["sha256"].as_str().is_some_and(|sha| {
                        sha.len() == 64
                            && sha
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    })
            })
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "valid paired token hashes required",
            ));
        }
        let recv = Arc::new(Receiver::open_dedicated_store(root)?);
        let listener = Listener::bind(recv, tls, bind.into(), 4, Duration::from_secs(30))?;
        Ok(Self {
            address: listener.address,
            listener,
        })
    }

    pub fn shutdown(self) {
        self.listener.shutdown();
    }
}
