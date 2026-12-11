//! Synthetic-only UI bridge. Does not accept user paths or LLM settings.
use eardrop_compat::merge::{Segment,Turn,Utterance};
use eardrop_process_experiment::{Engine,LlmSettings,Mode};
use eardrop_worker_experiment::{Job,Stage,Worker};
use serde_json::Value;
use std::{path::Path,sync::{atomic::{AtomicBool,Ordering},mpsc::{self,Receiver}},thread,time::Duration};

struct Synthetic;
impl Engine for Synthetic {
 fn stt(&self,_:&Path,cancel:&AtomicBool)->Result<Vec<Segment>,()> {
  for _ in 0..40 {if cancel.load(Ordering::SeqCst) {return Err(())} thread::sleep(Duration::from_millis(25));}
  Ok(vec![Segment{start:0.,end:1.,text:"이 문장은 녹음이 아닌 합성 시험입니다.".into()}])
 }
 fn diarize(&self,_:&Path,_:&AtomicBool)->Result<Vec<Turn>,()> {Err(())}
 fn summarize(&self,_:&LlmSettings<'_>,_:&[Utterance],_:&str,_:&str)->Result<Value,()> {Err(())}
}
pub struct Demo { worker:Option<Worker>, current:Option<u64>, closing:Option<Receiver<()>> }
impl Default for Demo { fn default()->Self {Self::new()} }
impl Demo {
 pub fn new()->Self {Self{worker:Some(Worker::new(Synthetic)),current:None,closing:None}}
 pub fn start(&mut self)->bool {
  let Some(worker)=self.worker.as_ref() else {return false};
  if let Some(id)=self.current { if let Some(s)=worker.snapshot(id) { if !matches!(s.stage,Stage::Completed|Stage::Cancelled|Stage::Failed) {return false} } worker.forget(id); }
  let job=Job{audio:"synthetic-only-no-file".into(),title:"합성 처리 시험".into(),start_iso:String::new(),duration_s:1.,markers:vec![],mode:Mode::Memo,diarize:false};
  match worker.submit(job) {Ok(id)=>{self.current=Some(id);true},Err(_)=>false}
 }
 pub fn cancel(&self)->bool {self.worker.as_ref().zip(self.current).is_some_and(|(w,id)|w.cancel(id))}
 pub fn stage(&self)->Option<Stage> {self.worker.as_ref()?.snapshot(self.current?).map(|s|s.stage)}
 /// Request close; worker is joined on a separate thread, never in the UI callback.
 pub fn begin_close(&mut self) {
  if let Some(mut worker)=self.worker.take() {
   let (tx,rx)=mpsc::channel(); self.closing=Some(rx);
   thread::spawn(move || {while !worker.shutdown(Duration::from_millis(100)) {} drop(worker);let _=tx.send(());});
  }
 }
 pub fn close_finished(&self)->bool {self.closing.as_ref().is_some_and(|r|matches!(r.try_recv(),Ok(())|Err(mpsc::TryRecvError::Disconnected)))}
}
#[cfg(test)] mod tests {
 use super::*;use std::time::Instant;
 #[test] fn synthetic_job_completes_or_cancels_without_files() {
  let dir=tempfile::tempdir().unwrap();let mut d=Demo::new();assert!(d.start());assert!(d.cancel());
  let until=Instant::now()+Duration::from_secs(3);while !matches!(d.stage(),Some(Stage::Cancelled|Stage::Completed)) {assert!(Instant::now()<until);thread::sleep(Duration::from_millis(5));}
  assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(),0);d.begin_close();while !d.close_finished() {assert!(Instant::now()<until);thread::sleep(Duration::from_millis(5));}
 }
 #[test] fn close_is_nonblocking_and_joins_worker() {
  let mut d=Demo::new();assert!(d.start());let start=Instant::now();d.begin_close();assert!(start.elapsed()<Duration::from_millis(200));
  while !d.close_finished() {assert!(start.elapsed()<Duration::from_secs(3));thread::sleep(Duration::from_millis(5));}
  assert!(!d.start());
 }
}
