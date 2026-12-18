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
    time::{Duration, Instant},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_BUDGET: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug)]
pub enum Model {
    WhisperTiny,
    WhisperLargeV3,
    WhisperLargeV3Turbo,
    WhisperMedium,
    WhisperSmall,
    CohereTranscribe2,
    CohereTranscribe2Nano,
    NemotronDiarizationQ8,
    SherpaSegmentation,
    SherpaEmbedding,
}
struct Spec {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}
impl Model {
    pub fn download_bytes(self) -> u64 { self.spec().size }

    pub fn cached_size_matches(self, dir: &Path) -> bool {
        let spec = self.spec();
        fs::symlink_metadata(dir.join(spec.name))
            .is_ok_and(|meta| meta.is_file() && meta.len() == spec.size)
    }

    /// Load and verify the same bounded bytes that will be passed to the engine.
    /// `dir` must be the caller's trusted model directory.
    pub fn load_from(self, dir: &Path, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        load_snapshot(&self.spec(), dir, cancel)
    }

    /// Verify in place for a local executable that memory maps its model.
    /// The app-owned model directory must remain under the user's control.
    pub fn verify_path(self, dir: &Path, cancel: &AtomicBool) -> Result<std::path::PathBuf, Error> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        model_directory(dir)?;
        let spec = self.spec();
        let path = dir.join(spec.name);
        if !regular(&path)? {
            return Err(Error::Missing);
        }
        let mut file = File::open(&path).map_err(|_| Error::Io)?;
        if file.metadata().map_err(|_| Error::Io)?.len() != spec.size
            || hash(&mut file, cancel)? != spec.sha256
        {
            return Err(Error::Integrity);
        }
        Ok(path)
    }

    fn spec(self) -> Spec {
        match self {
  Self::WhisperTiny => Spec {name:"whisper-tiny.bin",url:"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",size:77691713,sha256:"be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21"},
  Self::WhisperSmall => Spec {
      name: "ggml-small-q5_1.bin",
      url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
      size: 190085487,
      sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
  },
  Self::WhisperMedium => Spec {
      name: "ggml-medium-q5_0.bin",
      url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-medium-q5_0.bin",
      size: 539212467,
      sha256: "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
  },
  Self::WhisperLargeV3Turbo => Spec {
      name: "ggml-large-v3-turbo-q5_0.bin",
      url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
      size: 574041195,
      sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
  },
  Self::WhisperLargeV3 => Spec {
      name: "ggml-large-v3-q5_0.bin",
      url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-q5_0.bin",
      size: 1081140203,
      sha256: "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1",
  },
  Self::CohereTranscribe2 => Spec {
      name: "cohere-transcribe-2-q4_k.gguf",
      url: "https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF/resolve/22225efed010d41d55c7b6e188111088fab07be4/cohere-transcribe-2-q4_k.gguf",
      size: 1251917792,
      sha256: "1d20179c4e6a1025b88be8b688e0fd3889064d81e78ba035c5dc9d1e1a722960",
  },
  Self::CohereTranscribe2Nano => Spec {
      name: "cohere-transcribe-2-nano-q4_k.gguf",
      url: "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/e6ea048e799a67d0d41085ccb48d72f34a6aaecb/cohere-transcribe-2-nano-q4_k.gguf",
      size: 283641920,
      sha256: "8371a9b6f043166d2775094de78bf070f949959abb5739be247c5300b8deb3b6",
  },
  Self::SherpaSegmentation => Spec {
      name: "sherpa-segmentation-3.0.onnx",
      url: "https://huggingface.co/NilEneb/DiakonieWhisper-models/resolve/df14752bbeb208283bf79faf198c89008445ecb1/sherpa-onnx-pyannote-segmentation-3-0.onnx",
      size: 5992913,
      sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
  },
  Self::SherpaEmbedding => Spec {
      name: "sherpa-eres2net.onnx",
      url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx",
      size: 39593762,
      sha256: "f1ee61be04000b50392a63442e5dd9feaea7e81dddd494d3647cf1c3d88a1498",
  },
  Self::NemotronDiarizationQ8 => Spec {name:"nemotron3-diarization-q8.gguf",url:"https://huggingface.co/nvidia/Nemotron-3-Diarization/resolve/main/Nemotron-3-Diarization.q8_0.gguf",size:107012128,sha256:"08456d9e22cd9a323c0364d98375f3746d6e68507ebb705cd46438c534c7a3a1"},
 }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Busy,
    Cancelled,
    Missing,
    Io,
    Network,
    InvalidResponse,
    Integrity,
    ExistingFile,
}
fn regular(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() && !is_reparse_point(&m) => Ok(true),
        Ok(_) => Err(Error::Io),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Error::Io),
    }
}

