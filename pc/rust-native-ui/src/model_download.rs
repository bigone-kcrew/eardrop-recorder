//! Opt-in experimental download bridge, no automatic connections.
use eardrop_model_experiment::{download, Error, Model};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread::{self, JoinHandle},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Running,
    Cancelling,
    Completed,
    Cancelled,
    Failed,
}
pub struct Manager {
    cancel: Arc<AtomicBool>,
    task: Option<JoinHandle<()>>,
    receiver: Option<Receiver<Result<(), Error>>>,
    status: Status,
    closing: bool,
}
impl Default for Manager {
    fn default() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            task: None,
            receiver: None,
            status: Status::Idle,
            closing: false,
        }
    }
}
impl Manager {
    pub fn start(&mut self, model: Model, dir: PathBuf) -> bool {
        self.start_many(vec![model], dir)
    }
    pub fn start_many(&mut self, models: Vec<Model>, dir: PathBuf) -> bool {
        self.start_with(move |cancel| {
            for model in models {
                download(model, &dir, cancel)?;
                if matches!(model, Model::SherpaSegmentation) {
                    download(Model::SherpaEmbedding, &dir, cancel)?;
                }
            }
            Ok(())
        })
    }
    fn start_with<F>(&mut self, operation: F) -> bool
    where
        F: FnOnce(&AtomicBool) -> Result<(), Error> + Send + 'static,
    {
        if self.closing {
            return false;
        }
        self.poll();
        if self.task.is_some() {
            return false;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::channel();
        let task = thread::Builder::new().spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(&cancel)))
                    .unwrap_or(Err(Error::Io));
            let _ = tx.send(result);
        });
        let Ok(task) = task else {
            self.status = Status::Failed;
            return false;
        };
        self.task = Some(task);
        self.receiver = Some(rx);
        self.status = Status::Running;
        true
    }
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if self.status == Status::Running {
            self.status = Status::Cancelling;
        }
    }
    pub fn poll(&mut self) -> Status {
        if self.task.as_ref().is_some_and(|t| t.is_finished()) {
            if let Some(t) = self.task.take() {
                let _ = t.join();
            }
            self.status = match self.receiver.take().and_then(|rx| rx.try_recv().ok()) {
                Some(Ok(())) => Status::Completed,
                Some(Err(Error::Cancelled)) => Status::Cancelled,
                _ => Status::Failed,
            };
        }
        self.status
    }
    pub fn begin_close(&mut self) {
        self.closing = true;
        self.cancel();
    }
    pub fn close_finished(&self) -> bool {
        self.task.as_ref().is_none_or(|task| task.is_finished())
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        self.cancel();
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    fn cancelling_and_joining_does_not_block_caller() {
        let mut m = Manager::default();
        let (tx, rx) = mpsc::channel();
        assert!(m.start_with(move |cancel| {
            tx.send(()).unwrap();
            while !cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            Err(Error::Cancelled)
        }));
        rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let start = Instant::now();
        m.begin_close();
        assert!(start.elapsed() < Duration::from_millis(200));
        while !m.close_finished() {
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn errors_are_reported_and_second_operation_can_start() {
        let mut m = Manager::default();
        assert!(m.start_with(|_| Err(Error::Integrity)));
        let deadline = Instant::now() + Duration::from_secs(3);
        while m.poll() == Status::Running {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(m.poll(), Status::Failed);
        assert!(m.start_with(|_| Ok(())));
        while m.poll() == Status::Running {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(m.poll(), Status::Completed);
    }

    #[test]
    fn cancel_is_visible_until_the_operation_stops() {
        let mut manager = Manager::default();
        let (release, worker_release) = mpsc::channel();
        assert!(manager.start_with(move |cancel| {
            worker_release.recv().unwrap();
            assert!(cancel.load(Ordering::SeqCst));
            Err(Error::Cancelled)
        }));
        assert_eq!(manager.poll(), Status::Running);
        manager.cancel();
        let pending = manager.poll();
        release.send(()).unwrap();
        assert_eq!(pending, Status::Cancelling);
        let deadline = Instant::now() + Duration::from_secs(3);
        while manager.poll() != Status::Cancelled {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn dropping_during_close_joins_the_download() {
        let mut manager = Manager::default();
        let (worker_started, started) = mpsc::channel();
        let (release, worker_release) = mpsc::channel();
        let (begin_drop, dropping) = mpsc::channel();
        let (drop_done, dropped) = mpsc::channel();
        assert!(manager.start_with(move |cancel| {
            worker_started.send(()).unwrap();
            worker_release.recv().unwrap();
            assert!(cancel.load(Ordering::SeqCst));
            Err(Error::Cancelled)
        }));
        started.recv_timeout(Duration::from_secs(3)).unwrap();
        manager.begin_close();
        assert!(!manager.close_finished());
        assert!(!manager.start_with(|_| Ok(())));

        let owner = thread::spawn(move || {
            begin_drop.send(()).unwrap();
            drop(manager);
            drop_done.send(()).unwrap();
        });
        dropping.recv_timeout(Duration::from_secs(3)).unwrap();
        let dropped_early = dropped.recv_timeout(Duration::from_millis(200)).is_ok();
        release.send(()).unwrap();
        owner.join().unwrap();
        assert!(!dropped_early, "the download must stay owned until it stops");
    }
}
