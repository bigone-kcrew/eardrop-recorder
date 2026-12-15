//! Both workers must poll cancellation and bound their hardware I/O. The
//! capture buffer and files stay borrowed until both scoped threads finish.
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

#[derive(Debug)]
pub enum WorkerError<E> {
    Spawn(io::Error),
    Io(E),
    Panic,
}

struct CancelOnFailure<'a> {
    cancel: &'a AtomicBool,
    succeeded: bool,
}

impl Drop for CancelOnFailure<'_> {
    fn drop(&mut self) {
        if !self.succeeded {
            self.cancel.store(true, Ordering::Release);
        }
    }
}

fn monitored<E>(
    cancel: &AtomicBool,
    worker: impl FnOnce(&AtomicBool) -> Result<(), E>,
) -> Result<(), E> {
    let mut guard = CancelOnFailure {
        cancel,
        succeeded: false,
    };
    let result = worker(cancel);
    guard.succeeded = result.is_ok();
    result
}

pub fn scoped_workers<E: Send>(
    reader: impl FnOnce(&AtomicBool) -> Result<(), E> + Send,
    writer: impl FnOnce(&AtomicBool) -> Result<(), E> + Send,
) -> Result<(), WorkerError<E>> {
    run_with_builders(
        thread::Builder::new()
            .name("eardrop-pcm".into())
            .stack_size(8 * 1024),
        thread::Builder::new()
            .name("eardrop-wav".into())
            .stack_size(8 * 1024),
        reader,
        writer,
    )
}

fn run_with_builders<E: Send>(
    reader_thread: thread::Builder,
    writer_thread: thread::Builder,
    reader: impl FnOnce(&AtomicBool) -> Result<(), E> + Send,
    writer: impl FnOnce(&AtomicBool) -> Result<(), E> + Send,
) -> Result<(), WorkerError<E>> {
    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        let capture = reader_thread
            .spawn_scoped(scope, || monitored(&cancel, reader))
            .map_err(WorkerError::Spawn)?;
        let storage = match writer_thread.spawn_scoped(scope, || monitored(&cancel, writer)) {
            Ok(worker) => worker,
            Err(error) => {
                cancel.store(true, Ordering::Release);
                capture
                    .join()
                    .map_err(|_| WorkerError::Panic)?
                    .map_err(WorkerError::Io)?;
                return Err(WorkerError::Spawn(error));
            }
        };
        let capture_result = capture.join();
        let storage_result = storage.join();
        match (capture_result, storage_result) {
            (Err(_), _) | (_, Err(_)) => Err(WorkerError::Panic),
            (Ok(Err(error)), _) | (_, Ok(Err(error))) => Err(WorkerError::Io(error)),
            _ => Ok(()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn until_cancelled(cancel: &AtomicBool) -> Result<(), &'static str> {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cancel.load(Ordering::Acquire) {
            if Instant::now() >= deadline {
                return Err("cancellation timed out");
            }
            thread::yield_now();
        }
        Ok(())
    }

    #[test]
    fn disk_error_stops_capture() {
        let result = scoped_workers(until_cancelled, |_| Err("disk full"));
        assert!(matches!(result, Err(WorkerError::Io("disk full"))));
    }

    #[test]
    fn worker_panic_stops_peer() {
        let result = scoped_workers(|_| panic!("synthetic failure"), until_cancelled);
        assert!(matches!(result, Err(WorkerError::Panic)));
    }

    // Linux pthreads rejects the impossible stack size without consuming memory.
    #[cfg(target_os = "linux")]
    #[test]
    fn failed_writer_spawn_cancels_and_joins_reader() {
        let completed = AtomicBool::new(false);
        let result = run_with_builders::<&str>(
            thread::Builder::new(),
            thread::Builder::new().stack_size(isize::MAX as usize),
            |cancel| {
                until_cancelled(cancel)?;
                completed.store(true, Ordering::Release);
                Ok(())
            },
            |_| Ok(()),
        );
        assert!(
            matches!(result, Err(WorkerError::Spawn(ref error)) if error.raw_os_error().is_some())
        );
        assert!(completed.load(Ordering::Acquire));
    }
}