#[cfg(windows)]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &fs::Metadata) -> bool {
    false
}

fn model_directory(path: &Path) -> Result<(), Error> {
    let inspect = |entry: &Path| -> Result<(), Error> {
        match fs::symlink_metadata(entry) {
            Ok(metadata) if metadata.file_type().is_dir() && !is_reparse_point(&metadata) => Ok(()),
            Ok(_) => Err(Error::Io),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(Error::Io),
        }
    };
    // Check the app-owned directory and model folder, including dangling links.
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        inspect(parent)?;
    }
    inspect(path)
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

fn load_snapshot(spec: &Spec, dir: &Path, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    model_directory(dir)?;
    let path = dir.join(spec.name);
    if !regular(&path)? {
        return Err(Error::Missing);
    }
    let file = File::open(path).map_err(|_| Error::Io)?;
    let metadata = file.metadata().map_err(|_| Error::Io)?;
    if !metadata.is_file() || metadata.len() != spec.size {
        return Err(Error::Integrity);
    }
    let size = usize::try_from(spec.size).map_err(|_| Error::Integrity)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| Error::Io)?;
    let mut file = file.take(spec.size + 1);
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let count = file.read(&mut buffer).map_err(|_| Error::Io)?;
        if count == 0 {
            break;
        }
        if count > size - bytes.len() {
            return Err(Error::Integrity);
        }
        digest.update(&buffer[..count]);
        bytes.extend_from_slice(&buffer[..count]);
    }
    if bytes.len() != size || format!("{:x}", digest.finalize()) != spec.sha256 {
        return Err(Error::Integrity);
    }
    Ok(bytes)
}

/// Caller must explicitly select a model. Existing destination is never replaced.
pub fn download(model: Model, dir: &Path, cancel: &AtomicBool) -> Result<(), Error> {
    let client = Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(REQUEST_TIMEOUT)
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
    model_directory(dir)?;
    fs::create_dir_all(dir).map_err(|_| Error::Io)?;
    model_directory(dir)?;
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
        let started = Instant::now();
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
            if started.elapsed() >= DOWNLOAD_BUDGET {
                return Err(Error::Network);
            }
            let read = response.read(&mut buf);
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = read.map_err(|_| Error::Network)?;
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

    #[test]
    fn preview_uses_only_a_complete_verified_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test.bin");
        let data = b"test model";
        let spec = Spec {
            name: "test.bin",
            url: "https://huggingface.co/NilEneb/DiakonieWhisper-models/resolve/df14752bbeb208283bf79faf198c89008445ecb1/sherpa-onnx-pyannote-segmentation-3-0.onnx",
            size: data.len() as u64,
            sha256: "e6a8036e9cb9f8c9f52ffd985c4d6f0498d94e6919f4c67b6423da0176e549fa",
        };
        let cancel = AtomicBool::new(false);
        assert_eq!(
            load_snapshot(&spec, temp.path(), &cancel),
            Err(Error::Missing)
        );
        fs::write(&path, b"test mode! brief").unwrap();
        assert_eq!(
            load_snapshot(&spec, temp.path(), &cancel),
            Err(Error::Integrity)
        );
        fs::write(&path, b"test mode!").unwrap();
        assert_eq!(
            load_snapshot(&spec, temp.path(), &cancel),
            Err(Error::Integrity)
        );
        fs::write(&path, data).unwrap();
        let snapshot = load_snapshot(&spec, temp.path(), &cancel).unwrap();
        fs::write(&path, b"changed source").unwrap();
        assert_eq!(snapshot, data);
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            load_snapshot(&spec, temp.path(), &cancel),
            Err(Error::Cancelled)
        );
        assert_eq!(fs::read(&path).unwrap(), b"changed source");
    }

    #[test]
    fn app_model_directory_rejects_a_parent_link() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("legacy");
        fs::create_dir(&target).unwrap();
        let link = temp.path().join("native");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).unwrap();
        #[cfg(windows)]
        {
            let status = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&target)
                .status()
                .unwrap();
            assert!(status.success());
        }
        assert_eq!(model_directory(&link.join("models")), Err(Error::Io));
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }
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
