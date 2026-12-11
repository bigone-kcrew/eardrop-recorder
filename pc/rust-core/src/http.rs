//! Experimental single-request HTTP adapter for fixture tests only.
//! No listener is provided; never expose this prototype to a network.
use crate::receiver::{Receiver, Response};
use serde_json::{json, Value};
use std::io::{self, Read, Write};

const MAX_HEADERS: usize = 16 * 1024;
const MAX_JSON: usize = 1024 * 1024;
const MAX_CHUNK: usize = 10 * 1024 * 1024;

enum Route<'a> { Start(&'a str), Put(&'a str, &'a str, &'a str), Finish(&'a str, &'a str) }
fn error(status: u16, code: &str) -> Response { Response { status, body: json!({"error": code}) } }
fn reply<S: Write>(stream: &mut S, value: Response) -> io::Result<()> {
    let body = serde_json::to_vec(&value.body)?;
    let reason = match value.status { 200=>"OK", 400=>"Bad Request", 401=>"Unauthorized", 403=>"Forbidden", 404=>"Not Found", 409=>"Conflict", 410=>"Gone", 413=>"Payload Too Large", 422=>"Unprocessable Entity", 503=>"Service Unavailable", 507=>"Insufficient Storage", _=>"Error" };
    write!(stream, "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",value.status,reason,body.len())?;
    stream.write_all(&body)?; stream.flush()
}

/// Processes exactly one request; caller owns the connection and its timeout.
pub fn serve_http<S: Read+Write>(stream: &mut S, receiver: &Receiver) -> io::Result<()> {
    let mut raw = Vec::new();
    loop {
        let mut c = [0u8;1];
        if stream.read_exact(&mut c).is_err() { return Ok(()); }
        raw.push(c[0]);
        if raw.ends_with(b"\r\n\r\n") { break; }
        if raw.len() >= MAX_HEADERS { return reply(stream,error(400,"bad_headers")); }
    }
    let text = match std::str::from_utf8(&raw) { Ok(v)=>v, Err(_)=>return reply(stream,error(400,"bad_headers")) };
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let (method,target,version) = match (first.next(),first.next(),first.next(),first.next()) {
        (Some(m),Some(t),Some(v),None) if v=="HTTP/1.1" || v=="HTTP/1.0" => (m,t,v),
        _ => return reply(stream,error(400,"bad_request")),
    };
    let _ = version;
    let (path,query) = target.split_once('?').unwrap_or((target,""));
    let parts: Vec<&str> = path.split('/').collect();
    let route = match (method,parts.as_slice()) {
        ("POST",["","ingest",m,"start"]) if !m.is_empty()=>Route::Start(m),
        ("POST",["","ingest",m,id,"finish"]) if !m.is_empty() && !id.is_empty()=>Route::Finish(m,id),
        ("PUT",["","ingest",m,id]) if !m.is_empty() && !id.is_empty()=>Route::Put(m,id,query),
        _=>return reply(stream,error(404,"not_found")),
    };
    let mut authorization = None; let mut content_length = None;
    for line in lines {
        if line.is_empty() { continue; }
        let (name,value) = match line.split_once(':') { Some(v)=>v, None=>return reply(stream,error(400,"bad_headers")) };
        if name.eq_ignore_ascii_case("transfer-encoding") { return reply(stream,error(400,"bad_headers")); }
        if name.eq_ignore_ascii_case("authorization") {
            if authorization.is_some() { return reply(stream,error(400,"bad_headers")); }
            authorization=Some(value.trim());
        }
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() { return reply(stream,error(400,"bad_content_length")); }
            content_length=Some(value.trim());
        }
    }
    let token=authorization.unwrap_or("").strip_prefix("Bearer ").unwrap_or("");
    let (mode,cap)=match route { Route::Start(m)|Route::Finish(m,_) => (m,MAX_JSON), Route::Put(m,_,_) => (m,MAX_CHUNK) };
    if let Some(error)=receiver.check(mode,token) { return reply(stream,error); }
    let length=match content_length.unwrap_or("0").parse::<usize>() { Ok(n)=>n, Err(_)=>return reply(stream,error(400,"bad_content_length")) };
    if length>=cap { return reply(stream,error(413,"too_large")); }
    let mut body=vec![0u8;length];
    if stream.read_exact(&mut body).is_err() { return reply(stream,error(400,"incomplete_body")); }
    let result=match route {
        Route::Start(mode)=>{
            let meta=serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            receiver.start(mode,token,&meta)
        },
        Route::Finish(mode,uid)=>{
            let data=serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            match data.get("sha256").and_then(Value::as_str) { Some(sha)=>receiver.finish(mode,token,uid,sha), None=>error(400,"bad_body") }
        },
        Route::Put(mode,uid,query)=>{
            let offset=query.split('&').filter_map(|p|p.split_once('=')).find(|(k,_)|*k=="offset")
                .and_then(|(_,v)|v.parse::<u64>().ok()).unwrap_or(u64::MAX);
            receiver.put(mode,token,uid,offset,&body)
        },
    };
    reply(stream,result)
}

/// Builds a temporary or existing PEM identity without generating new keys.
pub fn tls_config_from_pem(cert_pem: &[u8], key_pem: &[u8]) -> io::Result<rustls::ServerConfig> {
    let certs = rustls_pemfile::certs(&mut io::Cursor::new(cert_pem)).collect::<Result<Vec<_>, _>>()?;
    let key = rustls_pemfile::private_key(&mut io::Cursor::new(key_pem))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData,"missing private key"))?;
    rustls::ServerConfig::builder().with_no_client_auth().with_single_cert(certs,key)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData,"invalid TLS identity"))
}

/// Test-only loopback TLS connection handler. It refuses non-loopback peers.
pub fn serve_tls(socket: std::net::TcpStream, config: std::sync::Arc<rustls::ServerConfig>, receiver: &Receiver) -> io::Result<()> {
    if !socket.peer_addr()?.ip().is_loopback() { return Err(io::Error::new(io::ErrorKind::PermissionDenied,"loopback only")); }
    socket.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
    socket.set_write_timeout(Some(std::time::Duration::from_secs(30)))?;
    let conn = rustls::ServerConnection::new(config).map_err(|_| io::Error::other("TLS setup failed"))?;
    let mut stream = rustls::StreamOwned::new(conn, socket);
    serve_http(&mut stream,receiver)?;
    stream.conn.send_close_notify();
    stream.flush()
}
