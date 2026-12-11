use eardrop_firmware_core::{pinned_tls::{self,PeerSession},PinFailure};
use std::{cell::Cell,rc::Rc};
#[path = "../../rust-device/src/pinned_tls/hostname.rs"]
mod hostname;

#[test]
fn ffi_hostname_terminates_at_the_end_of_a_substring() {
    let buffer = "pc.local/after-host";
    let (name, len) = hostname::for_esp_tls(&buffer[..8]).unwrap();
    assert_eq!(len, 8);
    assert_eq!(name.as_bytes_with_nul(), b"pc.local\0");
}

#[test]
fn ffi_hostname_rejects_empty_and_interior_nul() {
    assert!(hostname::for_esp_tls("").is_none());
    assert!(hostname::for_esp_tls("pc\0.local").is_none());
}
const PIN:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
struct Session { cert:Option<&'static str>, writes:Rc<Cell<u32>>, closes:Rc<Cell<u32>> }
impl PeerSession for Session {type Error=();fn leaf_sha256(&self)->Option<&str>{self.cert} fn write(&mut self,b:&[u8])->Result<usize,()>{self.writes.set(self.writes.get()+1);Ok(b.len())}}
impl Drop for Session {fn drop(&mut self){self.closes.set(self.closes.get()+1)}}
#[test] fn wrong_or_missing_pin_closes_without_writing() {
 for (cert,pin,expected) in [(Some(PIN),"",PinFailure::Invalid),(None,PIN,PinFailure::MissingCertificate),(Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),PIN,PinFailure::Mismatch)] {
  let writes=Rc::new(Cell::new(0));let closes=Rc::new(Cell::new(0));
  let session=Session{cert,writes:writes.clone(),closes:closes.clone()};
  assert!(matches!(pinned_tls::verify(session,pin),Err(x) if x==expected));
  assert_eq!(writes.get(),0);assert_eq!(closes.get(),1);
 }
}
#[test] fn correct_pin_allows_writing_only_on_verified_session() {
 let writes=Rc::new(Cell::new(0));let closes=Rc::new(Cell::new(0));
 let session=Session{cert:Some(PIN),writes:writes.clone(),closes:closes.clone()};
 let mut verified=pinned_tls::verify(session,PIN).ok().unwrap();assert_eq!(verified.write(b"test"),Ok(4));
 assert_eq!(writes.get(),1);drop(verified);assert_eq!(closes.get(),1);
}
