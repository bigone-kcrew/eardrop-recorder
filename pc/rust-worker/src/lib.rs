//! Offline, in-memory single-worker experiment; never connect to real intake/UI.
use eardrop_compat::merge::{Segment, Turn, Utterance};
use eardrop_process_experiment::{
    Engine, LlmSettings, Mode, ProcessError, Processed, Processor, Request,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc, Mutex,
    },
    thread,
};

#[derive(Clone)]
pub struct Job {
    pub audio: PathBuf,
    pub title: String,
    pub start_iso: String,
    pub duration_s: f64,
    pub markers: Vec<f64>,
    pub mode: Mode,
    pub diarize: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Queued,
    Transcribing,
    Diarizing,
    Rendering,
    Completed,
    Cancelled,
    Failed,
}
#[derive(Clone)]
pub struct Snapshot {
    pub stage: Stage,
    pub result: Option<Arc<Processed>>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum SubmitError {
    QueueFull,
    Closed,
}
struct Entry {
    snapshot: Snapshot,
    cancel: Arc<AtomicBool>,
}
type Shared = Arc<Mutex<HashMap<u64, Entry>>>;
struct Pending {
    id: u64,
    job: Job,
    cancel: Arc<AtomicBool>,
}
pub struct Worker {
    tx: Option<SyncSender<Pending>>,
    entries: Shared,
    next: AtomicU64,
    handle: Option<thread::JoinHandle<()>>,
}

fn stage(shared: &Shared, id: u64, stage: Stage) {
    if let Some(v) = shared.lock().unwrap().get_mut(&id) {
        v.snapshot.stage = stage;
    }
}
struct Tracked<E> {
    inner: Arc<E>,
    shared: Shared,
    id: u64,
}
impl<E: Engine> Engine for Tracked<E> {
    fn stt(&self, path: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        stage(&self.shared, self.id, Stage::Transcribing);
        let out = self.inner.stt(path, cancel);
        stage(&self.shared, self.id, Stage::Rendering);
        out
    }
    fn diarize(&self, path: &Path, cancel: &AtomicBool) -> Result<Vec<Turn>, ()> {
        stage(&self.shared, self.id, Stage::Diarizing);
        let out = self.inner.diarize(path, cancel);
        stage(&self.shared, self.id, Stage::Rendering);
        out
    }
    // This worker has no API configuration and never delegates an LLM call.
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<Value, ()> {
        Err(())
    }
}
impl Worker {
    /// Runs at most one job, with space for one additional queued job.
    pub fn new<E: Engine + 'static>(engine: E) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Pending>(1);
        let entries: Shared = Arc::new(Mutex::new(HashMap::new()));
        let shared = entries.clone();
        let engine = Arc::new(engine);
        let handle = thread::spawn(move || {
            while let Ok(pending) = rx.recv() {
                if pending.cancel.load(Ordering::SeqCst) {
                    stage(&shared, pending.id, Stage::Cancelled);
                    continue;
                }
                let tracked = Tracked {
                    inner: engine.clone(),
                    shared: shared.clone(),
                    id: pending.id,
                };
                let mut request = Request::new(&pending.job.audio);
                request.title = &pending.job.title;
                request.start_iso = &pending.job.start_iso;
                request.duration_s = pending.job.duration_s;
                request.markers = &pending.job.markers;
                request.mode = pending.job.mode;
                request.diarize = pending.job.diarize;
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    Processor::new(tracked).run(&request, &pending.cancel)
                }));
                let mut guard = shared.lock().unwrap();
                if let Some(entry) = guard.get_mut(&pending.id) {
                    match outcome {
                        Ok(Ok(result)) => {
                            entry.snapshot.stage = Stage::Completed;
                            entry.snapshot.result = Some(Arc::new(result));
                        }
                        Ok(Err(ProcessError::Cancelled)) => entry.snapshot.stage = Stage::Cancelled,
                        _ => entry.snapshot.stage = Stage::Failed,
                    }
                }
            }
        });
        Self {
            tx: Some(tx),
            entries,
            next: AtomicU64::new(1),
            handle: Some(handle),
        }
    }
    pub fn submit(&self, job: Job) -> Result<u64, SubmitError> {
        let tx = self.tx.as_ref().ok_or(SubmitError::Closed)?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.entries.lock().unwrap().insert(
            id,
            Entry {
                snapshot: Snapshot {
                    stage: Stage::Queued,
                    result: None,
                },
                cancel: cancel.clone(),
            },
        );
        let msg = Pending { id, job, cancel };
        match tx.try_send(msg) {
            Ok(()) => Ok(id),
            Err(e) => {
                self.entries.lock().unwrap().remove(&id);
                Err(match e {
                    TrySendError::Full(_) => SubmitError::QueueFull,
                    TrySendError::Disconnected(_) => SubmitError::Closed,
                })
            }
        }
    }
    fn request_stop(&mut self) {
        for e in self.entries.lock().unwrap().values() {
            e.cancel.store(true, Ordering::SeqCst);
        }
        self.tx.take();
    }
    /// Returns false on timeout; keep this worker alive and call again to wait.
    /// Dropping it always joins, so dropping after a timeout can block.
    pub fn shutdown(&mut self, timeout: std::time::Duration) -> bool {
        self.request_stop();
        let start = std::time::Instant::now();
        loop {
            if self.handle.as_ref().is_none_or(|h| h.is_finished()) {
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
                return true;
            }
            let Some(remaining) = timeout.checked_sub(start.elapsed()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            thread::sleep(remaining.min(std::time::Duration::from_millis(5)));
        }
    }
    pub fn snapshot(&self, id: u64) -> Option<Snapshot> {
        self.entries
            .lock()
            .unwrap()
            .get(&id)
            .map(|e| e.snapshot.clone())
    }
    pub fn cancel(&self, id: u64) -> bool {
        if let Some(e) = self.entries.lock().unwrap().get(&id) {
            if matches!(
                e.snapshot.stage,
                Stage::Completed | Stage::Cancelled | Stage::Failed
            ) {
                return false;
            }
            e.cancel.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }
    pub fn forget(&self, id: u64) -> bool {
        let mut e = self.entries.lock().unwrap();
        if e.get(&id).is_some_and(|v| {
            matches!(
                v.snapshot.stage,
                Stage::Completed | Stage::Cancelled | Stage::Failed
            )
        }) {
            e.remove(&id);
            true
        } else {
            false
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{atomic::AtomicUsize, Barrier},
        time::{Duration, Instant},
    };
    struct Fake {
        barrier: Option<Arc<Barrier>>,
        calls: Arc<AtomicUsize>,
        fail: bool,
    }
    impl Engine for Fake {
        fn stt(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Segment>, ()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(b) = &self.barrier {
                b.wait();
                b.wait();
            }
            if self.fail {
                return Err(());
            }
            Ok(vec![Segment {
                start: 0.,
                end: 1.,
                text: "합성 발언".into(),
            }])
        }
        fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
            Ok(vec![Turn {
                start: 0.,
                end: 1.,
                speaker: 0,
            }])
        }
        fn summarize(
            &self,
            _: &LlmSettings<'_>,
            _: &[Utterance],
            _: &str,
            _: &str,
        ) -> Result<Value, ()> {
            panic!("external call forbidden")
        }
    }
    fn job() -> Job {
        Job {
            audio: "synthetic.wav".into(),
            title: "시험".into(),
            start_iso: "".into(),
            duration_s: 1.,
            markers: vec![],
            mode: Mode::Meeting,
            diarize: true,
        }
    }
    fn wait(w: &Worker, id: u64, stages: &[Stage]) -> Snapshot {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let s = w.snapshot(id).unwrap();
            if stages.contains(&s.stage) {
                return s;
            }
            assert!(Instant::now() < end, "stage timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn completes_in_memory_and_never_calls_llm() {
        let calls = Arc::new(AtomicUsize::new(0));
        let w = Worker::new(Fake {
            barrier: None,
            calls: calls.clone(),
            fail: false,
        });
        let id = w.submit(job()).unwrap();
        let s = wait(&w, id, &[Stage::Completed, Stage::Failed]);
        assert_eq!(s.stage, Stage::Completed);
        let r = s.result.unwrap();
        assert!(r.markdown.contains("합성 발언"));
        assert!(r.transcript["summary"].is_null());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(w.forget(id));
        assert!(w.snapshot(id).is_none());
    }
    #[test]
    fn queue_cancel_and_single_active_job() {
        let b = Arc::new(Barrier::new(2));
        let calls = Arc::new(AtomicUsize::new(0));
        let w = Worker::new(Fake {
            barrier: Some(b.clone()),
            calls: calls.clone(),
            fail: false,
        });
        let first = w.submit(job()).unwrap();
        b.wait();
        assert_eq!(w.snapshot(first).unwrap().stage, Stage::Transcribing);
        let second = w.submit(job()).unwrap();
        assert_eq!(w.snapshot(second).unwrap().stage, Stage::Queued);
        assert_eq!(w.submit(job()), Err(SubmitError::QueueFull));
        assert!(w.cancel(second));
        assert!(w.cancel(first));
        b.wait();
        assert_eq!(
            wait(&w, first, &[Stage::Cancelled, Stage::Completed]).stage,
            Stage::Cancelled
        );
        assert_eq!(
            wait(&w, second, &[Stage::Cancelled, Stage::Completed]).stage,
            Stage::Cancelled
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn failure_is_reported_without_result_or_file_changes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("original.wav");
        std::fs::write(&p, b"synthetic").unwrap();
        let w = Worker::new(Fake {
            barrier: None,
            calls: Arc::new(AtomicUsize::new(0)),
            fail: true,
        });
        let mut j = job();
        j.audio = p.clone();
        let id = w.submit(j).unwrap();
        let s = wait(&w, id, &[Stage::Failed, Stage::Completed]);
        assert_eq!(s.stage, Stage::Failed);
        assert!(s.result.is_none());
        assert_eq!(std::fs::read(p).unwrap(), b"synthetic");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
    struct PanicOnce(AtomicUsize);
    impl Engine for PanicOnce {
        fn stt(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Segment>, ()> {
            if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("synthetic failure");
            }
            Ok(vec![Segment {
                start: 0.,
                end: 1.,
                text: "합성".into(),
            }])
        }
        fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
            Ok(vec![])
        }
        fn summarize(
            &self,
            _: &LlmSettings<'_>,
            _: &[Utterance],
            _: &str,
            _: &str,
        ) -> Result<Value, ()> {
            panic!("must remain offline")
        }
    }
    #[test]
    fn engine_panic_marks_failed_and_worker_processes_next_job() {
        let w = Worker::new(PanicOnce(AtomicUsize::new(0)));
        let first = w.submit(job()).unwrap();
        assert_eq!(wait(&w, first, &[Stage::Failed]).stage, Stage::Failed);
        let next = w.submit(job()).unwrap();
        assert_eq!(
            wait(&w, next, &[Stage::Completed, Stage::Failed]).stage,
            Stage::Completed
        );
    }
    #[test]
    fn timed_shutdown_preserves_handle_until_active_work_returns() {
        let barrier = Arc::new(Barrier::new(2));
        let mut worker = Worker::new(Fake {
            barrier: Some(barrier.clone()),
            calls: Arc::new(AtomicUsize::new(0)),
            fail: false,
        });
        let first = worker.submit(job()).unwrap();
        barrier.wait();
        let pending = worker.submit(job()).unwrap();
        assert!(!worker.shutdown(Duration::from_millis(20)));
        assert_eq!(worker.snapshot(first).unwrap().stage, Stage::Transcribing);
        assert_eq!(worker.submit(job()), Err(SubmitError::Closed));
        barrier.wait();
        assert!(worker.shutdown(Duration::from_secs(10)));
        assert_eq!(worker.snapshot(first).unwrap().stage, Stage::Cancelled);
        assert_eq!(worker.snapshot(pending).unwrap().stage, Stage::Cancelled);
        assert!(worker.shutdown(Duration::ZERO));
    }
    #[test]
    fn drop_joins_running_thread_after_cooperative_cancel() {
        let barrier = Arc::new(Barrier::new(2));
        let worker = Worker::new(Fake {
            barrier: Some(barrier.clone()),
            calls: Arc::new(AtomicUsize::new(0)),
            fail: false,
        });
        worker.submit(job()).unwrap();
        barrier.wait();
        let (tx, rx) = std::sync::mpsc::channel();
        let join = std::thread::spawn(move || {
            drop(worker);
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_millis(30)).is_err());
        barrier.wait();
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        join.join().unwrap();
    }
}
