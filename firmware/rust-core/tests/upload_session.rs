use eardrop_firmware_core::{upload_session::{self,Connection,Transport,Request,Reply,Error},PinFailure};
use std::collections::VecDeque;
const PIN:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
struct Fake { pin:Option<&'static str>, replies:VecDeque<Reply<'static>>, sends:usize, requests:Vec<String>, waits:usize, abort:bool }
impl Fake { fn new(pin:Option<&'static str>, r:Vec<Reply<'static>>)->Self {Self{pin,replies:r.into(),sends:0,requests:vec![],waits:0,abort:false}} }
struct Conn<'a>(&'a mut Fake);
impl Connection for Conn<'_> {
 type Error=(); fn peer_sha256(&self)->Option<&str>{self.0.pin}
 fn send<'a>(&mut self,token:&str,r:Request<'_>)->Result<Reply<'a>,()> {
  assert_eq!(token,"secret"); self.0.sends+=1;
  self.0.requests.push(match r { Request::Start{..}=>"start".into(), Request::Put{offset,len,..}=>format!("put:{offset}:{len}"),Request::Finish{..}=>"finish".into() });
  Ok(self.0.replies.pop_front().unwrap())
 }
}
impl Transport for Fake {
 type Error=(); type Connection<'a>=Conn<'a>;
 fn connect(&mut self,_:bool)->Result<Conn<'_>,()>{Ok(Conn(self))}
 fn wait(&mut self,_:u32)->bool {self.waits+=1; !self.abort} fn aborted(&self)->bool {self.abort}
}
fn run(f:&mut Fake)->Result<(),Error<()>> { upload_session::upload(f,PIN,"secret","meeting",b"{}",SHA,10) }
#[test] fn resume_then_finish_after_ack() {
 let mut f=Fake::new(Some(PIN),vec![Reply::Start{id:"abc",offset:4,done:false},Reply::Received(10),Reply::Ack]);
 assert_eq!(run(&mut f),Ok(())); assert_eq!(f.requests,["start","put:4:6","finish"]);
}
#[test] fn mismatch_and_missing_certificate_never_expose_token() {
 for (pin,fail) in [(Some(SHA),PinFailure::Mismatch),(None,PinFailure::MissingCertificate)] {
  let mut f=Fake::new(pin,vec![]); assert_eq!(run(&mut f),Err(Error::Pin(fail))); assert_eq!(f.sends,0);
 }
}
#[test] fn authorization_conflict_and_ack_are_distinct() {
 for (reply,expected) in [(Reply::Auth,Error::Auth),(Reply::Conflict,Error::Conflict),(Reply::Invalid,Error::Server)] {
  let mut f=Fake::new(Some(PIN),vec![reply]); assert_eq!(run(&mut f),Err(expected));
 }
}
#[test] fn resync_and_retry_are_bounded_and_abort_stops() {
 let mut f=Fake::new(Some(PIN),vec![Reply::Retry,Reply::Start{id:"x",offset:4,done:false},Reply::Offset(2),Reply::Received(10),Reply::Ack]);
 assert_eq!(run(&mut f),Ok(())); assert_eq!(f.waits,1); assert_eq!(f.requests,["start","start","put:4:6","put:2:8","finish"]);
 let mut f=Fake::new(Some(PIN),vec![]); f.abort=true; assert_eq!(run(&mut f),Err(Error::Aborted)); assert_eq!(f.sends,0);
}
#[test] fn revalidates_pin_on_every_connection() {
 struct Changing { sends:usize }
 struct ChangedConn<'a>(&'a mut Changing);
 impl Connection for ChangedConn<'_> { type Error=(); fn peer_sha256(&self)->Option<&str>{Some(if self.0.sends==0{PIN}else{SHA})}
 fn send<'a>(&mut self,_:&str,_:Request<'_>)->Result<Reply<'a>,()>{self.0.sends+=1;Ok(Reply::Start{id:"x",offset:0,done:false})} }
 impl Transport for Changing {type Error=();type Connection<'a>=ChangedConn<'a>;fn connect(&mut self,_:bool)->Result<ChangedConn<'_>,()>{Ok(ChangedConn(self))} fn wait(&mut self,_:u32)->bool{true} fn aborted(&self)->bool{false}}
 let mut f=Changing{sends:0}; assert_eq!(upload_session::upload(&mut f,PIN,"secret","meeting",b"{}",SHA,10),Err(Error::Pin(PinFailure::Mismatch))); assert_eq!(f.sends,1);
}
