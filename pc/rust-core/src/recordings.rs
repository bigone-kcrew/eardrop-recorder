//! Read existing recordings without opening the database for writes.
use crate::InspectError;
use rusqlite::{Connection, OpenFlags};
use std::{env, ffi::OsString, path::{Path, PathBuf}};

#[derive(Debug, PartialEq)]
pub struct Recording {
    pub start_iso: String,
    pub mode: String,
    pub duration_s: f64,
    pub status: String,
}

/// Determine the same path as Python `paths.data_dir`, without creating it.
pub fn data_dir() -> Result<PathBuf, InspectError> {
    if let Some(value) = env::var_os("EARDROP_DATA").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(value));
    }
    if cfg!(windows) {
        if let Some(value) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(value).join("eardrop-pc"));
        }
        let home = env::var_os("USERPROFILE").filter(|v| !v.is_empty()).or_else(|| {
            let mut drive = env::var_os("HOMEDRIVE")?;
            drive.push(env::var_os("HOMEPATH")?);
            Some(drive)
        }).ok_or(InspectError("home unavailable"))?;
        Ok(PathBuf::from(home).join("AppData/Local/eardrop-pc"))
    } else {
        let home = env::var_os("HOME").filter(|v| !v.is_empty())
            .ok_or(InspectError("home unavailable"))?;
        Ok(PathBuf::from(home).join(".local/share/eardrop-pc"))
    }
}

/// SQLite immutable mode cannot observe pending journals; reject those files.
/// Close the other PC application before opening this one.
pub fn list_recordings(root: &Path) -> Result<Vec<Recording>, InspectError> {
    let path = root.join("library.db");
    for suffix in ["-wal", "-journal"] {
        let mut name = OsString::from("library.db");
        name.push(suffix);
        if root.join(name).exists() { return Err(InspectError("library has pending changes")); }
    }
    let absolute = if path.is_absolute() { path } else {
        env::current_dir().map_err(|_| InspectError("library unavailable"))?.join(path)
    };
    let mut uri = url::Url::from_file_path(absolute).map_err(|_| InspectError("library unavailable"))?;
    uri.set_query(Some("mode=ro&immutable=1"));
    let db = Connection::open_with_flags(uri.as_str(), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)
        .map_err(|_| InspectError("library unavailable"))?;
    let mut stmt = db.prepare("SELECT COALESCE(start_iso,''), COALESCE(mode,''), COALESCE(duration_s,0), COALESCE(status,'') FROM recordings ORDER BY start_iso DESC, rid")
        .map_err(|_| InspectError("library invalid"))?;
    let rows = stmt.query_map([], |r| Ok(Recording {start_iso:r.get(0)?, mode:r.get(1)?, duration_s:r.get(2)?, status:r.get(3)?}))
        .map_err(|_| InspectError("library invalid"))?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|_| InspectError("library invalid"))
}
