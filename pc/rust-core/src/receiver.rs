//! Experimental upload receiver for disposable fixtures, not production use.
//! Its mutex protects a single instance only; there is no cross-process lock,
//! HTTP/TLS endpoint, or protection against hostile filesystem links yet.
use crate::ingest::{authorize, classify_chunk, upload_id, AuthResult, ChunkResult};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}, sync::Mutex};

#[derive(Debug)]
pub struct Response { pub status: u16, pub body: Value }
fn response(status: u16, body: Value) -> Response { Response { status, body } }
fn err(status: u16, message: &str) -> Response { response(status, json!({"error":message})) }
fn internal() -> Response { err(503, "unavailable") }
fn valid_rid(s: &str) -> bool { !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') }
fn valid_uid(s: &str) -> bool { s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) }
fn valid_sha(s: &str) -> bool { s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) }
fn json_read(path: &Path) -> Option<Value> { serde_json::from_slice(&fs::read(path).ok()?).ok() }
fn json_write(path: &Path, val: &Value) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, val)?;
    temp.flush()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub struct Receiver { root: PathBuf, tokens: PathBuf, db: PathBuf, lock: Mutex<()> }
impl Receiver {
    pub fn new(root: PathBuf, tokens: PathBuf, db: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(root.join(".partial"))?;
        Ok(Self { root, tokens, db, lock: Mutex::new(()) })
    }
    /// Authenticate before an HTTP caller reads a request body.
    pub fn check(&self, mode: &str, token: &str) -> Option<Response> { self.auth(mode, token) }
    fn auth(&self, mode: &str, token: &str) -> Option<Response> {
        if mode != "personal" && mode != "meeting" { return Some(err(404,"not_found")); }
        if token.is_empty() { return Some(err(401,"unauthorized")); }
        let tokens = match fs::read(&self.tokens) {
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
    fn completed(&self, mode: &str, rid: &str) -> Option<(Value, u64)> {
        if !valid_rid(rid) { return None; }
        let dir = self.root.join(mode);
        let meta = json_read(&dir.join(format!("{rid}.json")))?;
        if !meta.is_object() { return None; }
        let size = fs::metadata(dir.join(format!("{rid}.wav"))).ok()?.len();
        Some((meta, size))
    }
    fn completed_by_uid(&self, mode: &str, uid: &str) -> Option<(String, Value, u64)> {
        if !valid_uid(uid) { return None; }
        for e in fs::read_dir(self.root.join(mode)).ok()?.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") { continue; }
            let rid = match p.file_stem().and_then(|s| s.to_str()) { Some(v) if valid_rid(v) => v, _ => continue };
            if upload_id(mode, rid) == uid {
                if let Some((meta, size)) = self.completed(mode, rid) { return Some((rid.to_owned(), meta, size)); }
            }
        }
        None
    }
    fn register(&self, mode: &str, rid: &str, meta: &Value) -> Result<(), ()> {
        let db = Connection::open_with_flags(&self.db, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| ())?;
        let alt = format!("{mode}-{rid}");
        let key2 = if alt.len() > 64 { format!("{mode}-{}", &format!("{:x}", Sha256::digest(rid.as_bytes()))[..32]) } else { alt };
        for key in [rid, key2.as_str()] {
            let existing = db.query_row("SELECT mode FROM recordings WHERE rid=?1", [key], |row| row.get::<_,String>(0));
            match existing {
                Ok(existing_mode) if existing_mode == mode => return Ok(()),
                Ok(_) => continue,
                Err(rusqlite::Error::QueryReturnedNoRows) => {},
                Err(_) => return Err(()),
            }
            let start = if meta.get("time_valid") == Some(&Value::Bool(false)) { meta.get("received_at") } else { meta.get("start") };
            let start = start.and_then(Value::as_str).or_else(|| meta.get("start").and_then(Value::as_str)).unwrap_or("");
            let duration = meta.get("duration_s").and_then(Value::as_f64).unwrap_or(0.0);
            let wav = self.root.join(mode).join(format!("{rid}.wav"));
            db.execute("INSERT INTO recordings (rid,mode,start_iso,duration_s,wav_path,status,error,meta,out_dir) VALUES (?1,?2,?3,?4,?5,'received','',?6,'')", params![key, mode, start, duration, wav.to_string_lossy().as_ref(), meta.to_string()]).map_err(|_| ())?;
            return Ok(());
        }
        Err(())
    }
    fn discard(&self, uid: &str) { let _ = fs::remove_file(self.state_path(uid)); let _ = fs::remove_file(self.part_path(uid)); }
    pub fn start(&self, mode: &str, token: &str, meta: &Value) -> Response {
        if let Some(e) = self.auth(mode, token) { return e; }
        let rid = match meta.get("recording_id").and_then(Value::as_str) { Some(s) if valid_rid(s) => s, _ => return err(400,"bad_meta") };
        let sha = match meta.get("sha256").and_then(Value::as_str) { Some(s) if valid_sha(s) => s.to_ascii_lowercase(), _ => return err(400,"bad_meta") };
        let total = match meta.get("total_bytes").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())) { Some(n) => n, _ => return err(400,"bad_meta") };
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
            // A crash can occur after moving the WAV but before saving done=true.
            if !self.part_path(&uid).exists() {
                if let Some((done_meta, size)) = self.completed(mode, rid) {
                    if done_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha { return err(409,"id_conflict"); }
                    if self.register(mode, rid, &done_meta).is_err() { return internal(); }
                    self.discard(&uid);
                    return response(200,json!({"upload_id":uid,"offset":size,"done":true}));
                }
            }
            let done = st.get("done").and_then(Value::as_bool).unwrap_or(false);
            let offset = if done { st.get("total").and_then(Value::as_u64).unwrap_or(0) } else { self.received(&uid) };
            return response(200,json!({"upload_id":uid,"offset":offset,"done":done}));
        }
        if let Some((done_meta, size)) = self.completed(mode, rid) {
            if done_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha { return err(409,"id_conflict"); }
            if self.register(mode, rid, &done_meta).is_err() { return internal(); }
            return response(200,json!({"upload_id":uid,"offset":size,"done":true}));
        }
        // Preserve an orphan or corrupted upload rather than truncating its bytes.
        if self.state_path(&uid).exists() || self.part_path(&uid).exists() { return internal(); }
        if fs::write(self.part_path(&uid), b"").is_err() { return internal(); }
        let st = json!({"mode":mode,"rid":rid,"sha256":sha,"total":total,"done":false,"meta":meta});
        if json_write(&self.state_path(&uid), &st).is_err() { return internal(); }
        response(200,json!({"upload_id":uid,"offset":0,"done":false}))
    }
    pub fn put(&self, mode: &str, token: &str, uid: &str, offset: u64, body: &[u8]) -> Response {
        if let Some(e) = self.auth(mode, token) { return e; }
        if body.len() >= 10*1024*1024 { return err(413,"too_large"); }
        let _guard = match self.lock.lock() { Ok(v) => v, Err(_) => return internal() };
        let st = match self.state(mode,uid) {
            Some(v) => v,
            None => return match self.completed_by_uid(mode,uid) { Some((_,_,n)) => response(200,json!({"received":n})), None => err(410,"gone") }
        };
        let total = match st.get("total").and_then(Value::as_u64) { Some(v) => v, None => return internal() };
        if st.get("done").and_then(Value::as_bool) == Some(true) { return response(200,json!({"received":total})); }
        let got = self.received(uid);
        match classify_chunk(got,total,offset,body.len() as u64) {
            ChunkResult::Append { received } => {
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
        let mut st = match self.state(mode,uid) {
            Some(v) => v,
            None => return match self.completed_by_uid(mode,uid) {
                Some((rid,meta,_)) if meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() == sha => {
                    if self.register(mode,&rid,&meta).is_err() { internal() } else { response(200,json!({"ok":true})) }
                },
                Some(_) => err(422,"sha256_mismatch"), None => err(410,"gone")
            }
        };
        let done = st.get("done").and_then(Value::as_bool).unwrap_or(false);
        if st.get("sha256").and_then(Value::as_str) != Some(sha.as_str()) {
            if !done { self.discard(uid); }
            return err(422,"sha256_mismatch");
        }
        let rid = match st.get("rid").and_then(Value::as_str) { Some(s) if valid_rid(s) => s.to_owned(), _ => return internal() };
        if !done && !self.part_path(uid).exists() {
            if let Some((completed_meta, _)) = self.completed(mode, &rid) {
                if completed_meta.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase() != sha {
                    return err(422,"sha256_mismatch");
                }
                if self.register(mode,&rid,&completed_meta).is_err() { return internal(); }
                self.discard(uid);
                return response(200,json!({"ok":true}));
            }
        }
        if done {
            let meta = match st.get("meta") { Some(v) => v, None => return internal() };
            return if self.register(mode,&rid,meta).is_err() { internal() } else { response(200,json!({"ok":true})) };
        }
        let got = self.received(uid);
        let total = match st.get("total").and_then(Value::as_u64) { Some(n) => n, None => return internal() };
        if got != total { return response(409,json!({"offset":got})); }
        let mut file = match fs::File::open(self.part_path(uid)) { Ok(f) => f, Err(_) => return internal() };
        let mut hasher = Sha256::new(); let mut buf = [0u8; 65536];
        loop { match file.read(&mut buf) { Ok(0) => break, Ok(n) => hasher.update(&buf[..n]), Err(_) => return internal() } }
        drop(file);
        if format!("{:x}",hasher.finalize()) != sha { self.discard(uid); return err(422,"sha256_mismatch"); }
        let dest = self.root.join(mode);
        if fs::create_dir_all(&dest).is_err() { return internal(); }
        let mut meta = match st.get("meta").cloned() { Some(Value::Object(v)) => Value::Object(v), _ => return internal() };
        meta["mode"] = json!(mode);
        if meta.get("time_valid") == Some(&Value::Bool(false)) && meta.get("received_at").is_none() {
            meta["received_at"] = json!(chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false));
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
