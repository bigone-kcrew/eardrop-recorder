//! Reconstruct the queue from completed WAV + JSON pairs on SD. Markers
//! record server decisions. A failed attempt never edits the source files.
use eardrop_firmware_core::storage_name::valid_recording_path;
use serde::Deserialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
};

/// Recorder priority. Recording waits only for an in-flight SD operation;
/// every network wait happens without this lock.
#[derive(Default)]
pub struct SdGate {
    pub busy: AtomicBool,
    io: Mutex<()>,
}
pub struct RecordingGuard<'a> {
    gate: &'a SdGate,
    _lock: MutexGuard<'a, ()>,
}
impl Drop for RecordingGuard<'_> {
    fn drop(&mut self) {
        self.gate.busy.store(false, Ordering::Release);
    }
}
impl SdGate {
    pub fn recording(&self) -> RecordingGuard<'_> {
        self.busy.store(true, Ordering::Release);
        RecordingGuard {
            gate: self,
            _lock: self.io.lock().unwrap_or_else(|err| err.into_inner()),
        }
    }
    pub fn upload<T>(&self, op: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        if self.busy.load(Ordering::Acquire) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let _lock = self.io.lock().unwrap_or_else(|err| err.into_inner());
        if self.busy.load(Ordering::Acquire) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        op()
    }
}

#[derive(Debug)]
pub enum Outcome {
    Ack,
    Conflict,
}
const META_LIMIT: u64 = 64 * 1024;

fn files(
    dir: &Path,
    mut visit: impl FnMut(fs::DirEntry) -> io::Result<()>,
    busy: &AtomicBool,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        if busy.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        visit(entry?)?;
    }
    Ok(())
}

fn regular(file: &Path) -> io::Result<bool> {
    // FAT has no symbolic links and ESP-IDF VFS provides stat.
    #[cfg(target_os = "espidf")]
    let result = fs::metadata(file);
    #[cfg(not(target_os = "espidf"))]
    let result = fs::symlink_metadata(file);
    match result {
        Ok(meta) => Ok(meta.is_file()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn pending(root: &Path, base: &str) -> io::Result<bool> {
    Ok(!root.join(format!("{base}.sent")).try_exists()?
        && !root.join(format!("{base}.conflict")).try_exists()?
        && regular(&root.join(format!("{base}.json")))?
        && regular(&root.join(format!("{base}.wav")))?)
}

/// Return the next pending entry strictly after cursor. The caller wraps
/// after a bounded pause. Keep just one candidate even on cards with many files.
#[cfg(test)]
pub fn next(root: &Path, after: &str, busy: &AtomicBool) -> io::Result<Option<String>> {
    next_and_count(root, after, busy).map(|(next, _)| next)
}

pub fn next_and_count(
    root: &Path,
    after: &str,
    busy: &AtomicBool,
) -> io::Result<(Option<String>, u32)> {
    let mut best: Option<String> = None;
    let mut count = 0u32;
    scan_recordings(root, busy, |base| {
        if !pending(root, &base)? { return Ok(()); }
        count = count.saturating_add(1);
        if base.as_str() > after && best.as_ref().is_none_or(|b| &base < b) {
            best = Some(base);
        }
        Ok(())
    })?;
    Ok((best, count))
}

pub fn scan_recordings(
    root: &Path,
    busy: &AtomicBool,
    mut visit: impl FnMut(String) -> io::Result<()>,
) -> io::Result<()> {
    scan_wavs(root, busy, |base| {
        if regular(&root.join(format!("{base}.json")))? { visit(base)?; }
        Ok(())
    })
}

fn scan_wavs(root: &Path, busy: &AtomicBool, mut visit: impl FnMut(String) -> io::Result<()>) -> io::Result<()> {
    let mut scan = |rel: &str| {
        files(
            &root.join(rel),
            |entry| {
                let name = entry.file_name();
                let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".wav")) else {
                    return Ok(());
                };
                let base = format!("{rel}/{stem}");
                if valid_recording_path(&format!("{base}.wav")) {
                    visit(base)?;
                }
                Ok(())
            },
            busy,
        )
    };
    // Readdir visitors keep at most three directories open at once.
    files(
        &root.join("rec"),
        |year| {
            if !year.file_type()?.is_dir() {
                return Ok(());
            }
            let year = year.file_name();
            let Some(y) = year.to_str() else {
                return Ok(());
            };
            if y == "unsynced" {
                return scan("rec/unsynced");
            }
            if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
                return Ok(());
            }
            files(
                &root.join("rec").join(y),
                |month| {
                    if !month.file_type()?.is_dir() {
                        return Ok(());
                    }
                    let month = month.file_name();
                    let Some(m) = month.to_str() else {
                        return Ok(());
                    };
                    if m.len() == 2 && matches!(m.parse::<u8>(), Ok(1..=12)) {
                        scan(&format!("rec/{y}/{m}"))?;
                    }
                    Ok(())
                },
                busy,
            )
        },
        busy,
    )
}

