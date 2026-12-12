//! Read-only inspection of the existing Eardrop PC data layout.
//! This is an experimental compatibility probe, not a replacement backend.
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fmt, fs, path::Path};

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub recordings: u64,
    pub tokens: usize,
    pub ui_port: u16,
    pub certificate_sha256: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InspectError(&'static str);
impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.0) }
}
impl std::error::Error for InspectError {}

fn read_json(path: &Path, name: &'static str) -> Result<Value, InspectError> {
    let bytes = fs::read(path).map_err(|_| InspectError(name))?;
    serde_json::from_slice(&bytes).map_err(|_| InspectError(name))
}

/// Reads existing files only. Error messages contain no paths or file contents.
pub fn inspect(root: &Path) -> Result<Summary, InspectError> {
    let settings = read_json(&root.join("settings.json"), "settings unavailable or invalid")?;
    let settings = settings.as_object().ok_or(InspectError("settings invalid"))?;
    let ui_port = match settings.get("ui_port") {
        None => 8765,
        Some(v) => v.as_u64().filter(|n| (1..=65535).contains(n))
            .ok_or(InspectError("invalid ui_port"))? as u16,
    };
    let tokens = read_json(&root.join("tokens.json"), "tokens unavailable or invalid")?;
    let tokens = tokens.as_array().filter(|items| items.iter().all(Value::is_object))
        .ok_or(InspectError("tokens invalid"))?.len();
    if !root.join("tls/server.key").is_file() {
        return Err(InspectError("TLS key unavailable"));
    }
    let pem = fs::read_to_string(root.join("tls/server.crt"))
        .map_err(|_| InspectError("TLS certificate unavailable"))?;
    let payload = pem.trim().strip_prefix("-----BEGIN CERTIFICATE-----")
        .and_then(|s| s.strip_suffix("-----END CERTIFICATE-----"))
        .ok_or(InspectError("invalid TLS certificate"))?;
    let encoded: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let der = STANDARD.decode(encoded).map_err(|_| InspectError("invalid TLS certificate"))?;
    if der.is_empty() { return Err(InspectError("invalid TLS certificate")); }
    let certificate_sha256 = format!("{:x}", Sha256::digest(&der));
    let db = Connection::open_with_flags(root.join("library.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| InspectError("library unavailable"))?;
    let recordings: u64 = db.query_row("SELECT COUNT(*) FROM recordings", [], |row| row.get(0))
        .map_err(|_| InspectError("library invalid"))?;
    Ok(Summary { recordings, tokens, ui_port, certificate_sha256 })
}

pub mod ingest;
pub mod receiver;
pub mod http;
pub mod merge;
pub mod minutes;
pub mod llm;
pub mod recordings;
pub use recordings::list_recordings;
pub mod audio;
#[cfg(feature = "synthetic-receiver-tests")]
pub mod synthetic_storage;
#[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))]
#[path = "synthetic_listener.rs"]
mod listener;
#[cfg(feature = "synthetic-receiver-tests")]
pub mod synthetic_listener {
    pub use crate::listener::Listener as SyntheticListener;
}
#[cfg(feature = "experimental-lan-receiver")]
pub mod lan_receiver;
