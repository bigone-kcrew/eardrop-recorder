#[path="../../rust-device/src/recorder_experiment.rs"] mod recorder_experiment;
use recorder_experiment::{Device,Recorder,Phase,Error};
#[derive(Default)]struct Mock{events:Vec<String>,fail_open:Option<Phase>,fail_join:bool,fail_finalize:bool}
impl Device for Mock{type Error=&'static str;
 fn open(&mut self,p:Phase,t:u32)->Result<(),Self::Error>{assert_eq!(t,1000);self.events.push(format!("+{p:?}"));if self.fail_open==Some(p){Err("timeout")}else{Ok(())}}
 fn stop_join(&mut self,t:u32)->Result<(),Self::Error>{assert_eq!(t,1000);self.events.push("join".into());if self.fail_join{Err("timeout")}else{Ok(())}}
 fn finalize_wav(&mut self,t:u32)->Result<(),Self::Error>{assert_eq!(t,1000);self.events.push("finalize".into());if self.fail_finalize{Err("disk")}else{Ok(())}}
 fn close(&mut self,p:Phase,t:u32)->Result<(),Self::Error>{assert_eq!(t,1000);self.events.push(format!("-{p:?}"));Ok(())}}
#[test]fn normal_stop_joins_before_flush_and_closes(){let mut r=Recorder::new(Mock::default(),1000);r.start().unwrap();r.stop().unwrap();let e=&r.device().events;assert_eq!(&e[6..9],["join","finalize","-Workers"]);assert_eq!(e.last().unwrap(),"-Power");assert_eq!(r.start(),Err(Error::AlreadyStarted))}
#[test]fn every_acquire_failure_can_unwind_without_finalizing(){for p in [Phase::Power,Phase::Codec,Phase::I2s,Phase::Psram,Phase::File,Phase::Workers]{let mut r=Recorder::new(Mock{fail_open:Some(p),..Default::default()},1000);assert_eq!(r.start(),Err(Error::Open(p,"timeout")));r.stop().unwrap();assert!(!r.device().events.contains(&"finalize".into()));}}
#[test]fn timeout_or_disk_failure_never_releases_resources(){for (join,finalize) in [(true,false),(false,true)]{let mut r=Recorder::new(Mock{fail_join:join,fail_finalize:finalize,..Default::default()},1000);r.start().unwrap();assert!(r.stop().is_err());assert!(!r.device().events.iter().any(|e|e.starts_with('-')));}}
