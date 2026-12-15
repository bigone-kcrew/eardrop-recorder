use rusqlite::{Connection, OpenFlags};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Received {
    pub start_iso: String,
    pub mode: String,
    pub duration_s: f64,
    pub status: String,
    pub markers: Vec<f64>,
    recording_id: Option<String>,
}

impl Received {
    pub fn audio_path(&self, root: &Path) -> io::Result<PathBuf> {
        let rid = self
            .recording_id
            .as_deref()
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 64
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
            .ok_or(io::ErrorKind::InvalidData)?;
        if !matches!(self.mode.as_str(), "personal" | "meeting") {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mode_dir = root.join(&self.mode);
        for directory in mode_dir.ancestors() {
            if !plain_metadata(directory)?.is_dir() {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        // Derive the same path as the receiver. Never follow wav_path from SQLite.
        let audio = mode_dir.join(format!("{rid}.wav"));
        if !plain_metadata(&audio)?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(audio)
    }
}

fn plain_metadata(path: &Path) -> io::Result<fs::Metadata> {
    let info = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    if info.is_symlink() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(info)
}

/// Inspect the receiver's rollback-journal catalog without updating status or timestamps.
pub fn list(root: &Path) -> io::Result<Vec<Received>> {
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for directory in root.ancestors() {
        if !plain_metadata(directory)?.is_dir() {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    let db_path = root.join("catalog.sqlite3");
    if !plain_metadata(&db_path)?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    for name in ["catalog.sqlite3-wal", "catalog.sqlite3-shm"] {
        match fs::symlink_metadata(root.join(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
    match plain_metadata(&root.join("catalog.sqlite3-journal")) {
        Ok(info) if info.is_file() => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let db = Connection::open_with_flags(&db_path, flags).map_err(io::Error::other)?;
    db.busy_timeout(Duration::from_millis(250))
        .map_err(io::Error::other)?;
    let mut query = db
        .prepare(
            "SELECT start_iso, mode, duration_s, status,
                CASE WHEN json_valid(meta) THEN json_extract(meta, '$.recording_id') END,
                CASE WHEN json_valid(meta) THEN json_extract(meta, '$.markers') END
         FROM recordings ORDER BY start_iso DESC, rid LIMIT 1000",
        )
        .map_err(io::Error::other)?;
    let rows = query
        .query_map([], |row| {
            Ok(Received {
                start_iso: row.get(0)?,
                mode: row.get(1)?,
                duration_s: row.get(2)?,
                status: row.get(3)?,
                recording_id: row.get(4).unwrap_or(None),
                markers: row.get::<_, Option<String>>(5).ok().flatten()
                    .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok())
                    .into_iter().flatten().filter_map(|value| value.as_f64())
                    .filter(|time| time.is_finite() && *time >= 0.0).take(4096).collect(),
            })
        })
        .map_err(io::Error::other)?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_committed_wav_within_receiver_folder_without_changing_database() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("catalog.sqlite3");
        let audio = dir.path().join("personal/note.wav");
        std::fs::create_dir(audio.parent().unwrap()).unwrap();
        std::fs::write(&audio, b"synthetic").unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE recordings(rid TEXT PRIMARY KEY, mode TEXT, start_iso TEXT, duration_s REAL,
                                     wav_path TEXT, status TEXT, error TEXT, meta TEXT,
                                     out_dir TEXT DEFAULT '');",
        )
        .unwrap();
        for (id, meta, raw_path) in [
            ("note", "note", outside.path()),
            ("traversal", "../../private", outside.path()),
            ("missing", "missing", &audio),
        ] {
            conn.execute(
                "INSERT INTO recordings VALUES (?1, 'personal', '2026-01-01', 3.0, ?2, 'received', '', ?3, '')",
                rusqlite::params![id, raw_path.to_str().unwrap(), serde_json::json!({"recording_id": meta}).to_string()],
            )
            .unwrap();
        }
        drop(conn);
        let original_db = std::fs::read(&db).unwrap();

        let rows = list(dir.path()).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].audio_path(dir.path()).is_err());
        assert_eq!(rows[1].audio_path(dir.path()).unwrap(), audio);
        assert!(rows[2].audio_path(dir.path()).is_err());
        assert_eq!(std::fs::read(&db).unwrap(), original_db);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), dir.path().join("personal/missing.wav"))
                .unwrap();
            assert!(rows[0].audio_path(dir.path()).is_err());
        }
    }
}
