use eardrop_firmware_core::recording_ownership::{Owner,RecordingResource,FinishError};
use std::{cell::Cell,rc::Rc};
struct Mock {dropped:Rc<Cell<u32>>, flushed:Rc<Cell<u32>>, fail:bool, original:Vec<u8>}
impl RecordingResource for Mock {type Error=&'static str;
 fn finalize_and_flush(&mut self)->Result<(),Self::Error>{self.flushed.set(self.flushed.get()+1);if self.fail{Err("disk")}else{Ok(())}}
}
impl Drop for Mock {fn drop(&mut self){self.dropped.set(self.dropped.get()+1)}}
fn resource(d:&Rc<Cell<u32>>,f:&Rc<Cell<u32>>,fail:bool)->Mock {Mock{dropped:d.clone(),flushed:f.clone(),fail,original:vec![1,2,3]}}
#[test] fn timeout_does_not_flush_or_free_and_owner_can_retry() {
 let drops=Rc::new(Cell::new(0));let flush=Rc::new(Cell::new(0));
 let owner=Owner::new(resource(&drops,&flush,false));let reader=owner.task_lease();let writer=owner.task_lease();
 let owner=match owner.try_finish(){Err(FinishError::TasksRunning(owner))=>owner,_=>panic!("must wait")};
 assert_eq!(drops.get(),0);assert_eq!(flush.get(),0);drop(reader);
 let owner=match owner.try_finish(){Err(FinishError::TasksRunning(owner))=>owner,_=>panic!("writer still active")};
 drop(writer);let result=match owner.try_finish(){Ok(v)=>v,_=>panic!("must finish")};
 assert_eq!(flush.get(),1);assert_eq!(result.original,[1,2,3]);drop(result);assert_eq!(drops.get(),1);
}
#[test] fn dropping_owner_does_not_free_while_task_active() {
 let drops=Rc::new(Cell::new(0));let flush=Rc::new(Cell::new(0));let owner=Owner::new(resource(&drops,&flush,false));
 let task=owner.task_lease();drop(owner);assert_eq!(drops.get(),0);assert_eq!(task.resource().original,[1,2,3]);
 drop(task);assert_eq!(drops.get(),1);assert_eq!(flush.get(),0);
}
#[test] fn flush_failure_returns_intact_resource() {
 let drops=Rc::new(Cell::new(0));let flush=Rc::new(Cell::new(0));let owner=Owner::new(resource(&drops,&flush,true));
 let resource=match owner.try_finish(){Err(FinishError::Flush{resource,error})=>{assert_eq!(error,"disk");resource},_=>panic!("expected error")};
 assert_eq!(resource.original,[1,2,3]);assert_eq!(drops.get(),0);assert_eq!(flush.get(),1);
}
#[test] fn live_thread_keeps_resources_after_owner_drop() {
 use std::sync::{Arc,Barrier,atomic::{AtomicUsize,Ordering}};
 struct Concurrent(Arc<AtomicUsize>);
 impl RecordingResource for Concurrent {type Error=();fn finalize_and_flush(&mut self)->Result<(),()>{Ok(())}}
 impl Drop for Concurrent {fn drop(&mut self){self.0.fetch_add(1,Ordering::SeqCst);}}
 let drops=Arc::new(AtomicUsize::new(0));let barrier=Arc::new(Barrier::new(2));
 let owner=Owner::new(Concurrent(drops.clone()));let lease=owner.task_lease();let wait=barrier.clone();
 let thread=std::thread::spawn(move||{wait.wait();wait.wait();drop(lease)});
 barrier.wait();drop(owner);assert_eq!(drops.load(Ordering::SeqCst),0);
 barrier.wait();thread.join().unwrap();assert_eq!(drops.load(Ordering::SeqCst),1);
}
