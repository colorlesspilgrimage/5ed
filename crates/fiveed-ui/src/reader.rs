use fiveed_core::{DiskRead, read_disk};
use std::io;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender, TrySendError},
};
use std::thread::JoinHandle;

/// Bounded work queue: a burst of reload requests cannot enqueue unbounded
/// memory. Requests that do not fit are reported as not scheduled and retried.
const MAX_JOBS: usize = 64;
/// Bounded result queue; when full the worker blocks, providing backpressure
/// to the job queue rather than accumulating results in memory.
const MAX_RESULTS: usize = 64;

enum Job {
    Read(usize, PathBuf),
    Free(Box<dyn Send>),
}

/// Reads changed files and frees their old contents off the event thread.
/// Reading megabytes there costs page faults and I/O waits within a frame.
pub struct Reader {
    jobs: Option<SyncSender<Job>>,
    finished: Option<Receiver<(usize, io::Result<DiskRead>)>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Reader {
    pub fn spawn() -> Self {
        Self::spawn_with_capacity(MAX_JOBS, MAX_RESULTS)
    }
    fn spawn_with_capacity(job_cap: usize, result_cap: usize) -> Self {
        let (jobs, rx) = mpsc::sync_channel(job_cap.max(1));
        let (tx, finished) = mpsc::sync_channel(result_cap.max(1));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                if thread_stop.load(Ordering::Acquire) {
                    break;
                }
                match job {
                    Job::Read(ticket, path) => {
                        let result = read_disk(&path);
                        if thread_stop.load(Ordering::Acquire) {
                            break;
                        }
                        if tx.send((ticket, result)).is_err() {
                            break;
                        }
                    }
                    Job::Free(value) => drop(value),
                }
            }
        });
        Self {
            jobs: Some(jobs),
            finished: Some(finished),
            stop,
            worker: Some(worker),
        }
    }
    /// Schedule a disk read. Returns false when the bounded queue is full or
    /// shutting down; the caller leaves the file unmarked so a later poll can
    /// retry instead of queueing without bound.
    pub fn read(&self, ticket: usize, path: PathBuf) -> bool {
        let Some(jobs) = &self.jobs else {
            return false;
        };
        match jobs.try_send(Job::Read(ticket, path)) {
            Ok(()) => true,
            Err(TrySendError::Full(_job)) | Err(TrySendError::Disconnected(_job)) => false,
        }
    }
    /// Free a value off the event thread when there is room in the bounded
    /// queue; otherwise drop it here so bursts cannot accumulate memory.
    pub fn free(&self, value: impl Send + 'static) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.try_send(Job::Free(Box::new(value)));
        }
    }
    pub fn finished(&self) -> impl Iterator<Item = (usize, io::Result<DiskRead>)> + '_ {
        self.finished
            .as_ref()
            .into_iter()
            .flat_map(|rx| rx.try_iter())
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Close both ends so a worker blocked sending a result unblocks, then
        // join the thread so it cannot outlive the editor.
        self.jobs.take();
        self.finished.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::{Duration, Instant};

    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn reader_reads_bounded_bursts_and_joins_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"hello").unwrap();
        let reader = Reader::spawn_with_capacity(2, 2);
        assert!(reader.read(7, path));
        let started = Instant::now();
        let mut got = false;
        while started.elapsed() < Duration::from_secs(2) {
            for (ticket, result) in reader.finished() {
                if ticket == 7 {
                    assert!(result.is_ok());
                    got = true;
                }
            }
            if got {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(got, "reader result was not delivered");
        let dropped = Arc::new(AtomicUsize::new(0));
        for _ in 0..1000 {
            reader.free(Counted(Arc::clone(&dropped)));
        }
        let started = Instant::now();
        while dropped.load(Ordering::SeqCst) < 1000 && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(dropped.load(Ordering::SeqCst), 1000);
        let started = Instant::now();
        drop(reader);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
