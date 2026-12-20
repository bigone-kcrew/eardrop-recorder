//! Experimental upload receiver for disposable fixtures, not production use.
//! Normal construction is disabled: DB, token and recording paths are not yet
//! capability-secured. The feature-gated fixture constructor is not for use.
use crate::ingest::{authorize, classify_chunk, upload_id, AuthResult, ChunkResult};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}, sync::Mutex};

#[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))]
mod journal;
#[cfg(all(feature = "synthetic-receiver-tests", test))]
mod journal_tests;

const MAX_UPLOAD_BYTES: u64 = 1 << 30;
const MAX_PARTIAL_BYTES: u64 = 4 << 30;
const MAX_PARTIAL_COUNT: usize = 128;
const DISK_RESERVE: u64 = 64 << 20;
const MAX_STATE_BYTES: u64 = 1 << 20;

#[derive(Debug)]
pub struct Response { pub status: u16, pub body: Value }
fn response(status: u16, body: Value) -> Response { Response { status, body } }
fn err(status: u16, message: &str) -> Response { response(status, json!({"error":message})) }
fn internal() -> Response { err(503, "unavailable") }
pub(crate) fn valid_rid(s: &str) -> bool { !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') }
fn valid_uid(s: &str) -> bool { s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) }
fn valid_sha(s: &str) -> bool { s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) }
fn total_bytes(meta: &Value) -> Option<u64> {
    meta.get("total_bytes").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
}
fn disk_space_sufficient(available: u64, outstanding: u64, extra: u64) -> bool {
    outstanding.checked_add(extra).and_then(|n| n.checked_add(DISK_RESERVE)).is_some_and(|required| available >= required)
}

#[cfg(test)]
mod resource_tests {
    use super::{disk_space_sufficient, DISK_RESERVE};
    #[test]
    fn disk_budget_includes_pending_reservations_and_never_wraps() {
        assert!(!disk_space_sufficient(DISK_RESERVE + 9, 5, 5));
        assert!(disk_space_sufficient(DISK_RESERVE + 10, 5, 5));
        assert!(!disk_space_sufficient(u64::MAX, u64::MAX, 1));
    }
}
fn json_read(path: &Path) -> Option<Value> {
    let file = fs::File::open(path).ok()?;
    let mut data = Vec::new();
    file.take(MAX_STATE_BYTES + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > MAX_STATE_BYTES { return None; }
    serde_json::from_slice(&data).ok()
}
fn json_write(path: &Path, val: &Value) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, val)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn validate_db_paths(db: &Path) -> Result<(), ()> {
    // A static-link check helps fixture tests but is racy; it is not a
    // security boundary. SQLite's Windows VFS does not enforce NOFOLLOW.
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut path = db.as_os_str().to_owned();
        path.push(suffix);
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_file() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    const REPARSE_POINT: u32 = 0x400;
                    if meta.file_attributes() & REPARSE_POINT != 0 { return Err(()); }
                }
            }
            Err(e) if !suffix.is_empty() && e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(()),
        }
    }
    Ok(())
}

