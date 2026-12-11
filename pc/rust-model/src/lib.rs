//! Explicit, allowlisted model installation experiment; no UI integration.
use reqwest::{
    blocking::Client,
    header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE},
    redirect::Policy,
    StatusCode,
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
pub enum Model {
    WhisperTiny,
    NemotronDiarizationQ8,
}
struct Spec {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}
impl Model {
    fn spec(self) -> Spec {
        match self {
  Self::WhisperTiny => Spec {name:"whisper-tiny.bin",url:"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",size:77691713,sha256:"be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21"},
  Self::NemotronDiarizationQ8 => Spec {name:"nemotron3-diarization-q8.gguf",url:"https://huggingface.co/nvidia/Nemotron-3-Diarization/resolve/main/Nemotron-3-Diarization.q8_0.gguf",size:107012128,sha256:"08456d9e22cd9a323c0364d98375f3746d6e68507ebb705cd46438c534c7a3a1"},
 }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Busy,
    Cancelled,
    Io,
    Network,
    InvalidResponse,
    Integrity,
    ExistingFile,
}
fn regular(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err(Error::Io),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Error::Io),
    }
}
fn hash(file: &mut File, cancel: &AtomicBool) -> Result<String, Error> {
    file.seek(SeekFrom::Start(0)).map_err(|_| Error::Io)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = file.read(&mut buf).map_err(|_| Error::Io)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(format!("{:x}", sha.finalize()))
}
/// Caller must explicitly select a model. Existing destination is never replaced.
pub fn download(model: Model, dir: &Path, cancel: &AtomicBool) -> Result<(), Error> {
    let client = Client::builder()
        .timeout(Duration::from_secs(1800))
        .connect_timeout(Duration::from_secs(30))
        .https_only(true)
        .redirect(Policy::limited(5))
        .build()
        .map_err(|_| Error::Network)?;
    download_with_client(&model.spec(), dir, cancel, &client)
}
fn download_with_client(
    spec: &Spec,
    dir: &Path,
    cancel: &AtomicBool,
    client: &Client,
) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    fs::create_dir_all(dir).map_err(|_| Error::Io)?;
    let lock_path = dir.join(format!("{}.lock", spec.name));
    if regular(&lock_path)? {} // Reject symlinks before opening.
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(lock_path)
        .map_err(|_| Error::Io)?;
    lock.try_lock().map_err(|_| Error::Busy)?;
    let final_path = dir.join(spec.name);
    let part_path = dir.join(format!("{}.partial", spec.name));
    if regular(&final_path)? {
        let mut f = File::open(&final_path).map_err(|_| Error::Io)?;
        return if f.metadata().map_err(|_| Error::Io)?.len() == spec.size
            && hash(&mut f, cancel)? == spec.sha256
        {
            Ok(())
        } else {
            Err(Error::ExistingFile)
        };
    }
    regular(&part_path)?;
    let mut part = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&part_path)
        .map_err(|_| Error::Io)?;
    let mut offset = part.metadata().map_err(|_| Error::Io)?.len();
    if offset > spec.size {
        return Err(Error::Integrity);
    }
    if offset < spec.size {
        let mut request = client.get(spec.url);
        if offset > 0 {
            request = request.header(RANGE, format!("bytes={offset}-"));
        }
        let mut response = request.send().map_err(|_| Error::Network)?;
        if response.status() == StatusCode::OK {
            part.set_len(0).map_err(|_| Error::Io)?;
            offset = 0;
        } else if response.status() == StatusCode::PARTIAL_CONTENT && offset > 0 {
            let expected = format!("bytes {offset}-{}/{}", spec.size - 1, spec.size);
            if response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|x| x.to_str().ok())
                != Some(expected.as_str())
            {
                return Err(Error::InvalidResponse);
            }
        } else {
            return Err(Error::InvalidResponse);
        }
        if let Some(length) = response.headers().get(CONTENT_LENGTH) {
            if length.to_str().ok().and_then(|s| s.parse::<u64>().ok()) != Some(spec.size - offset)
            {
                return Err(Error::InvalidResponse);
            }
        }
        part.seek(SeekFrom::Start(offset)).map_err(|_| Error::Io)?;
        let mut buf = [0u8; 65536];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = response.read(&mut buf).map_err(|_| Error::Network)?;
            if n == 0 {
                break;
            }
            offset = offset.checked_add(n as u64).ok_or(Error::InvalidResponse)?;
            if offset > spec.size {
                return Err(Error::InvalidResponse);
            }
            part.write_all(&buf[..n]).map_err(|_| Error::Io)?;
        }
        part.sync_all().map_err(|_| Error::Io)?;
        if offset != spec.size {
            return Err(Error::Network);
        }
    }
    if hash(&mut part, cancel)? != spec.sha256 {
        drop(part);
        fs::remove_file(part_path).map_err(|_| Error::Io)?;
        return Err(Error::Integrity);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    drop(part);
    // A same-directory hard link publishes atomically and refuses to replace any existing file.
    fs::hard_link(&part_path, &final_path).map_err(|_| Error::ExistingFile)?;
    fs::remove_file(part_path).map_err(|_| Error::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::atomic::AtomicBool,
    };
    const BODY: &[u8] = b"synthetic model bytes";
    fn setup(
        response_body: &'static [u8],
        status: &'static str,
        extra: &'static str,
    ) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            let mut b = [0; 1024];
            loop {
                let n = s.read(&mut b).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&b[..n]);
                if request.windows(4).any(|v| v == b"\r\n\r\n") {
                    break;
                }
            }
            write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                response_body.len()
            )
            .unwrap();
            s.write_all(response_body).unwrap();
            String::from_utf8(request).unwrap()
        });
        (format!("http://{addr}/model"), h)
    }
    fn spec(url: &str) -> Spec {
        Spec {
            name: "model.bin",
            url: Box::leak(url.to_owned().into_boxed_str()),
            size: BODY.len() as u64,
            sha256: Box::leak(format!("{:x}", Sha256::digest(BODY)).into_boxed_str()),
        }
    }
    fn client() -> Client {
        Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
    }
    #[test]
    fn install_and_idempotent_existing() {
        let d = tempfile::tempdir().unwrap();
        let (url, h) = setup(BODY, "200 OK", "");
        let s = spec(&url);
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Ok(())
        );
        assert_eq!(fs::read(d.path().join(s.name)).unwrap(), BODY);
        assert!(!h.join().unwrap().contains("Authorization:"));
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Ok(())
        );
    }
    #[test]
    fn resumes_partial() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("model.bin.partial"), &BODY[..10]).unwrap();
        let (url, h) = setup(
            &BODY[10..],
            "206 Partial Content",
            "Content-Range: bytes 10-20/21\r\n",
        );
        let s = spec(&url);
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Ok(())
        );
        assert!(h
            .join()
            .unwrap()
            .to_lowercase()
            .contains("range: bytes=10-"));
        assert_eq!(fs::read(d.path().join(s.name)).unwrap(), BODY);
    }
    #[test]
    fn corrupt_download_and_existing_are_preserved_safely() {
        let d = tempfile::tempdir().unwrap();
        let wrong = b"Synthetic model bytes";
        let (url, h) = setup(wrong, "200 OK", "");
        let s = spec(&url);
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Err(Error::Integrity)
        );
        h.join().unwrap();
        assert!(!d.path().join(s.name).exists());
        fs::write(d.path().join(s.name), b"old user model").unwrap();
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Err(Error::ExistingFile)
        );
        assert_eq!(fs::read(d.path().join(s.name)).unwrap(), b"old user model");
    }
    #[test]
    fn cancellation_does_not_touch_original() {
        let d = tempfile::tempdir().unwrap();
        let s = spec("http://127.0.0.1/");
        fs::write(d.path().join(s.name), b"old").unwrap();
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(true), &client()),
            Err(Error::Cancelled)
        );
        assert_eq!(fs::read(d.path().join(s.name)).unwrap(), b"old");
    }
    #[test]
    fn wrong_range_keeps_partial_and_does_not_publish() {
        let d = tempfile::tempdir().unwrap();
        let partial = d.path().join("model.bin.partial");
        fs::write(&partial, &BODY[..10]).unwrap();
        let (url, h) = setup(
            &BODY[10..],
            "206 Partial Content",
            "Content-Range: bytes 1-11/21\r\n",
        );
        let s = spec(&url);
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Err(Error::InvalidResponse)
        );
        h.join().unwrap();
        assert_eq!(fs::read(partial).unwrap(), &BODY[..10]);
        assert!(!d.path().join(s.name).exists());
    }
    #[test]
    fn server_ignoring_range_restarts_cleanly() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("model.bin.partial"), b"stale").unwrap();
        let (url, h) = setup(BODY, "200 OK", "");
        let s = spec(&url);
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Ok(())
        );
        h.join().unwrap();
        assert_eq!(fs::read(d.path().join(s.name)).unwrap(), BODY);
    }
    #[test]
    fn concurrent_download_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(d.path().join("model.bin.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        let s = spec("http://127.0.0.1/");
        assert_eq!(
            download_with_client(&s, d.path(), &AtomicBool::new(false), &client()),
            Err(Error::Busy)
        );
    }
    #[test]
    #[ignore]
    fn official_whisper_download() {
        let dir = tempfile::tempdir().unwrap();
        download(Model::WhisperTiny, dir.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(
            fs::metadata(dir.path().join("whisper-tiny.bin"))
                .unwrap()
                .len(),
            77691713
        );
    }
}
