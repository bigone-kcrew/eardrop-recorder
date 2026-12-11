//! JSON framing only: no logging, transport, credentials, or network access.
extern crate alloc;
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Deserializer, de::{MapAccess, Visitor, Error as DeError}};
use core::fmt;
use serde_json::{Map, Value};

#[derive(Debug, PartialEq, Eq)]
pub enum Error { InvalidJson, InvalidFields }
#[derive(Debug, PartialEq, Eq)]
pub enum Response { Start { id:String, offset:u64, done:bool }, Received(u64), Offset(u64), Ack, Conflict, Auth, Expired, Retry }
#[derive(Clone,Copy)] pub enum Phase { Start, Put, Finish }
// Struct deserialization rejects duplicate known keys. Unknown fields remain
// forward-compatible. JSON types must match; floats/negative offsets fail.
#[derive(Deserialize)] struct Body {
    upload_id: Option<String>, offset: Option<u64>, done: Option<bool>,
    received: Option<u64>, ok: Option<bool>, error: Option<String>,
}
struct UniqueObject(Map<String, Value>);
impl<'de> Deserialize<'de> for UniqueObject {
    fn deserialize<D:Deserializer<'de>>(deserializer:D)->Result<Self,D::Error> {
        struct ObjectVisitor;
        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value=UniqueObject;
            fn expecting(&self,f:&mut fmt::Formatter)->fmt::Result { f.write_str("JSON object with unique keys") }
            fn visit_map<M:MapAccess<'de>>(self,mut access:M)->Result<Self::Value,M::Error> {
                let mut obj=Map::new();
                while let Some((key,value))=access.next_entry::<String,Value>()? {
                    if obj.insert(key,value).is_some() { return Err(M::Error::custom("duplicate key")); }
                }
                Ok(UniqueObject(obj))
            }
        }
        deserializer.deserialize_map(ObjectVisitor)
    }
}
fn valid_sha(sha:&str)->bool { sha.len()==64 && sha.bytes().all(|b|b.is_ascii_hexdigit()) }
pub fn start(metadata_json:&[u8], sha:&str, total:u64)->Result<Vec<u8>,Error> {
    if !valid_sha(sha) { return Err(Error::InvalidFields); }
    let UniqueObject(mut obj)=serde_json::from_slice(metadata_json).map_err(|_|Error::InvalidJson)?;
    obj.insert("sha256".into(),Value::String(sha.into())); obj.insert("total_bytes".into(),Value::from(total));
    serde_json::to_vec(&obj).map_err(|_|Error::InvalidJson)
}
pub fn finish(sha:&str)->Result<Vec<u8>,Error> {
    if !valid_sha(sha) {return Err(Error::InvalidFields)}
    let mut obj=Map::new(); obj.insert("sha256".into(),Value::String(sha.into()));
    serde_json::to_vec(&obj).map_err(|_|Error::InvalidJson)
}
/// Parse only expected status/body combinations; never treat invalid 200 as ACK.
pub fn response(phase:Phase, status:u16, json:&[u8])->Result<Response,Error> {
    if status==401 || status==403 { return Ok(Response::Auth); }
    if status==410 && !matches!(phase,Phase::Start) {return Ok(Response::Expired)}
    if (500..600).contains(&status) {return Ok(Response::Retry)}
    if status!=200 && status!=409 { return Err(Error::InvalidFields); }
    let body:Body=serde_json::from_slice(json).map_err(|_|Error::InvalidJson)?;
    if status==409 {
        if body.error.as_deref()==Some("id_conflict") {return Ok(Response::Conflict)}
        return body.offset.map(Response::Offset).ok_or(Error::InvalidFields);
    }
    match phase {
        Phase::Start => {
            let id=body.upload_id.filter(|s|!s.is_empty()).ok_or(Error::InvalidFields)?;
            Ok(Response::Start { id, offset:body.offset.ok_or(Error::InvalidFields)?, done:body.done.unwrap_or(false) })
        }
        Phase::Put => body.received.map(Response::Received).ok_or(Error::InvalidFields),
        Phase::Finish if body.ok==Some(true) => Ok(Response::Ack),
        Phase::Finish => Err(Error::InvalidFields),
    }
}

impl From<Response> for crate::upload_session::Reply {
    fn from(value:Response)->Self {
        use crate::upload_session::Reply;
        match value {
            Response::Start {id,offset,done} => Reply::Start {id,offset,done},
            Response::Received(n)=>Reply::Received(n), Response::Offset(n)=>Reply::Offset(n),
            Response::Ack=>Reply::Ack, Response::Conflict=>Reply::Conflict,
            Response::Auth=>Reply::Auth, Response::Expired=>Reply::Expired, Response::Retry=>Reply::Retry,
        }
    }
}
