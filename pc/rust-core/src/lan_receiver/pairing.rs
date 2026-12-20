//! Offline provisioning for the dedicated preview store. Raw tokens are returned once.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use eardrop_storage_guard::Guard;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, io::Write, net::Ipv4Addr, path::PathBuf};
use subtle::ConstantTimeEq;

const REGISTRY_LIMIT: u64 = 1024 * 1024;

pub struct DeviceCredentials {
    pub device_id: String,
    pub personal_token: String,
    pub meeting_token: String,
}

pub struct PairingStore {
    root: PathBuf,
    guard: Guard,
    cert: String,
    key: String,
    pin: String,
}

fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("random source unavailable"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn registry(guard: &Guard) -> io::Result<Vec<Value>> {
    let rows: Vec<Value> =
        serde_json::from_slice(&guard.read_limited("pairs.json", REGISTRY_LIMIT)?)?;
    let mut hashes = HashSet::new();
    let mut modes = HashSet::new();
    for row in &rows {
        let device = row["device"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let hash = row["sha256"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let mode = row["mode"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        if device.len() != 43
            || !crate::receiver::valid_rid(device)
            || hash.len() != 64
            || !hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || !matches!(mode, "personal" | "meeting")
            || !hashes.insert(hash)
            || !modes.insert((device, mode))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(rows)
}

pub(crate) fn paired_device<'a>(rows: &'a Value, mode: &str, token: &str) -> Option<&'a str> {
    let digest = format!("{:x}", Sha256::digest(token.as_bytes()));
    let mut owner = None;
    for row in rows.as_array()? {
        if bool::from(row["sha256"].as_str()?.as_bytes().ct_eq(digest.as_bytes()))
            && row["mode"] == mode
        {
            if owner.is_some() {
                return None;
            }
            owner = row["device"].as_str();
        }
    }
    owner
}

impl PairingStore {
    /// Creates an entirely new directory. Existing directories are never adopted or reset.
    pub fn initialize(root: &Path, ip: Ipv4Addr) -> io::Result<Self> {
        valid_bind(SocketAddrV4::new(ip, 0))?;
        if !root.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(windows)]
        super::windows_acl::create_private_directory(root)?;
        #[cfg(not(windows))]
        {
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(root)?;
        }
        let guard = Guard::acquire(root)?;
        let identity = rcgen::generate_simple_self_signed(vec!["localhost".into(), ip.to_string()])
            .map_err(|_| io::Error::other("could not generate local identity"))?;
        let cert = identity.cert.pem();
        let key = identity.key_pair.serialize_pem();
        let bytes = serde_json::to_vec(&json!({"certificate":cert,"private_key":key}))?;
        guard.create("identity.json", &bytes)?;
        guard.create("pairs.json", b"[]")?;
        let pin = format!("{:x}", Sha256::digest(identity.cert.der().as_ref()));
        Ok(Self {
            root: root.into(),
            guard,
            cert,
            key,
            pin,
        })
    }

    pub fn open(root: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        super::windows_acl::check_store(root)?;
        let guard = Guard::acquire(root)?;
        let bytes = guard.read_limited("identity.json", 64 * 1024)?;
        let id: Value = serde_json::from_slice(&bytes)?;
        let cert = id["certificate"]
            .as_str()
            .ok_or(io::ErrorKind::InvalidData)?
            .to_owned();
        let key = id["private_key"]
            .as_str()
            .ok_or(io::ErrorKind::InvalidData)?
            .to_owned();
        tls_config_from_pem(cert.as_bytes(), key.as_bytes())?;
        let der = rustls_pemfile::certs(&mut cert.as_bytes())
            .next()
            .ok_or(io::ErrorKind::InvalidData)??;
        let pin = format!("{:x}", Sha256::digest(der.as_ref()));
        registry(&guard)?;
        Ok(Self {
            root: root.into(),
            guard,
            cert,
            key,
            pin,
        })
    }

    pub fn fingerprint(&self) -> &str {
        &self.pin
    }
    pub fn certificate_pem(&self) -> &str {
        &self.cert
    }

    pub fn registered_devices(&self) -> io::Result<Vec<String>> {
        let mut devices: Vec<_> = registry(&self.guard)?.into_iter()
            .filter_map(|entry| entry["device"].as_str().map(str::to_owned)).collect();
        devices.sort_unstable();
        devices.dedup();
        Ok(devices)
    }

    pub fn revoke_device(&mut self, device: &str) -> io::Result<()> {
        let mut rows = registry(&self.guard)?;
        let count = rows.len();
        rows.retain(|row| row["device"] != device);
        if rows.len() == count { return Err(io::ErrorKind::NotFound.into()); }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(&mut tmp, &rows)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.root.join("pairs.json")).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn pair_device(&mut self) -> io::Result<DeviceCredentials> {
        self.pair_with_delivery(|_| Ok(()))
    }

    pub fn pair_to_file(&mut self, output: &Path) -> io::Result<()> {
        if output.parent() != Some(self.root.as_path()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let name = output
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(io::ErrorKind::InvalidInput)?;
        if !name.starts_with("pair-")
            || !name.ends_with(".json")
            || name.len() > 96
            || !name[..name.len() - 5]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = self.root.clone();
        let pin = self.pin.clone();
        self.pair_with_delivery(|pair| {
            let mut tmp = tempfile::NamedTempFile::new_in(root)?;
            serde_json::to_writer_pretty(
                &mut tmp,
                &json!({"device_id":pair.device_id,"pin":pin,
                "personal_token":pair.personal_token,"meeting_token":pair.meeting_token}),
            )?;
            tmp.flush()?;
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(output).map_err(|e| e.error)?;
            Ok(())
        })?;
        Ok(())
    }

    fn pair_with_delivery(
        &mut self,
        deliver: impl FnOnce(&DeviceCredentials) -> io::Result<()>,
    ) -> io::Result<DeviceCredentials> {
        let mut rows = registry(&self.guard)?;
        let device_id = random_id()?;
        if rows.iter().any(|r| r["device"] == device_id) {
            return Err(io::Error::other("device ID collision"));
        }
        let personal_token = random_id()?;
        let meeting_token = random_id()?;
        for (mode, token) in [("personal", &personal_token), ("meeting", &meeting_token)] {
            let sha = format!("{:x}", Sha256::digest(token.as_bytes()));
            if rows.iter().any(|r| r["sha256"] == sha) {
                return Err(io::Error::other("token collision"));
            }
            rows.push(json!({"mode":mode,"device":device_id,"sha256":sha}));
        }
        let bytes = serde_json::to_vec(&rows)?;
        if bytes.len() as u64 > REGISTRY_LIMIT {
            return Err(io::Error::other("device registry full"));
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.root)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        let result = DeviceCredentials {
            device_id,
            personal_token,
            meeting_token,
        };
        // A failed or interrupted export must never activate undistributed credentials.
        deliver(&result)?;
        tmp.persist(self.root.join("pairs.json"))
            .map_err(|e| e.error)?;
        Ok(result)
    }

    pub fn listen(self, bind: SocketAddrV4) -> io::Result<LanReceiver> {
        valid_bind(bind)?;
        if registry(&self.guard)?.is_empty() {
            return Err(io::Error::other("pair a recorder first"));
        }
        let tls = Arc::new(tls_config_from_pem(
            self.cert.as_bytes(),
            self.key.as_bytes(),
        )?);
        let tokens = AuthFile::open(&self.root.join("pairs.json"))?;
        let mut receiver = Receiver::open_locked_store(&self.root, self.guard)?;
        receiver.enable_paired_registry(tokens);
        let listener = Listener::bind(
            Arc::new(receiver),
            tls,
            bind.into(),
            4,
            Duration::from_secs(30),
        )?;
        Ok(LanReceiver {
            address: listener.address,
            listener,
        })
    }
}
