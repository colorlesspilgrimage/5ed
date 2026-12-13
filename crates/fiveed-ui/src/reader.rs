use fiveed_core::{DiskRead, read_disk};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

enum Job {
    Read(usize, PathBuf),
    Free(Box<dyn Send>),
}

/// Reads changed files and frees their old contents off the event thread.
/// Reading megabytes there costs page faults and I/O waits within a frame.
pub struct Reader {
    jobs: Sender<Job>,
    finished: Receiver<(usize, io::Result<DiskRead>)>,
}
impl Reader {
    pub fn spawn() -> Self {
        let (jobs, rx) = mpsc::channel();
        let (tx, finished) = mpsc::channel();
        std::thread::spawn(move || {
            for job in rx {
                match job {
                    Job::Read(ticket, path) => {
                        if tx.send((ticket, read_disk(&path))).is_err() {
                            break;
                        }
                    }
                    Job::Free(value) => drop(value),
                }
            }
        });
        Self { jobs, finished }
    }
    pub fn read(&self, ticket: usize, path: PathBuf) {
        let _ = self.jobs.send(Job::Read(ticket, path));
    }
    pub fn free(&self, value: impl Send + 'static) {
        let _ = self.jobs.send(Job::Free(Box::new(value)));
    }
    pub fn finished(&self) -> impl Iterator<Item = (usize, io::Result<DiskRead>)> + '_ {
        self.finished.try_iter()
    }
}
