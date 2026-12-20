use eardrop_firmware_core::upload_json::{self,Error,Phase,Response};
const SHA:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
#[test] fn encode_start_finish_preserving_metadata_and_escaping() {
 let bytes=upload_json::start(br#"{"device_id":"a\"b","sha256":"old","total_bytes":1}"#,SHA,42).unwrap();
 let v:serde_json::Value=serde_json::from_slice(&bytes).unwrap();
 assert_eq!(v["device_id"],"a\"b"); assert_eq!(v["sha256"],SHA); assert_eq!(v["total_bytes"],42);
 assert_eq!(upload_json::finish(SHA).unwrap(),format!("{{\"sha256\":\"{SHA}\"}}").as_bytes());
 assert_eq!(upload_json::start(br#"{"x":1,"x":2}"#,SHA,1),Err(Error::InvalidJson));
 assert!(upload_json::finish("bad").is_err());
}
#[test] fn valid_protocol_replies() {
 assert_eq!(upload_json::response(Phase::Start,200,br#"{"upload_id":"x","offset":4,"done":false}"#),Ok(Response::Start{id:"x".into(),offset:4,done:false}));
 assert_eq!(upload_json::response(Phase::Put,200,br#"{"received":8}"#),Ok(Response::Received(8)));
 assert_eq!(upload_json::response(Phase::Finish,200,br#"{"ok":true}"#),Ok(Response::Ack));
 assert_eq!(upload_json::response(Phase::Put,409,br#"{"offset":2}"#),Ok(Response::Offset(2)));
 assert_eq!(upload_json::response(Phase::Start,409,br#"{"error":"id_conflict"}"#),Ok(Response::Conflict));
 assert_eq!(upload_json::response(Phase::Start,401,b""),Ok(Response::Auth));
 assert_eq!(upload_json::response(Phase::Put,410,b""),Ok(Response::Expired));
 assert_eq!(upload_json::response(Phase::Put,503,b""),Ok(Response::Retry));
}
#[test] fn rejects_nonjson_types_duplicates_and_false_success() {
 for body in [b"<html>".as_slice(),br#"{"ok":true,"ok":true}"#,br#"{"ok":1}"#,br#"{"ok":false}"#,br#"{"ok":true} trailing"#] {
  assert!(upload_json::response(Phase::Finish,200,body).is_err());
 }
 for body in [br#"{"received":-1}"#.as_slice(),br#"{"received":1.5}"#,br#"{"received":"4"}"#] {
  assert!(upload_json::response(Phase::Put,200,body).is_err());
 }
 assert!(upload_json::response(Phase::Start,200,br#"{"upload_id":"x"}"#).is_err());
 assert!(upload_json::response(Phase::Put,409,br#"{"error":"unknown"}"#).is_err());
}
