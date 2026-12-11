//! Synthetic, scoped-thread ownership experiment; no I2S or filesystem access.
//! This mutex covers mock writes and is NOT a realtime device design: real SD
//! writes must never hold the lock needed by the I2S reader.
use eardrop_firmware_core::{recording::{Session,Sink}, recording_ownership::{Owner,RecordingResource,FinishError},wav_header};
use std::{sync::{Mutex,mpsc},thread};
#[derive(Default)] struct File { bytes:Vec<u8>,pos:usize }
impl Sink for File {type Error=();
 fn write_all(&mut self,b:&[u8])->Result<(),()>{let end=self.pos+b.len();self.bytes.resize(self.bytes.len().max(end),0);self.bytes[self.pos..end].copy_from_slice(b);self.pos=end;Ok(())}
 fn seek(&mut self,n:u64)->Result<(),()>{self.pos=n as usize;Ok(())} fn flush(&mut self)->Result<(),()>{Ok(())}
}
struct Flow<'a>{session:Mutex<Option<Session<'a,File>>>,result:Option<File>}
impl RecordingResource for Flow<'_> {type Error=();fn finalize_and_flush(&mut self)->Result<(),()>{
 let session=self.session.get_mut().map_err(|_|())?.take().ok_or(())?;
 let (file,_)=session.finish().map_err(|_|())?;self.result=Some(file);Ok(())
}}
#[test] fn synthetic_audio_flows_concurrently_and_flushes_after_both_workers_exit() {
 let mut ring=[0;16];let mut scratch=[0;4];
 let session=Session::start(File::default(),&mut ring,&mut scratch,16000).unwrap();
 let owner=Owner::new(Flow{session:Mutex::new(Some(session)),result:None});
 let reader=owner.task_lease();let writer=owner.task_lease();
 thread::scope(|scope| {
  let (ready_tx,ready_rx)=mpsc::sync_channel::<()>(0);let (done_tx,done_rx)=mpsc::sync_channel::<()>(0);
  scope.spawn(move||{for block in [[1,2,3,4],[5,6,7,8],[9,10,11,12]] {
   reader.resource().session.lock().unwrap().as_mut().unwrap().push(&block).unwrap();
   ready_tx.send(()).unwrap();done_rx.recv().unwrap();
  }});
  scope.spawn(move||{while ready_rx.recv().is_ok(){
   writer.resource().session.lock().unwrap().as_mut().unwrap().write_pending(false).unwrap();
   done_tx.send(()).unwrap();
  }});
 });
 let flow=match owner.try_finish(){Ok(f)=>f,Err(FinishError::TasksRunning(_))=>panic!("workers remain"),Err(FinishError::Flush{..})=>panic!("flush failed")};
 let bytes=flow.result.unwrap().bytes;let mut expected=wav_header(16000,12).to_vec();expected.extend(1..=12);assert_eq!(bytes,expected);
}
