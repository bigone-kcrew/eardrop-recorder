#![cfg(feature = "synthetic-receiver-tests")]
use eardrop_compat::{http::serve_http, receiver::Receiver};
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::{self, Read, Write}, path::Path};
use tempfile::tempdir;

struct Pipe { input: Vec<u8>, consumed: usize, output: Vec<u8> }
impl Read for Pipe { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { let n = b.len().min(self.input.len()-self.consumed); b[..n].copy_from_slice(&self.input[self.consumed..self.consumed+n]); self.consumed += n; Ok(n) } }
impl Write for Pipe { fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.output.extend_from_slice(b); Ok(b.len()) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
fn setup(p: &Path) -> Receiver {
    fs::write(p.join("tokens.json"), json!([{"mode":"personal", "sha256":format!("{:x}",Sha256::digest(b"secret"))}]).to_string()).unwrap();
    let db=Connection::open(p.join("library.db")).unwrap();
    db.execute_batch("CREATE TABLE recordings (rid TEXT PRIMARY KEY,mode TEXT,start_iso TEXT,duration_s REAL,wav_path TEXT,status TEXT,error TEXT,meta TEXT,out_dir TEXT DEFAULT '');").unwrap();
    drop(db); Receiver::new_for_synthetic_fixtures(p.join("recordings"),p.join("tokens.json"),p.join("library.db")).unwrap()
}
fn request(recv:&Receiver, method:&str, path:&str, token:&str, body:&[u8]) -> (u16, Value) {
    let head=format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n",body.len());
    let mut pipe=Pipe {input:[head.as_bytes(),body].concat(),consumed:0,output:Vec::new()};
    serve_http(&mut pipe,recv).unwrap();
    let text=std::str::from_utf8(&pipe.output).unwrap();
    let (headers,body)=text.split_once("\r\n\r\n").unwrap();
    let status=headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status,serde_json::from_str(body).unwrap())
}
#[test]
fn http_upload_resume_and_errors() {
    let dir=tempdir().unwrap(); let recv=setup(dir.path());
    let sha=format!("{:x}",Sha256::digest(b"test audio"));
    let meta=json!({"recording_id":"abc","sha256":sha,"total_bytes":10,"start":"2026-12-01T00:00:00Z"});
    let body=serde_json::to_vec(&meta).unwrap();
    assert_eq!(request(&recv,"POST","/ingest/personal/start","bad",&body).0,401);
    let (status,v)=request(&recv,"POST","/ingest/personal/start","secret",&body); assert_eq!(status,200);
    let uid=v["upload_id"].as_str().unwrap(); let path=format!("/ingest/personal/{uid}?offset=0");
    assert_eq!(request(&recv,"PUT",&path,"secret",b"test ").1["received"],5);
    assert_eq!(request(&recv,"PUT",&path,"secret",b"test ").1["received"],5);
    assert_eq!(request(&recv,"POST","/ingest/personal/start","secret",&body).1["offset"],5);
    assert_eq!(request(&recv,"PUT",&format!("/ingest/personal/{uid}?offset=7"),"secret",b"x").0,409);
    assert_eq!(request(&recv,"PUT",&format!("/ingest/personal/{uid}?offset=5"),"secret",b"audio").0,200);
    let finish=serde_json::to_vec(&json!({"sha256":sha})).unwrap();
    assert_eq!(request(&recv,"POST",&format!("/ingest/personal/{uid}/finish"),"secret",&finish).0,200);
    assert_eq!(request(&recv,"POST",&format!("/ingest/personal/{uid}/finish"),"secret",&finish).0,200);
}
#[test]
fn refuses_unauthorized_before_reading_body_and_rejects_large_request() {
    let dir=tempdir().unwrap(); let recv=setup(dir.path());
    let h=b"POST /ingest/personal/start HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer bad\r\nContent-Length: 1000000\r\n\r\n";
    let mut pipe=Pipe {input:[h.as_slice(),b"secret-body"].concat(),consumed:0,output:Vec::new()};
    serve_http(&mut pipe,&recv).unwrap(); assert_eq!(pipe.consumed,h.len());
    assert!(std::str::from_utf8(&pipe.output).unwrap().starts_with("HTTP/1.1 401"));
    let h=b"POST /ingest/personal/start HTTP/1.1\r\nAuthorization: Bearer secret\r\nContent-Length: 1048576\r\n\r\n";
    let mut pipe=Pipe {input:h.to_vec(),consumed:0,output:Vec::new()}; serve_http(&mut pipe,&recv).unwrap();
    assert!(std::str::from_utf8(&pipe.output).unwrap().starts_with("HTTP/1.1 413"));
}

#[test]
fn rejects_ambiguous_lengths_transfer_encoding_and_short_body() {
    let dir=tempdir().unwrap(); let recv=setup(dir.path());
    for headers in [
        "Content-Length: 1\r\nContent-Length: 2\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Content-Length: -1\r\n",
        "Content-Length: not-a-number\r\n",
        "Content-Length: 10\r\n",
    ] {
        let h=format!("POST /ingest/personal/start HTTP/1.1\r\nAuthorization: Bearer secret\r\n{headers}\r\n");
        let mut pipe=Pipe {input:h.into_bytes(),consumed:0,output:Vec::new()}; serve_http(&mut pipe,&recv).unwrap();
        assert!(std::str::from_utf8(&pipe.output).unwrap().starts_with("HTTP/1.1 400"));
    }
    assert_eq!(fs::read_dir(dir.path().join("recordings/.partial")).unwrap().count(),0);
}
