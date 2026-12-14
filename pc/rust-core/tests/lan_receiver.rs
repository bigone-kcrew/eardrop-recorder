#![cfg(feature = "experimental-lan-receiver")]

use eardrop_compat::lan_receiver::LanReceiver;
use rustls::{pki_types::ServerName, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::Arc,
    time::Duration,
};

fn request(
    address: SocketAddr,
    client: Arc<ClientConfig>,
    method: &str,
    path: &str,
    token: &str,
    body: &str,
) -> (u16, Value) {
    let socket = TcpStream::connect(address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let conn = ClientConnection::new(client, ServerName::try_from("localhost").unwrap()).unwrap();
    let mut stream = StreamOwned::new(conn, socket);
    write!(stream,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    stream.flush().unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (head, payload) = response.split_once("\r\n\r\n").unwrap();
    (
        head.split_whitespace().nth(1).unwrap().parse().unwrap(),
        serde_json::from_str(payload).unwrap(),
    )
}

#[test]
fn bound_only_after_valid_identity_and_token_store_then_restart_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let addr = "127.0.0.1:0".parse().unwrap();
    let identity = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert = identity.cert.pem();
    let key = identity.key_pair.serialize_pem();
    let token_file = root.join("tokens.json");
    assert!(LanReceiver::start(root, addr, cert.as_bytes(), key.as_bytes()).is_err());
    fs::write(&token_file, b"[]").unwrap();
    assert!(LanReceiver::start(root, addr, cert.as_bytes(), key.as_bytes()).is_err());
    fs::write(
        &token_file,
        json!([{"mode":"personal","sha256":format!("{:x}",Sha256::digest(b"pair-one"))}])
            .to_string(),
    )
    .unwrap();
    assert!(LanReceiver::start(root, addr, cert.as_bytes(), b"invalid").is_err());
    for ip in ["0.0.0.0:0", "224.0.0.1:0", "8.8.8.8:0"] {
        assert!(
            LanReceiver::start(root, ip.parse().unwrap(), cert.as_bytes(), key.as_bytes()).is_err()
        );
    }
    let server = LanReceiver::start(root, addr, cert.as_bytes(), key.as_bytes()).unwrap();
    assert!(LanReceiver::start(root, addr, cert.as_bytes(), key.as_bytes()).is_err());
    let mut roots = RootCertStore::empty();
    roots.add(identity.cert.der().clone()).unwrap();
    let client = Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );
    let sha = format!("{:x}", Sha256::digest(b"fixture"));
    let meta = json!({"recording_id":"sample","sha256":sha,"total_bytes":7}).to_string();
    let url = "/ingest/personal/start";
    assert_eq!(
        request(server.address, client.clone(), "POST", url, "wrong", &meta).0,
        401
    );
    let (status, start) = request(
        server.address,
        client.clone(),
        "POST",
        url,
        "pair-one",
        &meta,
    );
    assert_eq!(status, 200);
    let uid = start["upload_id"].as_str().unwrap();
    let chunk = format!("/ingest/personal/{uid}?offset=");
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "PUT",
            &format!("{chunk}0"),
            "pair-one",
            "fix"
        )
        .0,
        200
    );
    server.shutdown();
    let server = LanReceiver::start(root, addr, cert.as_bytes(), key.as_bytes()).unwrap();
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "POST",
            url,
            "pair-one",
            &meta
        )
        .1["offset"],
        3
    );
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "PUT",
            &format!("{chunk}3"),
            "pair-one",
            "ture"
        )
        .0,
        200
    );
    assert_eq!(
        request(
            server.address,
            client,
            "POST",
            &format!("/ingest/personal/{uid}/finish"),
            "pair-one",
            &json!({"sha256":sha}).to_string()
        )
        .0,
        200
    );
    server.shutdown();
    assert_eq!(
        fs::read(root.join("personal/sample.wav")).unwrap(),
        b"fixture"
    );
    let db = rusqlite::Connection::open(root.join("catalog.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM recordings", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn explicit_pairing_persists_the_leaf_pin_and_separates_two_devices() {
    use eardrop_compat::lan_receiver::PairingStore;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("new-private-store");
    let addr: std::net::SocketAddrV4 = "127.0.0.1:0".parse().unwrap();
    let mut setup = PairingStore::initialize(&root, *addr.ip()).unwrap();
    assert!(PairingStore::initialize(&root, *addr.ip()).is_err());
    assert!(PairingStore::open(&root).is_err());
    let pair_a = setup.pair_device().unwrap();
    let pair_b = setup.pair_device().unwrap();
    let cert = rustls_pemfile::certs(&mut setup.certificate_pem().as_bytes())
        .next()
        .unwrap()
        .unwrap();
    let pin = format!("{:x}", Sha256::digest(cert.as_ref()));
    assert_eq!(setup.fingerprint(), pin);
    let mut roots = RootCertStore::empty();
    roots.add(cert).unwrap();
    let client = Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );
    assert_ne!(pair_a.personal_token, pair_a.meeting_token);
    let registry = fs::read_to_string(root.join("pairs.json")).unwrap();
    for token in [
        &pair_a.personal_token,
        &pair_a.meeting_token,
        &pair_b.personal_token,
        &pair_b.meeting_token,
    ] {
        assert!(!registry.contains(token));
    }
    drop(setup);
    let setup = PairingStore::open(&root).unwrap();
    assert_eq!(setup.fingerprint(), pin);
    let server = setup.listen(addr).unwrap();
    assert!(PairingStore::open(&root).is_err());
    let data = "synthetic";
    let sha = format!("{:x}", Sha256::digest(data.as_bytes()));
    let meta = json!({"recording_id":"shared","sha256":sha,"total_bytes":data.len()}).to_string();
    let start_a = request(
        server.address,
        client.clone(),
        "POST",
        "/ingest/personal/start",
        &pair_a.personal_token,
        &meta,
    )
    .1;
    let uid = start_a["upload_id"].as_str().unwrap();
    let target = format!("/ingest/personal/{uid}?offset=0");
    assert_ne!(
        request(
            server.address,
            client.clone(),
            "PUT",
            &target,
            &pair_b.personal_token,
            data
        )
        .0,
        200
    );
    assert_ne!(
        request(
            server.address,
            client.clone(),
            "POST",
            "/ingest/meeting/start",
            &pair_a.personal_token,
            &meta
        )
        .0,
        200
    );
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "PUT",
            &target,
            &pair_a.personal_token,
            data
        )
        .0,
        200
    );
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "POST",
            &format!("/ingest/personal/{uid}/finish"),
            &pair_a.personal_token,
            &json!({"sha256":sha}).to_string()
        )
        .0,
        200
    );
    let start_b = request(
        server.address,
        client.clone(),
        "POST",
        "/ingest/personal/start",
        &pair_b.personal_token,
        &meta,
    )
    .1;
    assert_ne!(start_b["upload_id"], start_a["upload_id"]);
    assert_eq!(start_b["offset"], 0);
    assert_eq!(
        request(
            server.address,
            client.clone(),
            "POST",
            "/ingest/meeting/start",
            &pair_a.meeting_token,
            &meta
        )
        .0,
        200
    );
    server.shutdown();
    let setup = PairingStore::open(&root).unwrap();
    let server = setup.listen(addr).unwrap();
    assert_eq!(
        request(
            server.address,
            Arc::clone(&client),
            "POST",
            &format!("/ingest/personal/{uid}/finish"),
            &pair_b.personal_token,
            &json!({"sha256":sha}).to_string()
        )
        .0,
        410
    );
    let uid_b = start_b["upload_id"].as_str().unwrap();
    assert_eq!(
        request(
            server.address,
            Arc::clone(&client),
            "PUT",
            &format!("/ingest/personal/{uid_b}?offset=0"),
            &pair_b.personal_token,
            data
        )
        .0,
        200
    );
    assert_eq!(
        request(
            server.address,
            client,
            "POST",
            &format!("/ingest/personal/{uid_b}/finish"),
            &pair_b.personal_token,
            &json!({"sha256":sha}).to_string()
        )
        .0,
        200
    );
    server.shutdown();
    let db = rusqlite::Connection::open(root.join("catalog.sqlite3")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(DISTINCT wav_path) FROM recordings",
            [],
            |row| row.get::<_, u64>(0)
        )
        .unwrap(),
        2
    );
}