/// Recover interrupted PCM recordings before the upload worker opens the card.
pub fn recover_orphans(root: &Path, device: &str, id: impl Fn() -> String) -> io::Result<u32> {
    let mut count = 0;
    scan_wavs(root, &AtomicBool::new(false), |base| {
        let meta = root.join(format!("{base}.json"));
        if meta.try_exists()? || root.join(format!("{base}.sent")).try_exists()?
            || root.join(format!("{base}.conflict")).try_exists()? {
            return Ok(());
        }
        let Some(suffix) = base.rsplit_once('-').map(|(_, suffix)| suffix) else { return Ok(()); };
        let mode = match suffix { "m" => "meeting", "p" => "personal", _ => return Ok(()) };
        let source = root.join(format!("{base}.wav"));
        if !regular(&source)? { return Ok(()); }
        let mut wav = OpenOptions::new().read(true).write(true).open(&source)?;
        let length = wav.metadata()?.len();
        if !(46..=u64::from(u32::MAX) + 44).contains(&length) { return Ok(()); }
        let mut header = [0; 44];
        wav.read_exact(&mut header)?;
        let info = eardrop_firmware_core::wav_recover(&header, length);
        if !info.ok || !matches!(info.sample_rate, 16000 | 32000 | 48000) { return Ok(()); }
        let canonical = eardrop_firmware_core::wav_header(info.sample_rate, 0);
        if header[8..40] != canonical[8..40] { return Ok(()); }
        // The last checkpoint can trail the PCM bytes that reached the card.
        // An incomplete trailing PCM16 sample cannot be decoded.
        let bytes = ((length - 44) & !1) as u32;
        wav.seek(SeekFrom::Start(0))?;
        wav.write_all(&eardrop_firmware_core::wav_header(info.sample_rate, bytes))?;
        if length & 1 != 0 { wav.set_len(length - 1)?; }
        wav.sync_all()?;
        drop(wav);
        let temp = root.join(format!("{base}.recover"));
        let mut output = OpenOptions::new().create(true).truncate(true).write(true).open(&temp)?;
        let metadata = serde_json::to_vec(&serde_json::json!({
            "recording_id":id(), "mode":mode, "device_id":device, "start":"", "time_valid":false,
            "duration_s":f64::from(bytes) / (f64::from(info.sample_rate) * 2.0),
            "sample_rate":info.sample_rate, "markers":[], "recovered":true
        })).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        output.write_all(&metadata)?;
        output.sync_all()?;
        drop(output);
        fs::rename(temp, meta)?;
        count += 1;
        Ok(())
    })?;
    Ok(count)
}

#[derive(Deserialize)]
struct Meta<'a> {
    mode: &'a str,
    recording_id: &'a str,
}

pub fn process(
    root: &Path,
    base: &str,
    gate: &SdGate,
    send: impl FnOnce(&str, &[u8], u64, &mut (dyn WavInput + '_)) -> io::Result<Outcome>,
) -> io::Result<Option<Outcome>> {
    let Some((raw, length, mode, file)) = gate.upload(|| inspect(root, base))? else {
        return Ok(None);
    };
    let mut wav = SdReader {
        gate,
        file: Some(file),
    };
    let outcome = send(mode, &raw, length, &mut wav)?;
    let marker = match outcome {
        Outcome::Ack => "sent",
        Outcome::Conflict => "conflict",
    };
    gate.upload(|| {
        let mut marker = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(root.join(format!("{base}.{marker}")))?;
        marker.write_all(b"1")?;
        marker.sync_all()
    })?;
    Ok(Some(outcome))
}

pub trait WavInput: Read + Seek {}
impl<T: Read + Seek> WavInput for T {}
struct SdReader<'a> {
    gate: &'a SdGate,
    file: Option<File>,
}
impl Read for SdReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.gate.upload(|| self.file.as_mut().unwrap().read(out))
    }
}
impl Seek for SdReader<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.gate.upload(|| self.file.as_mut().unwrap().seek(to))
    }
}
impl Drop for SdReader<'_> {
    fn drop(&mut self) {
        // FatFS close can touch the volume. Keep the descriptor across reads,
        // but release it only after any active recorder has finished.
        let _lock = self.gate.io.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.file.take());
    }
}
fn inspect(root: &Path, base: &str) -> io::Result<Option<(Vec<u8>, u64, &'static str, File)>> {
    let wav_name = format!("{base}.wav");
    if !valid_recording_path(&wav_name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !pending(root, base)? {
        return Ok(None);
    }
    let mut raw = Vec::new();
    File::open(root.join(format!("{base}.json")))?
        .take(META_LIMIT + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > META_LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let meta: Meta = serde_json::from_slice(&raw).map_err(|_| io::ErrorKind::InvalidData)?;
    if !matches!(meta.mode, "personal" | "meeting")
        || meta.recording_id.is_empty()
        || meta.recording_id.len() > 64
        || !meta
            .recording_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut wav = File::open(root.join(&wav_name))?;
    let mut header = [0; 44];
    wav.read_exact(&mut header)?;
    let length = wav.metadata()?.len();
    let info = eardrop_firmware_core::wav_recover(&header, length);
    if !info.ok
        || !matches!(info.sample_rate, 16000 | 32000 | 48000)
        || length != 44 + u64::from(info.data_bytes)
        || header != eardrop_firmware_core::wav_header(info.sample_rate, info.data_bytes)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    wav.rewind()?;
    let mode = if meta.mode == "personal" {
        "personal"
    } else {
        "meeting"
    };
    Ok(Some((raw, length, mode, wav)))
}
