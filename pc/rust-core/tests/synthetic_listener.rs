#![cfg(feature = "synthetic-receiver-tests")]
use eardrop_compat::{http::tls_config_from_pem, receiver::Receiver, synthetic_listener::SyntheticListener};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned, pki_types::ServerName};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, net::{SocketAddr, TcpStream}, path::Path, sync::Arc, time::{Duration, Instant}};

fn setup(root: &Path, max: usize, timeout: Duration) -> (Arc<Receiver>, SyntheticListener, Arc<ClientConfig>) {
    fs::write(root.join("tokens.json"), json!([{"mode":"personal","sha256":format!("{:x}",Sha256::digest(b"secret"))}]).to_string()).unwrap();
    let db = rusqlite::Connection::open(root.join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY,mode TEXT,start_iso TEXT,duration_s REAL,wav_path TEXT,status TEXT,error TEXT,meta TEXT,out_dir TEXT DEFAULT '');").unwrap(); drop(db);
    let recv = Arc::new(Receiver::new_for_synthetic_fixtures(root.join("recordings"),root.join("tokens.json"),root.join("library.db")).unwrap());
    let generated = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let tls = tls_config_from_pem(generated.cert.pem().as_bytes(),generated.key_pair.serialize_pem().as_bytes()).unwrap();
    let mut roots = RootCertStore::empty(); roots.add(generated.cert.der().clone()).unwrap();
    let client = Arc::new(ClientConfig::builder().with_root_certificates(roots).with_no_client_auth());
    let listener = SyntheticListener::start(recv.clone(),Arc::new(tls),max,timeout).unwrap();
    (recv,listener,client)
}
fn tls_client(address: SocketAddr, cfg: Arc<ClientConfig>) -> StreamOwned<ClientConnection,TcpStream> {
    let socket = TcpStream::connect(address).unwrap(); socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    StreamOwned::new(ClientConnection::new(cfg, ServerName::try_from("localhost").unwrap()).unwrap(), socket)
}
fn exchange(address: SocketAddr, cfg: Arc<ClientConfig>, method: &str, path: &str, token: &str, body: &str) -> (u16, Value) {
    let mut client = tls_client(address,cfg);
    write!(client,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    client.flush().unwrap();
    let mut reply = String::new(); client.read_to_string(&mut reply).unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    (head.split_whitespace().nth(1).unwrap().parse().unwrap(),serde_json::from_str(body).unwrap())
}

#[test]
fn authenticated_upload_roundtrip_uses_only_loopback() {
    let temp=tempfile::tempdir().unwrap();
    let (_recv,listener,cfg)=setup(temp.path(),2,Duration::from_secs(5));
    assert!(listener.address.ip().is_loopback());
    let sha=format!("{:x}",Sha256::digest(b"test audio"));
    let meta=json!({"recording_id":"sample","sha256":sha,"total_bytes":10}).to_string();
    assert_eq!(exchange(listener.address,cfg.clone(),"POST","/ingest/personal/start","bad",&meta).0,401);
    let (status,start)=exchange(listener.address,cfg.clone(),"POST","/ingest/personal/start","secret",&meta); assert_eq!(status,200);
    let uid=start["upload_id"].as_str().unwrap();
    assert_eq!(exchange(listener.address,cfg.clone(),"PUT",&format!("/ingest/personal/{uid}?offset=0"),"secret","test audio").0,200);
    assert_eq!(exchange(listener.address,cfg,"POST",&format!("/ingest/personal/{uid}/finish"),"secret",&json!({"sha256":sha}).to_string()).0,200);
    listener.shutdown();
    assert_eq!(fs::read(temp.path().join("recordings/personal/sample.wav")).unwrap(),b"test audio");
}

#[test]
fn stalled_handshake_times_out_and_capacity_is_released() {
    let temp=tempfile::tempdir().unwrap(); let (_recv,listener,cfg)=setup(temp.path(),1,Duration::from_millis(600));
    let mut first=TcpStream::connect(listener.address).unwrap(); first.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let mut second=TcpStream::connect(listener.address).unwrap(); second.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let mut byte=[0u8;1]; let closed=second.read(&mut byte);
    assert!(matches!(closed,Ok(0)) || matches!(closed,Err(ref e) if matches!(e.kind(),std::io::ErrorKind::ConnectionReset|std::io::ErrorKind::ConnectionAborted)));
    let started=Instant::now(); assert!(matches!(first.read(&mut byte),Ok(0)|Err(_))); assert!(started.elapsed()<Duration::from_secs(2));
    let meta=json!({"recording_id":"again","sha256":format!("{:x}",Sha256::digest(b"x")),"total_bytes":1}).to_string();
    assert_eq!(exchange(listener.address,cfg,"POST","/ingest/personal/start","secret",&meta).0,200);
    listener.shutdown();
}

#[test]
fn slow_header_cannot_extend_total_network_deadline() {
    let temp=tempfile::tempdir().unwrap(); let (_recv,listener,cfg)=setup(temp.path(),1,Duration::from_millis(600));
    let mut client=tls_client(listener.address,cfg);
    client.conn.complete_io(&mut client.sock).unwrap();
    for b in b"POST /" {
        if client.write_all(&[*b]).is_err() || client.flush().is_err() { break; }
        std::thread::sleep(Duration::from_millis(150));
    }
    let mut byte=[0u8;1]; let started=Instant::now();
    let result=client.read(&mut byte);
    assert!(!matches!(result,Ok(n) if n > 0));
    assert!(!matches!(result, Err(ref e) if matches!(e.kind(),std::io::ErrorKind::TimedOut|std::io::ErrorKind::WouldBlock)));
    assert!(started.elapsed()<Duration::from_secs(2));
    listener.shutdown();
}

#[test]
fn shutdown_does_not_delete_existing_partial_audio() {
    let temp=tempfile::tempdir().unwrap(); let (recv,listener,_cfg)=setup(temp.path(),1,Duration::from_millis(500));
    let sha=format!("{:x}",Sha256::digest(b"test audio"));
    let meta=json!({"recording_id":"sample","sha256":sha,"total_bytes":10});
    let uid=recv.start("personal","secret",&meta).body["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(recv.put("personal","secret",&uid,0,b"test ").status,200);
    let _slow=TcpStream::connect(listener.address).unwrap();
    listener.shutdown();
    assert_eq!(fs::read(temp.path().join(format!("recordings/.partial/{uid}.part"))).unwrap(),b"test ");
}

#[test]
fn tls_hash_failure_keeps_uploaded_bytes() {
    let temp=tempfile::tempdir().unwrap(); let (_recv,listener,cfg)=setup(temp.path(),2,Duration::from_secs(5));
    let sha=format!("{:x}",Sha256::digest(b"correct"));
    let meta=json!({"recording_id":"mismatch","sha256":sha,"total_bytes":7}).to_string();
    let (_,start)=exchange(listener.address,cfg.clone(),"POST","/ingest/personal/start","secret",&meta);
    let uid=start["upload_id"].as_str().unwrap();
    assert_eq!(exchange(listener.address,cfg.clone(),"PUT",&format!("/ingest/personal/{uid}?offset=0"),"secret","badbyte").0,200);
    assert_eq!(exchange(listener.address,cfg.clone(),"POST",&format!("/ingest/personal/{uid}/finish"),"secret",&json!({"sha256":sha}).to_string()).0,422);
    assert_eq!(exchange(listener.address,cfg,"POST","/ingest/personal/start","secret",&meta).1["offset"],0);
    listener.shutdown();
    let badsha=format!("{:x}",Sha256::digest(b"badbyte"));
    assert_eq!(fs::read(temp.path().join(format!("recordings/.quarantine/{uid}-{badsha}.bad"))).unwrap(),b"badbyte");
}
