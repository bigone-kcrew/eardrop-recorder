use eardrop_firmware_core::recording_lifecycle::{Lifecycle,Hardware,Step,Error};
#[derive(Default)] struct Mock {events:Vec<String>, fail:Option<Step>, join_fail:bool}
impl Hardware for Mock {type Error=();
 fn acquire(&mut self,s:Step)->Result<(),()>{self.events.push(format!("+{s:?}"));if self.fail==Some(s){Err(())}else{Ok(())}}
 fn stop_and_join(&mut self,r:bool,w:bool)->Result<(),()>{self.events.push(format!("join:{r}:{w}"));if self.join_fail{Err(())}else{Ok(())}}
 fn release(&mut self,s:Step)->Result<(),()>{self.events.push(format!("-{s:?}"));Ok(())}
}
#[test] fn startup_and_cleanup_order() {
 let mut s=Lifecycle::new(Mock::default());s.start().unwrap();s.cleanup().unwrap();
 assert_eq!(s.hardware().events,["+Power","+SpeakerOff","+Stabilize","+I2c","+Codec","+I2s","+File","+Buffers","+Writer","+Reader","join:true:true","-Reader","-Writer","-Buffers","-File","-I2s","-Codec","-I2c","-Stabilize","-SpeakerOff","-Power"]);
}
#[test] fn each_start_failure_unwinds_only_acquired_resources() {
 let steps=[Step::Power,Step::SpeakerOff,Step::Stabilize,Step::I2c,Step::Codec,Step::I2s,Step::File,Step::Buffers,Step::Writer,Step::Reader];
 for (n,step) in steps.into_iter().enumerate() {let mut s=Lifecycle::new(Mock{fail:Some(step),..Default::default()});assert_eq!(s.start(),Err(Error::Acquire{step,error:()}));s.cleanup().unwrap();let e=&s.hardware().events;assert_eq!(e.iter().filter(|x|x.starts_with('-')).count(),n);if step==Step::Reader{assert!(e.contains(&"join:false:true".into()));}}
}
#[test] fn failed_join_never_frees_live_resources() {
 let mut s=Lifecycle::new(Mock{join_fail:true,..Default::default()});s.start().unwrap();assert_eq!(s.cleanup(),Err(Error::Join(())));
 assert!(!s.hardware().events.iter().any(|x|x.starts_with('-')));
}
