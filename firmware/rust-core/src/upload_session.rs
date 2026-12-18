//! Mock-only upload protocol. HTTP adapter must parse real JSON strictly and
//! bind peer verification and request to the same TLS connection.
extern crate alloc;
use alloc::string::String;
use crate::{pin_check, PinFailure};
use crate::upload_plan::{next_chunk, retry_delay_ms, ChunkSizer};

pub enum Request<'a> {
    Start { mode: &'a str, metadata_json: &'a [u8] },
    Put { mode: &'a str, id: &'a str, offset: u64, len: u32 },
    Finish { mode: &'a str, id: &'a str, sha256: &'a str },
}
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Start { id: String, offset: u64, done: bool }, Received(u64), Offset(u64),
    Ack, Conflict, Auth, Expired, Retry, Invalid,
}
/// A connection owns one TLS session; `send` must use that exact session.
/// In CA mode `connect` must reject invalid chains and hostnames; in pin mode
/// `peer_sha256` must be computed from the actual peer certificate DER.
pub trait Connection {
    type Error;
    fn peer_sha256(&self) -> Option<&str>;
    fn send(&mut self, token: &str, request: Request<'_>) -> Result<Reply, Self::Error>;
}
pub trait Transport {
    type Error;
    type Connection<'a>: Connection<Error=Self::Error> where Self:'a;
    fn connect(&mut self, pin: &str) -> Result<Self::Connection<'_>, Error<Self::Error>>;
    fn wait(&mut self, millis: u32) -> bool; // false if aborted
    fn aborted(&self) -> bool;
    fn progress(&mut self, _offset: u64, _total: u64) {}
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> { Network(E), Pin(PinFailure), Auth, Conflict, Server, Aborted, RetryExhausted }
fn exchange<T:Transport>(t:&mut T, pin:&str, token:&str, request:Request<'_>) -> Result<Reply, Error<T::Error>> {
    if t.aborted() { return Err(Error::Aborted); }
    // Reject malformed configured pins before any network or credential use.
    if !pin.is_empty() && crate::pin_normalize(pin).is_none() { return Err(Error::Pin(PinFailure::Invalid)); }
    let mut connection=t.connect(pin)?;
    if !pin.is_empty() {
        let failure=pin_check(pin,connection.peer_sha256().unwrap_or(""));
        if failure != PinFailure::None { return Err(Error::Pin(failure)); }
    }
    connection.send(token,request).map_err(Error::Network)
}
/// The transport owns strict JSON decoding, request encoding, WAV reading and
/// connection timeouts. The caller marks sent only after this returns Ok.
pub fn upload<T:Transport>(t:&mut T, pin:&str, token:&str, mode:&str, metadata_json:&[u8], sha:&str, total:u64) -> Result<(),Error<T::Error>> {
    if !matches!(mode,"personal"|"meeting") || sha.len()!=64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(Error::Server); }
    let start_body=crate::upload_json::start(metadata_json,sha,total).map_err(|_|Error::Server)?;
    let mut id_buf=[0u8;128]; let mut id_len=0usize; let mut offset=0u64;
    let mut restart=true; let mut restarted=false; let mut retries=0; let mut resyncs=0;
    let mut sizer=ChunkSizer::default();
    let mut reported = None;
    loop {
        if t.aborted() { return Err(Error::Aborted); }
        if !restart && reported != Some(offset) {
            t.progress(offset, total);
            reported = Some(offset);
        }
        let result=if restart {
            exchange(t,pin,token,Request::Start { mode, metadata_json:&start_body })
        } else {
            let id=core::str::from_utf8(&id_buf[..id_len]).map_err(|_|Error::Server)?;
            let c=next_chunk(total,offset,sizer.bytes());
            if c.len==0 { exchange(t,pin,token,Request::Finish { mode,id,sha256:sha }) }
            else { exchange(t,pin,token,Request::Put { mode,id,offset:c.offset,len:c.len }) }
        };
        let reply=match result { Ok(reply)=>reply, Err(Error::Network(_))=>Reply::Retry, Err(other)=>return Err(other) };
        match reply {
            Reply::Start{id,offset:off,done} if restart && !id.is_empty() && id.len()<=id_buf.len() && off<=total => {
                // Restrict IDs to unescaped safe path components.
                if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b==b'-' || b==b'_') { return Err(Error::Server); }
                id_len=id.len(); id_buf[..id_len].copy_from_slice(id.as_bytes()); offset=if done {total} else {off}; restart=false; retries=0;
            }
            Reply::Received(off) if !restart && offset<total && off>offset && off<=total => { offset=off; retries=0; sizer.on_success(); }
            Reply::Offset(off) if !restart && off<total && off!=offset => { resyncs+=1; if resyncs>8 {return Err(Error::Server)} offset=off; }
            Reply::Ack if !restart && offset==total => return Ok(()),
            Reply::Expired if !restart && !restarted => { restarted=true; restart=true; retries=0; }
            Reply::Retry => {
                retries+=1; if retries>if restart {3} else {5} { return Err(Error::RetryExhausted); }
                if !restart {sizer.on_failure();} if !t.wait(retry_delay_ms(retries-1)) {return Err(Error::Aborted)}
            }
            Reply::Auth => return Err(Error::Auth), Reply::Conflict => return Err(Error::Conflict),
            _ => return Err(Error::Server),
        }
    }
}
