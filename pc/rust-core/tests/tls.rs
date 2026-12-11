#![cfg(feature = "synthetic-receiver-tests")]
use eardrop_compat::{http::{serve_tls, tls_config_from_pem}, receiver::Receiver};
use rusqlite::Connection;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use rustls::pki_types::ServerName;
use serde_json::json;
use sha2::{Digest,Sha256};
use std::{fs, io::{Read,Write}, net::{TcpListener,TcpStream}, sync::Arc};
use tempfile::tempdir;

#[test]
fn tls_start_authenticates_and_roundtrips_over_loopback() {
    let dir=tempdir().unwrap();
    fs::write(dir.path().join("tokens.json"),json!([{"mode":"personal","sha256":format!("{:x}",Sha256::digest(b"secret"))}]).to_string()).unwrap();
    let db=Connection::open(dir.path().join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY,mode TEXT,start_iso TEXT,duration_s REAL,wav_path TEXT,status TEXT,error TEXT,meta TEXT,out_dir TEXT DEFAULT '');").unwrap(); drop(db);
    let recv=Receiver::new_for_synthetic_fixtures(dir.path().join("recordings"),dir.path().join("tokens.json"),dir.path().join("library.db")).unwrap();
    let generated=rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert_pem=generated.cert.pem(); let key_pem=generated.key_pair.serialize_pem();
    let cfg=tls_config_from_pem(cert_pem.as_bytes(),key_pem.as_bytes()).unwrap();
    let listener=TcpListener::bind("127.0.0.1:0").unwrap(); let addr=listener.local_addr().unwrap();
    let server=std::thread::spawn(move || { let (socket,_) = listener.accept().unwrap(); serve_tls(socket,Arc::new(cfg),&recv).unwrap(); });
    let mut roots=RootCertStore::empty(); roots.add(generated.cert.der().clone()).unwrap();
    let config=ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    let conn=ClientConnection::new(Arc::new(config),ServerName::try_from("localhost").unwrap()).unwrap();
    let mut stream=StreamOwned::new(conn,TcpStream::connect(addr).unwrap());
    let meta=json!({"recording_id":"abc","sha256":format!("{:x}",Sha256::digest(b"test audio")),"total_bytes":10});
    let body=serde_json::to_string(&meta).unwrap();
    write!(stream,"POST /ingest/personal/start HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer secret\r\nContent-Length: {}\r\n\r\n{}",body.len(),body).unwrap(); stream.flush().unwrap();
    let mut reply=String::new(); stream.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 200")); assert!(reply.contains("upload_id"));
    server.join().unwrap();
}

#[test]
fn tls_rejects_untrusted_certificate_without_accepting_upload() {
    let dir=tempdir().unwrap();
    fs::write(dir.path().join("tokens.json"),json!([{"mode":"personal","sha256":format!("{:x}",Sha256::digest(b"secret"))}]).to_string()).unwrap();
    let db=Connection::open(dir.path().join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY,mode TEXT,start_iso TEXT,duration_s REAL,wav_path TEXT,status TEXT,error TEXT,meta TEXT,out_dir TEXT DEFAULT '');").unwrap(); drop(db);
    let recv=Receiver::new_for_synthetic_fixtures(dir.path().join("recordings"),dir.path().join("tokens.json"),dir.path().join("library.db")).unwrap();
    let actual=rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let wrong=rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cfg=tls_config_from_pem(actual.cert.pem().as_bytes(),actual.key_pair.serialize_pem().as_bytes()).unwrap();
    let listener=TcpListener::bind("127.0.0.1:0").unwrap(); let addr=listener.local_addr().unwrap();
    let server=std::thread::spawn(move || { let (socket,_) = listener.accept().unwrap(); let _ = serve_tls(socket,Arc::new(cfg),&recv); });
    let mut roots=RootCertStore::empty(); roots.add(wrong.cert.der().clone()).unwrap();
    let config=ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    let conn=ClientConnection::new(Arc::new(config),ServerName::try_from("localhost").unwrap()).unwrap();
    let mut stream=StreamOwned::new(conn,TcpStream::connect(addr).unwrap());
    stream.sock.set_read_timeout(Some(std::time::Duration::from_secs(3))).unwrap();
    assert!(stream.conn.complete_io(&mut stream.sock).is_err());
    drop(stream);
    server.join().unwrap();
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(),0);
}

#[test]
fn tls_upload_is_resumable_and_rejects_bad_tokens() {
    let dir=tempdir().unwrap();
    fs::write(dir.path().join("tokens.json"),json!([{"mode":"personal","sha256":format!("{:x}",Sha256::digest(b"secret"))}]).to_string()).unwrap();
    let db=Connection::open(dir.path().join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY,mode TEXT,start_iso TEXT,duration_s REAL,wav_path TEXT,status TEXT,error TEXT,meta TEXT,out_dir TEXT DEFAULT '');").unwrap(); drop(db);
    let recv=Receiver::new_for_synthetic_fixtures(dir.path().join("recordings"),dir.path().join("tokens.json"),dir.path().join("library.db")).unwrap();
    let generated=rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cfg=Arc::new(tls_config_from_pem(generated.cert.pem().as_bytes(),generated.key_pair.serialize_pem().as_bytes()).unwrap());
    let listener=TcpListener::bind("127.0.0.1:0").unwrap(); let addr=listener.local_addr().unwrap();
    let server=std::thread::spawn(move || { for _ in 0..6 { let (socket,_) = listener.accept().unwrap(); serve_tls(socket,cfg.clone(),&recv).unwrap(); } });
    let mut roots=RootCertStore::empty(); roots.add(generated.cert.der().clone()).unwrap();
    let client=Arc::new(ClientConfig::builder().with_root_certificates(roots).with_no_client_auth());
    let exchange=|method:&str,path:&str,token:&str,body:&str| {
        let conn=ClientConnection::new(client.clone(),ServerName::try_from("localhost").unwrap()).unwrap();
        let mut stream=StreamOwned::new(conn,TcpStream::connect(addr).unwrap());
        write!(stream,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap(); stream.flush().unwrap();
        let mut response=String::new(); stream.read_to_string(&mut response).unwrap();
        let (head,body)=response.split_once("\r\n\r\n").unwrap();
        (head.split_whitespace().nth(1).unwrap().parse::<u16>().unwrap(),serde_json::from_str::<serde_json::Value>(body).unwrap())
    };
    let sha=format!("{:x}",Sha256::digest(b"test audio"));
    let meta=json!({"recording_id":"abc","sha256":sha,"total_bytes":10}).to_string();
    assert_eq!(exchange("POST","/ingest/personal/start","bad",&meta).0,401);
    let (status,start)=exchange("POST","/ingest/personal/start","secret",&meta); assert_eq!(status,200);
    let uid=start["upload_id"].as_str().unwrap();
    assert_eq!(exchange("PUT",&format!("/ingest/personal/{uid}?offset=0"),"secret","test ").1["received"],5);
    assert_eq!(exchange("POST","/ingest/personal/start","secret",&meta).1["offset"],5);
    assert_eq!(exchange("PUT",&format!("/ingest/personal/{uid}?offset=5"),"secret","audio").1["received"],10);
    assert_eq!(exchange("POST",&format!("/ingest/personal/{uid}/finish"),"secret",&json!({"sha256":sha}).to_string()).0,200);
    server.join().unwrap();
    assert_eq!(fs::read(dir.path().join("recordings/personal/abc.wav")).unwrap(),b"test audio");
}
