use crate::queue;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::{self, Read, Seek, SeekFrom}, path::Path, sync::atomic::AtomicBool};

pub const PAGE_SIZE: usize = 12;

pub fn list(root: &Path, after: &str) -> io::Result<Value> {
    let mut files = BTreeMap::new();
    queue::scan_recordings(root, &AtomicBool::new(false), |base| {
        if base.as_str() <= after { return Ok(()); }
        let wav = root.join(format!("{base}.wav"));
        let size = fs::metadata(wav)?.len();
        let mut raw = Vec::new();
        fs::File::open(root.join(format!("{base}.json")))?.take(65537).read_to_end(&mut raw)?;
        if raw.len() > 65536 { return Ok(()); }
        let Ok(meta) = serde_json::from_slice::<Value>(&raw) else { return Ok(()); };
        let Some(id) = meta["recording_id"].as_str().filter(|id| valid_id(id)) else { return Ok(()); };
        let Some(mode @ ("personal" | "meeting")) = meta["mode"].as_str() else { return Ok(()); };
        let state = if root.join(format!("{base}.conflict")).try_exists()? { "conflict" }
            else if root.join(format!("{base}.sent")).try_exists()? { "sent" } else { "pending" };
        let title = file_title(root, &base).unwrap_or_else(|| meta["title"].as_str().filter(|s| s.len() <= 160).unwrap_or("").to_owned());
        let date = meta["start"].as_str().filter(|s| s.len() <= 40).unwrap_or("");
        let mut source_markers = meta["markers"].as_array().into_iter().flatten().filter_map(Value::as_u64);
        let markers: Vec<_> = source_markers.by_ref().take(64).collect();
        let markers_truncated = source_markers.next().is_some();
        files.insert(base.clone(), json!({"path":base,"id":id,"mode":mode,"date":date,"title":title,
            "duration":meta["duration_s"].as_f64().unwrap_or_default(),"bytes":size,"state":state,"markers":markers,"markers_truncated":markers_truncated}));
        if files.len() > PAGE_SIZE + 1 { files.pop_last(); }
        Ok(())
    })?;
    let next = (files.len() > PAGE_SIZE).then(|| files.keys().nth(PAGE_SIZE - 1).unwrap().clone());
    let recordings: Vec<_> = files.into_values().take(PAGE_SIZE).collect();
    Ok(json!({"recordings":recordings,"next":next}))
}

pub fn chunk(root: &Path, base: &str, id: &str, total: u64, offset: u64) -> io::Result<Value> {
    read_meta(root, base, id)?;
    let name = format!("{base}.wav");
    let mut wav = fs::File::open(root.join(name))?;
    if wav.metadata()?.len() != total || offset >= total {
        return Err(io::ErrorKind::InvalidData.into());
    }
    wav.seek(SeekFrom::Start(offset))?;
    let mut block = vec![0; (total - offset).min(4096) as usize];
    wav.read_exact(&mut block)?;
    use std::fmt::Write;
    let mut data = String::with_capacity(block.len() * 2);
    for byte in block { write!(data, "{byte:02x}").unwrap(); }
    Ok(json!({"offset":offset,"hex":data}))
}

fn read_meta(root: &Path, base: &str, id: &str) -> io::Result<Value> {
    if !valid_id(id) || !eardrop_firmware_core::storage_name::valid_recording_path(&format!("{base}.wav")) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut raw = Vec::new();
    fs::File::open(root.join(format!("{base}.json")))?.take(65537).read_to_end(&mut raw)?;
    let meta: Value = serde_json::from_slice(&raw).map_err(|_| io::ErrorKind::InvalidData)?;
    if raw.len() > 65536 || meta["recording_id"].as_str() != Some(id) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(meta)
}

pub fn rename(root: &Path, base: &str, id: &str, title: &str) -> io::Result<Value> {
    if title.len() > 160 || title.chars().any(char::is_control) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    read_meta(root, base, id)?;
    let path = root.join(format!("{base}.title"));
    let temp = root.join(format!("{base}.title.tmp"));
    let backup = root.join(format!("{base}.title.bak"));
    use std::io::Write;

    if backup.try_exists()? {
        if path.try_exists()? { fs::remove_file(&backup)?; }
        else { fs::rename(&backup, &path)?; }
    }
    let mut file = fs::File::create(&temp)?;
    file.write_all(title.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if path.try_exists()? { fs::rename(&path, &backup)?; }
    if let Err(error) = fs::rename(&temp, &path) {
        let _ = fs::rename(&backup, &path);
        return Err(error);
    }
    let _ = fs::remove_file(backup);
    Ok(Value::Null)
}

fn file_title(root: &Path, base: &str) -> Option<String> {
    for suffix in ["title", "title.bak"] {
        let mut text = String::new();
        if let Ok(file) = fs::File::open(root.join(format!("{base}.{suffix}"))) {
            if file.take(161).read_to_string(&mut text).is_ok() && text.len() <= 160 {
                return Some(text);
            }
        }
    }
    None
}

pub fn complete_usb_copy(root: &Path, base: &str, id: &str, total: u64) -> io::Result<Value> {
    read_meta(root, base, id)?;
    if total < 44 || fs::metadata(root.join(format!("{base}.wav")))?.len() != total {
        return Err(io::ErrorKind::InvalidData.into());
    }
    remove_recording(root, base)
}

pub fn delete(root: &Path, base: &str, id: &str) -> io::Result<Value> {
    read_meta(root, base, id)?;
    remove_recording(root, base)
}

fn remove_recording(root: &Path, base: &str) -> io::Result<Value> {
    fs::remove_file(root.join(format!("{base}.wav")))?;
    // A removed WAV is never listed or queued, even if sidecar cleanup fails.
    for extension in ["json", "sent", "conflict", "sha", "json.tmp", "title", "title.tmp", "title.bak"] {
        let _ = fs::remove_file(root.join(format!("{base}.{extension}")));
    }
    Ok(Value::Null)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
