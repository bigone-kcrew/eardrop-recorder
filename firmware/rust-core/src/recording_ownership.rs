//! Mockable ownership gate for future recorder tasks. No hardware integration.
//! Each spawned task must hold its TaskLease until it has stopped using every
//! resource. A join timeout must not forcibly destroy its lease.
extern crate alloc;
use alloc::sync::Arc;

pub trait RecordingResource {
    type Error;
    /// Flush PCM, finalize the WAV header, then durably flush it. Failure must
    /// preserve the file and recovery marker; this method must never delete it.
    fn finalize_and_flush(&mut self) -> Result<(), Self::Error>;
}
pub struct Owner<R:RecordingResource> { shared:Arc<R> }
pub struct TaskLease<R:RecordingResource> { shared:Arc<R> }
pub enum FinishError<R:RecordingResource> {
    /// At least one task still owns the data; caller retains owner and can retry.
    TasksRunning(Owner<R>),
    /// All tasks have ended, but finalization failed; resource is returned to
    /// permit recovery without deleting or falsely marking the WAV complete.
    Flush { resource:R, error:R::Error },
}
impl<R:RecordingResource> Owner<R> {
    pub fn new(resource:R)->Self {Self{shared:Arc::new(resource)}}
    pub fn task_lease(&self)->TaskLease<R> {TaskLease{shared:Arc::clone(&self.shared)}}
    pub fn try_finish(self)->Result<R,FinishError<R>> {
        let mut resource=match Arc::try_unwrap(self.shared) {
            Ok(resource)=>resource,
            Err(shared)=>return Err(FinishError::TasksRunning(Self{shared})),
        };
        match resource.finalize_and_flush() {
            Ok(())=>Ok(resource),
            Err(error)=>Err(FinishError::Flush{resource,error}),
        }
    }
}
impl<R:RecordingResource> TaskLease<R> {
    pub fn resource(&self)->&R {&self.shared}
}
