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
        let date = meta["start"].as_str().filter(|s| s.len() <= 40).unwrap_or("");
        files.insert(base.clone(), json!({"path":base,"id":id,"mode":mode,"date":date,
            "duration":meta["duration_s"].as_f64().unwrap_or_default(),"bytes":size,"state":state}));
        if files.len() > PAGE_SIZE + 1 { files.pop_last(); }
        Ok(())
    })?;
    let next = (files.len() > PAGE_SIZE).then(|| files.keys().nth(PAGE_SIZE - 1).unwrap().clone());
    let recordings: Vec<_> = files.into_values().take(PAGE_SIZE).collect();
    Ok(json!({"recordings":recordings,"next":next}))
}

pub fn chunk(root: &Path, base: &str, id: &str, total: u64, offset: u64) -> io::Result<Value> {
    let name = format!("{base}.wav");
    if !valid_id(id) || !eardrop_firmware_core::storage_name::valid_recording_path(&name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut raw = Vec::new();
    fs::File::open(root.join(format!("{base}.json")))?.take(65537).read_to_end(&mut raw)?;
    let meta: Value = serde_json::from_slice(&raw)?;
    let mut wav = fs::File::open(root.join(name))?;
    if raw.len() > 65536 || meta["recording_id"].as_str() != Some(id)
        || wav.metadata()?.len() != total || offset >= total {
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

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
