//! Synthetic, single-owner publication in a dedicated, trusted local directory.
use super::*;
use std::io;

fn regular_file(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
            Ok(true)
        }
        Ok(_) => Err(io::ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
pub(super) fn checkpoint(phase: &str) {
    if std::env::var("EARDROP_TEST_PHASE").as_deref() == Ok(phase) {
        if let Some(dir) = std::env::var_os("EARDROP_TEST_STORE") {
            fs::write(Path::new(&dir).join("ready"), phase).unwrap();
            loop {
                std::thread::park();
            }
        }
    }
}

impl Receiver {
    /// The supplied root must be an existing, private, disposable local directory.
    /// Only this experimental receiver may write it.
    #[cfg(feature = "synthetic-receiver-tests")]
    pub fn new_for_synthetic_store(root: &Path) -> io::Result<Self> {
        Self::open_dedicated_store(root)
    }

    pub(crate) fn open_dedicated_store(root: &Path) -> io::Result<Self> {
        let guard = eardrop_storage_guard::Guard::acquire(root)?;
        Self::open_locked_store(root, guard)
    }

    pub(crate) fn open_locked_store(root: &Path, guard: eardrop_storage_guard::Guard) -> io::Result<Self> {
        let partial = root.join(".partial");
        match fs::create_dir(&partial) {
            Ok(()) => {}
            Err(e)
                if e.kind() == io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&partial)?.file_type().is_dir() => {}
            Err(e) => return Err(e),
        }
        let db = root.join("catalog.sqlite3");
        match guard.create("catalog.sqlite3", &[]) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        validate_db_paths(&db).map_err(|_| io::ErrorKind::InvalidData)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let catalog = Connection::open_with_flags(&db, flags).map_err(io::Error::other)?;
        catalog
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS recordings (
            rid TEXT PRIMARY KEY, mode TEXT, start_iso TEXT, duration_s REAL, wav_path TEXT,
            status TEXT, error TEXT, meta TEXT, out_dir TEXT DEFAULT '')",
            )
            .map_err(io::Error::other)?;
        drop(catalog);
        let receiver = Self {
            root: root.to_path_buf(),
            db,
            tokens: eardrop_storage_guard::AuthFile::open(&root.join("tokens.json"))?,
            lock: Mutex::new(()),
            _guard: guard,
            #[cfg(feature = "experimental-lan-receiver")]
            paired: false,
            journaled: true,
        };
        for item in fs::read_dir(partial)? {
            let path = item?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let uid = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|uid| valid_uid(uid))
                .ok_or(io::ErrorKind::InvalidData)?;
            if !regular_file(&path)? {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let state = json_read(&path).ok_or(io::ErrorKind::InvalidData)?;
            if state.get("publishing") == Some(&Value::Bool(true)) {
                receiver
                    .replay_publish(uid, &state)
                    .map_err(|_| io::Error::other("unable to recover recording"))?;
            }
        }
        Ok(receiver)
    }

    /// Replay by checking durable artifacts. Keep the intent and any originals on conflict.
    pub(super) fn replay_publish(&self, uid: &str, state: &Value) -> Result<(), ()> {
        let mode = state["mode"]
            .as_str()
            .filter(|m| matches!(*m, "personal" | "meeting"))
            .ok_or(())?;
        let rid = state["rid"].as_str().filter(|r| valid_rid(r)).ok_or(())?;
        let total = state["total"]
            .as_u64()
            .filter(|n| (1..=MAX_UPLOAD_BYTES).contains(n))
            .ok_or(())?;
        let sha = state["sha256"]
            .as_str()
            .filter(|s| valid_sha(s))
            .ok_or(())?;
        let meta = &state["meta"];
        if upload_id(mode, rid) != uid
            || meta["recording_id"].as_str() != Some(rid)
            || meta["mode"].as_str() != Some(mode)
            || !meta["sha256"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(sha))
            || total_bytes(meta) != Some(total)
        {
            return Err(());
        }
        let dest = self.root.join(mode);
        if !fs::symlink_metadata(&dest)
            .map_err(|_| ())?
            .file_type()
            .is_dir()
        {
            return Err(());
        }
        let part = self.part_path(uid);
        let wav = dest.join(format!("{rid}.wav"));
        let json = dest.join(format!("{rid}.json"));
        let has_part = regular_file(&part).map_err(|_| ())?;
        if has_part {
            let mut file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&part)
                .map_err(|_| ())?;
            Self::verify_file_digest(&mut file, total, sha)?;
            file.sync_all().map_err(|_| ())?;
        }
        if regular_file(&wav).map_err(|_| ())? {
            let mut file = fs::File::open(&wav).map_err(|_| ())?;
            Self::verify_file_digest(&mut file, total, sha)?;
        } else if !has_part {
            return Err(());
        }
        if regular_file(&json).map_err(|_| ())? {
            if json_read(&json).as_ref() != Some(meta) {
                return Err(());
            }
        } else {
            let mut tmp = tempfile::NamedTempFile::new_in(&dest).map_err(|_| ())?;
            serde_json::to_writer(&mut tmp, meta).map_err(|_| ())?;
            tmp.as_file().sync_all().map_err(|_| ())?;
            tmp.persist_noclobber(&json).map_err(|_| ())?;
        }
        #[cfg(test)]
        checkpoint("metadata");
        if !regular_file(&wav).map_err(|_| ())? {
            fs::hard_link(&part, &wav).map_err(|_| ())?;
        }
        #[cfg(test)]
        checkpoint("wav");
        self.register(mode, rid, meta)?;
        #[cfg(test)]
        checkpoint("registered");
        if has_part {
            fs::remove_file(&part).map_err(|_| ())?;
        }
        #[cfg(test)]
        checkpoint("part_removed");
        fs::remove_file(self.state_path(uid)).map_err(|_| ())?;
        #[cfg(test)]
        checkpoint("journal_removed");
        Ok(())
    }
}
