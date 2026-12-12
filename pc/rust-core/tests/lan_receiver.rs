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
