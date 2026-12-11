//! Single-owner SQLite experiment, strictly for disposable synthetic fixtures.
//! Advisory locking is not an OS access boundary. Never attach to a listener.
use eardrop_storage_guard::Guard;
use rusqlite::{Connection, OpenFlags};
use std::{fs, io, path::Path, time::Duration};

/// Owns one database connection and the cooperative directory lock until drop.
pub struct SyntheticStorage {
    connection: Connection,
    _guard: Guard,
}

impl SyntheticStorage {
    pub fn open(root: &Path) -> io::Result<Self> {
        let guard = Guard::acquire(root)?;
        // Static preflight is deliberately not claimed to prevent races.
        for name in ["catalog.sqlite3", "catalog.sqlite3-wal", "catalog.sqlite3-shm", "catalog.sqlite3-journal"] {
            match fs::symlink_metadata(root.join(name)) {
                Ok(m) if !m.file_type().is_file() => return Err(io::ErrorKind::InvalidData.into()),
                Ok(_) => {},
                Err(e) if e.kind() == io::ErrorKind::NotFound => {},
                Err(e) => return Err(e),
            }
        }
        let db = root.join("catalog.sqlite3");
        match guard.create("catalog.sqlite3", &[]) {
            Ok(()) => {},
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {},
            Err(e) => return Err(e),
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let connection = Connection::open_with_flags(db, flags).map_err(|_| io::Error::other("fixture database unavailable"))?;
        connection.busy_timeout(Duration::from_secs(1)).map_err(|_| io::Error::other("fixture database unavailable"))?;
        let mode: String = connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
            .map_err(|_| io::Error::other("fixture database unavailable"))?;
        if mode != "wal" { return Err(io::Error::other("WAL unavailable")); }
        Ok(Self { connection, _guard: guard })
    }

    pub fn connection(&self) -> &Connection { &self.connection }
}