pub struct Receiver { root: PathBuf, tokens: eardrop_storage_guard::AuthFile, db: PathBuf, lock: Mutex<()>, _guard: eardrop_storage_guard::Guard, #[cfg(feature = "experimental-lan-receiver")] paired: bool, #[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))] journaled: bool }
impl Receiver {
    pub fn new(_root: PathBuf, _tokens: PathBuf, _db: PathBuf) -> std::io::Result<Self> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "receiver is not available until storage paths are secured"))
    }
    /// Disposable synthetic fixtures only. This does not secure filesystem paths.
    #[cfg(feature = "synthetic-receiver-tests")]
    pub fn new_for_synthetic_fixtures(root: PathBuf, tokens: PathBuf, db: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(root.join(".partial"))?;
        let guard = eardrop_storage_guard::Guard::acquire(&root)?;
        let tokens = eardrop_storage_guard::AuthFile::open(&tokens)?;
        Ok(Self { root, tokens, db, lock: Mutex::new(()), _guard: guard, #[cfg(feature = "experimental-lan-receiver")] paired: false, journaled: false })
    }
    #[cfg(feature = "experimental-lan-receiver")]
    pub(crate) fn enable_paired_registry(&mut self, registry: eardrop_storage_guard::AuthFile) {
        self.tokens = registry;
        self.paired = true;
    }

    /// Authenticate before an HTTP caller reads a request body.
    pub fn check(&self, mode: &str, token: &str) -> Option<Response> { self.auth(mode, token) }
    fn auth(&self, mode: &str, token: &str) -> Option<Response> {
        if mode != "personal" && mode != "meeting" { return Some(err(404,"not_found")); }
        if token.is_empty() { return Some(err(401,"unauthorized")); }
        let tokens = match self.tokens.read(1024 * 1024) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) { Ok(v) => v, Err(_) => return Some(internal()) },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!([]),
            Err(_) => return Some(internal()),
        };
        match authorize(mode, token, &tokens) {
            AuthResult::Allowed => None,
            AuthResult::Unauthorized => Some(err(401,"unauthorized")),
            AuthResult::Forbidden => Some(err(403,"forbidden")),
            AuthResult::NotFound => Some(err(404,"not_found")),
            AuthResult::Unavailable => Some(internal()),
        }
    }
    fn state_path(&self, uid: &str) -> PathBuf { self.root.join(".partial").join(format!("{uid}.json")) }
    fn part_path(&self, uid: &str) -> PathBuf { self.root.join(".partial").join(format!("{uid}.part")) }
    fn state(&self, mode: &str, uid: &str) -> Option<Value> {
        if !valid_uid(uid) { return None; }
        let st = json_read(&self.state_path(uid))?;
        if st.get("mode")?.as_str()? != mode { return None; }
        Some(st)
    }
    fn received(&self, uid: &str) -> u64 { fs::metadata(self.part_path(uid)).map(|m| m.len()).unwrap_or(0) }
    #[cfg(feature = "experimental-lan-receiver")]
    fn require_upload_owner(&self, mode: &str, token: &str, uid: &str) -> Option<Response> {
        if !self.paired { return None; }
        let registry = match self.tokens.read(1024 * 1024).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            Some(v) => v, None => return Some(internal()),
        };
        let Some(device) = crate::lan_receiver::paired_device(&registry, mode, token) else { return Some(err(401,"unauthorized")); };
        let meta = match self.state(mode, uid) {
            Some(state) => state["meta"].clone(),
            None => match self.completed_rid_by_uid(mode, uid) {
                Ok(Some(rid)) => match json_read(&self.root.join(mode).join(format!("{rid}.json"))) {
                    Some(v) => v, None => return Some(internal())
                },
                Ok(None) => return Some(err(410,"gone")), Err(()) => return Some(internal())
            }
        };
        if meta["device_id"].as_str() == Some(device) { None } else { Some(err(410,"gone")) }
    }

    fn completed(&self, mode: &str, rid: &str) -> Result<Option<(Value, u64)>, ()> {
        if !valid_rid(rid) { return Err(()); }
        let dir = self.root.join(mode);
        let meta_path = dir.join(format!("{rid}.json"));
        let wav_path = dir.join(format!("{rid}.wav"));
        let present = |path: &Path| match fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(()),
        };
        let wav_path = match (present(&meta_path)?, present(&wav_path)?) {
            (false, false) => return Ok(None),
            (true, true) => wav_path,
            (true, false) => {
                // A desktop deletion keeps the original audio in its recovery folder.
                let recovery = dir.join(".deleted");
                if !matches!(fs::symlink_metadata(&recovery), Ok(info) if info.file_type().is_dir()) {
                    return Err(());
                }
                let recovered = recovery.join(format!("{rid}.wav"));
                if !matches!(fs::symlink_metadata(&recovered), Ok(info) if info.file_type().is_file()) {
                    return Err(());
                }
                recovered
            }
            _ => return Err(()),
        };
        let meta = json_read(&meta_path).ok_or(())?;
        if !meta.is_object() || meta.get("recording_id").and_then(Value::as_str) != Some(rid) { return Err(()); }
        let expected_sha = meta.get("sha256").and_then(Value::as_str).filter(|sha| valid_sha(sha)).ok_or(())?;
        let expected_size = total_bytes(&meta).ok_or(())?;
        let mut file = fs::File::open(&wav_path).map_err(|_| ())?;
        if file.metadata().map_err(|_| ())?.len() != expected_size { return Err(()); }
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut read_size = 0u64;
        loop {
            let count = file.read(&mut buf).map_err(|_| ())?;
            if count == 0 { break; }
            read_size = read_size.checked_add(count as u64).ok_or(())?;
            hasher.update(&buf[..count]);
        }
        if read_size != expected_size || !format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected_sha) { return Err(()); }
        Ok(Some((meta, read_size)))
    }
    fn completed_rid_by_uid(&self, mode: &str, uid: &str) -> Result<Option<String>, ()> {
        if !valid_uid(uid) { return Ok(None); }
        let entries = match fs::read_dir(self.root.join(mode)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        for entry in entries {
            let e = entry.map_err(|_| ())?;
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") { continue; }
            let rid = match p.file_stem().and_then(|s| s.to_str()) { Some(v) if valid_rid(v) => v, _ => continue };
            if upload_id(mode, rid) == uid {
                return Ok(Some(rid.to_owned()));
            }
        }
        Ok(None)
    }
    fn completed_by_uid(&self, mode: &str, uid: &str) -> Result<Option<(String, Value, u64)>, ()> {
        let Some(rid) = self.completed_rid_by_uid(mode, uid)? else { return Ok(None) };
        Ok(self.completed(mode, &rid)?.map(|(meta, size)| (rid, meta, size)))
    }
    fn register(&self, mode: &str, rid: &str, meta: &Value) -> Result<(), ()> {
        validate_db_paths(&self.db)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let mut db = Connection::open_with_flags(&self.db, flags).map_err(|_| ())?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_| ())?;
        let alt = format!("{mode}-{rid}");
        let key2 = if alt.len() > 64 { format!("{mode}-{}", &format!("{:x}", Sha256::digest(rid.as_bytes()))[..32]) } else { alt };
        let wav = self.root.join(mode).join(format!("{rid}.wav"));
        let wav_path = wav.to_str().ok_or(())?;
        let digest = meta.get("sha256").and_then(Value::as_str).ok_or(())?;
        let mut available_key = None;
        for key in [rid, key2.as_str()] {
            let existing = tx.query_row("SELECT mode, wav_path, meta FROM recordings WHERE rid=?1", [key], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            });
            match existing {
                Ok((existing_mode, path, stored)) if existing_mode == mode => {
                    let stored: Value = serde_json::from_str(&stored).map_err(|_| ())?;
                    if stored.get("recording_id").and_then(Value::as_str).ok_or(())? != rid { continue; }
                    let stored_digest = stored.get("sha256").and_then(Value::as_str).ok_or(())?;
                    if Path::new(&path) != wav || !stored_digest.eq_ignore_ascii_case(digest) || total_bytes(&stored) != total_bytes(meta) {
                        return Err(());
                    }
                    return Ok(());
                }
                Ok(_) => continue,
                Err(rusqlite::Error::QueryReturnedNoRows) => { available_key.get_or_insert(key); },
                Err(_) => return Err(()),
            }
        }
        let key = available_key.ok_or(())?;
        let start = if meta.get("time_valid") == Some(&Value::Bool(false)) { meta.get("received_at") } else { meta.get("start") };
        let start = start.and_then(Value::as_str).or_else(|| meta.get("start").and_then(Value::as_str)).unwrap_or("");
        let duration = meta.get("duration_s").and_then(Value::as_f64).unwrap_or(0.0);
        tx.execute("INSERT INTO recordings (rid,mode,start_iso,duration_s,wav_path,status,error,meta,out_dir) VALUES (?1,?2,?3,?4,?5,'received','',?6,'')", params![key, mode, start, duration, wav_path, meta.to_string()]).map_err(|_| ())?;
        tx.commit().map_err(|_| ())
    }
    fn discard(&self, uid: &str) { let _ = fs::remove_file(self.state_path(uid)); let _ = fs::remove_file(self.part_path(uid)); }
    fn verify_file_digest(file: &mut fs::File, size: u64, digest: &str) -> Result<(), ()> {
        if file.metadata().map_err(|_| ())?.len() != size { return Err(()); }
        let mut hasher = Sha256::new(); let mut buf = [0u8; 65536]; let mut count = 0u64;
        loop {
            let n = file.read(&mut buf).map_err(|_| ())?; if n == 0 { break; }
            count = count.checked_add(n as u64).ok_or(())?;
            if count > size { return Err(()); }
            hasher.update(&buf[..n]);
        }
        if count != size || !format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(digest) { return Err(()); }
        Ok(())
    }
    // Fixture only: path races and directory sync are not yet secured.
    fn finish_quarantine(&self, uid: &str, state: &Value) -> Result<(), ()> {
        let digest = state.get("quarantine_sha256").and_then(Value::as_str).filter(|s| valid_sha(s)).ok_or(())?;
        let size = state.get("total").and_then(Value::as_u64).ok_or(())?;
        let dir = self.root.join(".quarantine");
        fs::create_dir_all(&dir).map_err(|_| ())?;
        if !fs::symlink_metadata(&dir).map_err(|_| ())?.file_type().is_dir() { return Err(()); }
        let target = dir.join(format!("{uid}-{digest}.bad"));
        let source = self.part_path(uid);
        match fs::OpenOptions::new().read(true).write(true).open(&source) {
            Ok(mut file) => {
                if !fs::symlink_metadata(&source).map_err(|_| ())?.file_type().is_file() { return Err(()); }
                Self::verify_file_digest(&mut file, size, digest)?;
                file.sync_all().map_err(|_| ())?;
                match fs::hard_link(&source, &target) {
                    Ok(()) => {},
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {},
                    Err(_) => return Err(()),
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(_) => return Err(()),
        }
        let meta = fs::symlink_metadata(&target).map_err(|_| ())?;
        if !meta.file_type().is_file() || meta.len() != size { return Err(()); }
        let mut file = fs::File::open(&target).map_err(|_| ())?;
        Self::verify_file_digest(&mut file, size, digest)?;
        match fs::remove_file(&source) { Ok(()) => {}, Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}, Err(_) => return Err(()) }
        fs::remove_file(self.state_path(uid)).map_err(|_| ())?;
        Ok(())
    }
    // Reject unknown or damaged partial data rather than reclaiming recordings.
    fn partial_usage(&self) -> Result<(usize, u64, u64), ()> {
        let mut entries = std::collections::HashMap::<String, (Option<u64>, Option<u64>)>::new();
        for entry in fs::read_dir(self.root.join(".partial")).map_err(|_| ())? {
            let entry = entry.map_err(|_| ())?;
            let path = entry.path();
            let uid = path.file_stem().and_then(|s| s.to_str()).filter(|s| valid_uid(s)).ok_or(())?;
            let info = entry.file_type().map_err(|_| ())?;
            if !info.is_file() { return Err(()); }
            let size = entry.metadata().map_err(|_| ())?.len();
            let pair = entries.entry(uid.to_owned()).or_default();
            match path.extension().and_then(|s| s.to_str()) {
                Some("part") if pair.1.is_none() => pair.1 = Some(size),
                Some("json") if pair.0.is_none() && size <= MAX_STATE_BYTES => {
                    let state = json_read(&path).ok_or(())?;
                    pair.0 = Some(state.get("total").and_then(Value::as_u64).ok_or(())?);
                }
                _ => return Err(()),
            }
            if entries.len() > MAX_PARTIAL_COUNT { return Err(()); }
        }
        let mut declared = 0u64; let mut used = 0u64;
        for (total, actual) in entries.values() {
            let (total, actual) = (total.ok_or(())?, actual.ok_or(())?);
            if actual > total { return Err(()); }
            declared = declared.checked_add(total).ok_or(())?;
            used = used.checked_add(actual).ok_or(())?;
        }
        Ok((entries.len(), declared, used))
    }
    pub fn start(&self, mode: &str, token: &str, meta: &Value) -> Response {
        if let Some(e) = self.auth(mode, token) { return e; }
        #[cfg(feature = "experimental-lan-receiver")]
        let scoped_meta;
        #[cfg(feature = "experimental-lan-receiver")]
        let meta = if self.paired {
            let Some(original) = meta["recording_id"].as_str().filter(|s| valid_rid(s)) else { return err(400, "bad_meta"); };
            let registry = match self.tokens.read(1024 * 1024).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                Some(v) => v, None => return internal(),
            };
            let Some(device) = crate::lan_receiver::paired_device(&registry, mode, token) else { return err(401, "unauthorized"); };
            let mut scoped = meta.clone();
            scoped["source_recording_id"] = json!(original);
            scoped["device_id"] = json!(device);
            scoped["recording_id"] = json!(format!("{:x}", Sha256::digest(format!("{device}/{original}").as_bytes())));
            scoped_meta = scoped;
            &scoped_meta
        } else { meta };
        let rid = match meta.get("recording_id").and_then(Value::as_str) { Some(s) if valid_rid(s) => s, _ => return err(400,"bad_meta") };
        let sha = match meta.get("sha256").and_then(Value::as_str) { Some(s) if valid_sha(s) => s.to_ascii_lowercase(), _ => return err(400,"bad_meta") };
        let total = match total_bytes(meta) { Some(n) => n, _ => return err(400,"bad_meta") };
        let _guard = match self.lock.lock() { Ok(v) => v, Err(_) => return internal() };
        let mut uid = upload_id(mode, rid);
        if let Ok(entries) = fs::read_dir(self.root.join(".partial")) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") { continue; }
                if let Some(st) = json_read(&p) {
                    if st.get("mode").and_then(Value::as_str) == Some(mode) && st.get("rid").and_then(Value::as_str) == Some(rid) {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) { if valid_uid(stem) { uid = stem.to_owned(); break; } }
                    }
                }
            }
        }
        if let Some(st) = self.state(mode, &uid) {
            if st.get("sha256").and_then(Value::as_str) != Some(sha.as_str()) { return err(409,"id_conflict"); }
            if st.get("total").and_then(Value::as_u64) != Some(total) { return err(409,"id_conflict"); }
            #[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))]
            if self.journaled && st.get("publishing") == Some(&Value::Bool(true)) {
                return match self.replay_publish(&uid, &st) {
                    Ok(()) => response(200,json!({"upload_id":uid,"offset":total,"done":true})), Err(()) => internal(),
                };
            }
            if st.get("quarantine_sha256").is_some() {
                if self.finish_quarantine(&uid, &st).is_err() { return internal(); }
            } else {
            // A crash can occur after moving the WAV but before saving done=true.
            let part_exists = self.part_path(&uid).exists();
            let done = st.get("done").and_then(Value::as_bool).unwrap_or(false);
            if !part_exists || done {
                if part_exists { return internal(); }
                let (done_meta, size) = match self.completed(mode, rid) {
                    Ok(Some(done)) => done,
                    _ => return internal(),
                };
                if size != total || done_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha { return err(409,"id_conflict"); }
                if self.register(mode, rid, &done_meta).is_err() { return internal(); }
                self.discard(&uid);
                return response(200,json!({"upload_id":uid,"offset":size,"done":true}));
            }
            let offset = self.received(&uid);
            return response(200,json!({"upload_id":uid,"offset":offset,"done":false}));
            }
        }
        let completed = match self.completed(mode, rid) { Ok(value) => value, Err(()) => return internal() };
        if let Some((done_meta, size)) = completed {
            if done_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha { return err(409,"id_conflict"); }
            if size != total { return err(409,"id_conflict"); }
            if self.register(mode, rid, &done_meta).is_err() { return internal(); }
            return response(200,json!({"upload_id":uid,"offset":size,"done":true}));
        }
        // Preserve an orphan or corrupted upload rather than truncating its bytes.
        if self.state_path(&uid).exists() || self.part_path(&uid).exists() { return internal(); }
        if total == 0 || total > MAX_UPLOAD_BYTES { return err(413,"too_large"); }
        let (count, declared, used) = match self.partial_usage() { Ok(v) => v, Err(()) => return internal() };
        if count >= MAX_PARTIAL_COUNT || declared.checked_add(total).map_or(true, |n| n > MAX_PARTIAL_BYTES) { return err(507,"storage_limit"); }
        let outstanding = match declared.checked_sub(used) { Some(n) => n, None => return internal() };
        match self._guard.available_bytes() { Ok(n) if disk_space_sufficient(n, outstanding, total) => {}, Ok(_) => return err(507,"storage_full"), Err(_) => return internal() }
        let st = json!({"mode":mode,"rid":rid,"sha256":sha,"total":total,"done":false,"meta":meta});
        match serde_json::to_vec(&st) { Ok(bytes) if bytes.len() as u64 <= MAX_STATE_BYTES => {}, _ => return err(413,"too_large") }
        if fs::write(self.part_path(&uid), b"").is_err() { return internal(); }
        if json_write(&self.state_path(&uid), &st).is_err() { return internal(); }
        response(200,json!({"upload_id":uid,"offset":0,"done":false}))
    }
    pub fn put(&self, mode: &str, token: &str, uid: &str, offset: u64, body: &[u8]) -> Response {
        if let Some(e) = self.auth(mode, token) { return e; }
        if body.len() >= 10*1024*1024 { return err(413,"too_large"); }
        let _guard = match self.lock.lock() { Ok(v) => v, Err(_) => return internal() };
        #[cfg(feature = "experimental-lan-receiver")]
        if let Some(e) = self.require_upload_owner(mode, token, uid) { return e; }
        let st = match self.state(mode,uid) {
            Some(v) => v,
            None => return match self.completed_by_uid(mode,uid) { Ok(Some((_,_,n))) => response(200,json!({"received":n})), Ok(None) => err(410,"gone"), Err(()) => internal() }
        };
        let total = match st.get("total").and_then(Value::as_u64) { Some(v) => v, None => return internal() };
        if st.get("done").and_then(Value::as_bool) == Some(true) {
            if self.part_path(uid).exists() { return internal(); }
            let rid = match st.get("rid").and_then(Value::as_str) { Some(rid) if valid_rid(rid) => rid, _ => return internal() };
            let (meta, size) = match self.completed(mode, rid) { Ok(Some(done)) => done, _ => return internal() };
            if size != total || meta.get("sha256").and_then(Value::as_str).map(|sha| sha.to_ascii_lowercase()) != st.get("sha256").and_then(Value::as_str).map(str::to_owned) { return internal(); }
            return response(200,json!({"received":size}));
        }
        let got = self.received(uid);
        match classify_chunk(got,total,offset,body.len() as u64) {
            ChunkResult::Append { received } => {
                match self._guard.available_bytes() { Ok(n) if disk_space_sufficient(n, 0, body.len() as u64) => {}, Ok(_) => return err(507,"storage_full"), Err(_) => return internal() }
                let mut f = match fs::OpenOptions::new().append(true).open(self.part_path(uid)) { Ok(f) => f, Err(_) => return internal() };
                if f.write_all(body).is_err() { return internal(); }
                response(200,json!({"received":received}))
            },
            ChunkResult::AlreadyReceived {received} => response(200,json!({"received":received})),
            ChunkResult::Conflict {offset} => response(409,json!({"offset":offset})),
            ChunkResult::BeyondTotal => err(400,"beyond_total"),
            ChunkResult::TooLarge => err(413,"too_large"),
        }
    }
    pub fn finish(&self, mode: &str, token: &str, uid: &str, sha: &str) -> Response {
        if let Some(e) = self.auth(mode, token) { return e; }
        let sha = sha.to_ascii_lowercase();
        let _guard = match self.lock.lock() { Ok(v) => v, Err(_) => return internal() };
        #[cfg(feature = "experimental-lan-receiver")]
        if let Some(e) = self.require_upload_owner(mode, token, uid) { return e; }
        let mut st = match self.state(mode,uid) {
            Some(v) => v,
            None => return match self.completed_by_uid(mode,uid) {
                Ok(Some((rid,meta,_))) if meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() == sha => {
                    if self.register(mode,&rid,&meta).is_err() { internal() } else { response(200,json!({"ok":true})) }
                },
                Ok(Some(_)) => err(422,"sha256_mismatch"), Ok(None) => err(410,"gone"), Err(()) => internal()
            }
        };
        #[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))]
        if self.journaled && st.get("publishing") == Some(&Value::Bool(true)) {
            if st["sha256"].as_str() != Some(sha.as_str()) { return err(422,"sha256_mismatch"); }
            return match self.replay_publish(uid, &st) { Ok(()) => response(200,json!({"ok":true})), Err(()) => internal() };
        }
        let done = st.get("done").and_then(Value::as_bool).unwrap_or(false);
        if st.get("sha256").and_then(Value::as_str) != Some(sha.as_str()) {
            return err(422,"sha256_mismatch");
        }
        let rid = match st.get("rid").and_then(Value::as_str) { Some(s) if valid_rid(s) => s.to_owned(), _ => return internal() };
        let part_exists = self.part_path(uid).exists();
        if !part_exists || done {
            if part_exists { return internal(); }
            let (completed_meta, size) = match self.completed(mode, &rid) {
                Ok(Some(done)) => done,
                _ => return internal(),
            };
            if st.get("total").and_then(Value::as_u64) != Some(size) { return internal(); }
            if completed_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha { return err(422,"sha256_mismatch"); }
            if self.register(mode,&rid,&completed_meta).is_err() { return internal(); }
            self.discard(uid);
            return response(200,json!({"ok":true}));
        }
        let got = self.received(uid);
        let total = match st.get("total").and_then(Value::as_u64) { Some(n) => n, None => return internal() };
        if got != total { return response(409,json!({"offset":got})); }
        let mut file = match fs::File::open(self.part_path(uid)) { Ok(f) => f, Err(_) => return internal() };
        let mut hasher = Sha256::new(); let mut buf = [0u8; 65536];
        loop { match file.read(&mut buf) { Ok(0) => break, Ok(n) => hasher.update(&buf[..n]), Err(_) => return internal() } }
        drop(file);
        let actual = format!("{:x}",hasher.finalize());
        if actual != sha {
            st["quarantine_sha256"] = json!(actual);
            if json_write(&self.state_path(uid), &st).is_err() { return internal(); }
            if self.finish_quarantine(uid, &st).is_err() { return internal(); }
            return err(422,"sha256_mismatch");
        }
        let dest = self.root.join(mode);
        if fs::create_dir_all(&dest).is_err() { return internal(); }
        let mut meta = match st.get("meta").cloned() { Some(Value::Object(v)) => Value::Object(v), _ => return internal() };
        meta["mode"] = json!(mode);
        if meta.get("time_valid") == Some(&Value::Bool(false)) && meta.get("received_at").is_none() {
            meta["received_at"] = json!(chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false));
        }
        #[cfg(any(feature = "synthetic-receiver-tests", feature = "experimental-lan-receiver"))]
        if self.journaled {
            st["meta"] = meta;
            st["publishing"] = json!(true);
            if json_write(&self.state_path(uid), &st).is_err() { return internal(); }
            #[cfg(test)] journal::checkpoint("intent");
            return match self.replay_publish(uid, &st) { Ok(()) => response(200,json!({"ok":true})), Err(()) => internal() };
        }
        if dest.join(format!("{rid}.wav")).exists() { return internal(); }
        if json_write(&dest.join(format!("{rid}.json")), &meta).is_err() { return internal(); }
        if fs::rename(self.part_path(uid),dest.join(format!("{rid}.wav"))).is_err() { return internal(); }
        st["done"] = json!(true);
        st["meta"] = meta.clone();
        if json_write(&self.state_path(uid), &st).is_err() { return internal(); }
        if self.register(mode,&rid,&meta).is_err() { return internal(); }
        self.discard(uid);
        response(200,json!({"ok":true}))
    }
}