#[test]
fn a_damaged_identity_or_registry_is_preserved_for_manual_recovery() {
    use eardrop_compat::lan_receiver::PairingStore;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let store = PairingStore::initialize(&root, std::net::Ipv4Addr::LOCALHOST).unwrap();
    let pin = store.fingerprint().to_owned();
    drop(store);
    for filename in ["identity.json", "pairs.json"] {
        let path = root.join(filename);
        let original = fs::read(&path).unwrap();
        fs::write(&path, b"broken").unwrap();
        assert!(PairingStore::open(&root).is_err());
        assert!(PairingStore::initialize(&root, std::net::Ipv4Addr::LOCALHOST).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        fs::write(&path, original).unwrap();
        assert_eq!(PairingStore::open(&root).unwrap().fingerprint(), pin);
    }
}

#[test]
fn cli_keeps_pair_secrets_out_of_output_and_never_replaces_existing_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("private");
    let cmd = |action: &str, extra: Option<&std::ffi::OsStr>| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_eardrop-receive"));
        command.arg(action).arg(&root);
        if let Some(arg) = extra {
            command.arg(arg);
        }
        command.output().unwrap()
    };
    assert!(cmd("init", Some(std::ffi::OsStr::new("127.0.0.1")))
        .status
        .success());
    let path = root.join("pair-device.json");
    let response = cmd("pair", Some(path.as_os_str()));
    assert!(response.status.success());
    let raw = fs::read(&path).unwrap();
    let package: Value = serde_json::from_slice(&raw).unwrap();
    for key in ["personal_token", "meeting_token"] {
        let token = package[key].as_str().unwrap();
        assert_eq!(token.len(), 43);
        assert!(!String::from_utf8_lossy(&response.stdout).contains(token));
        assert!(!String::from_utf8_lossy(&response.stderr).contains(token));
    }
    assert!(!cmd("pair", Some(path.as_os_str())).status.success());
    assert_eq!(fs::read(&path).unwrap(), raw);
    assert_eq!(
        String::from_utf8(cmd("fingerprint", None).stdout)
            .unwrap()
            .trim(),
        package["pin"].as_str().unwrap()
    );
}
