//! Background work: disk reads and lexer indexing, and their follow-up.
use super::*;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};
use std::thread::JoinHandle;
use std::time::Duration;

/// Quiet time after the last edit before the worker re-lexes an indexed buffer.
const INDEX_QUIET: Duration = Duration::from_millis(200);
/// Files checked synchronously per poll; the rest are swept on the scanner
/// thread so a large open set never stalls the event thread.
const SYNC_RELOAD_BUDGET: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Sig {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_nsec: i64,
}
impl Sig {
    fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        Some(Self {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            mtime: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        })
    }
}

pub(super) fn file_sig(path: &Path) -> Option<Sig> {
    Sig::of(path)
}

enum ScanJob {
    Track(FileId, PathBuf, Option<Sig>),
    Untrack(FileId),
}

struct ScanShared {
    /// Latest pending job per file id; bursts coalesce instead of queueing.
    jobs: Mutex<HashMap<FileId, ScanJob>>,
    /// Latest changed path per file id, drained by the event thread.
    changed: Mutex<HashMap<FileId, PathBuf>>,
    stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Background metadata sweeper for automatically reloaded files. It only
/// reports paths whose signature is new or changed; the event thread then
/// asks the authoritative `Document::needs_reload` for those few files.
pub(super) struct ReloadScan {
    shared: Arc<ScanShared>,
    wake: SyncSender<()>,
    worker: Option<JoinHandle<()>>,
}
impl ReloadScan {
    pub(super) fn spawn() -> Self {
        let shared = Arc::new(ScanShared {
            jobs: Mutex::new(HashMap::new()),
            changed: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
        });
        let (wake, wake_rx) = mpsc::sync_channel::<()>(1);
        let thread_shared = Arc::clone(&shared);
        let worker = std::thread::spawn(move || scan_loop(thread_shared, wake_rx));
        Self {
            shared,
            wake,
            worker: Some(worker),
        }
    }
    fn track(&self, id: FileId, path: PathBuf, sig: Option<Sig>) {
        lock(&self.shared.jobs).insert(id, ScanJob::Track(id, path, sig));
        let _ = self.wake.try_send(());
    }
    fn untrack(&self, id: FileId) {
        lock(&self.shared.jobs).insert(id, ScanJob::Untrack(id));
        let _ = self.wake.try_send(());
    }
    fn take_changed(&self) -> Vec<(FileId, PathBuf)> {
        lock(&self.shared.changed).drain().collect()
    }
}
impl Drop for ReloadScan {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn scan_loop(shared: Arc<ScanShared>, wake: Receiver<()>) {
    let mut current: HashMap<FileId, PathBuf> = HashMap::new();
    let mut last: HashMap<FileId, (PathBuf, Option<Sig>)> = HashMap::new();
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let has_jobs = !lock(&shared.jobs).is_empty();
        if !has_jobs {
            let timeout = if current.is_empty() {
                Duration::from_secs(3600)
            } else if current.len() <= SYNC_RELOAD_BUDGET {
                Duration::from_millis(500)
            } else {
                Duration::from_millis(100)
            };
            match wake.recv_timeout(timeout) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
        }
        let jobs = {
            let mut jobs = lock(&shared.jobs);
            std::mem::take(&mut *jobs)
        };
        for (_, job) in jobs {
            apply_scan_job(&mut current, &mut last, job);
        }
        // Any job queued after the take will be spotted by `has_jobs` above,
        // so stale wake tokens can be dropped.
        while wake.try_recv().is_ok() {}
        if current.is_empty() {
            last.clear();
            continue;
        }
        let mut diffs = Vec::new();
        for (id, path) in &current {
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            let sig = Sig::of(path);
            let changed = match last.get(id) {
                Some((old_path, old_sig)) => old_path != path || *old_sig != sig,
                None => true,
            };
            if changed {
                last.insert(*id, (path.clone(), sig));
                diffs.push((*id, path.clone()));
            }
        }
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        last.retain(|id, _| current.contains_key(id));
        if !diffs.is_empty() {
            let mut changed = lock(&shared.changed);
            for (id, path) in diffs {
                changed.insert(id, path);
            }
        }
    }
}

fn apply_scan_job(
    current: &mut HashMap<FileId, PathBuf>,
    last: &mut HashMap<FileId, (PathBuf, Option<Sig>)>,
    job: ScanJob,
) {
    match job {
        ScanJob::Track(id, path, sig) => {
            last.insert(id, (path.clone(), sig));
            current.insert(id, path);
        }
        ScanJob::Untrack(id) => {
            current.remove(&id);
            last.remove(&id);
        }
    }
}

impl Editor {
    fn maybe_reload(&mut self, file: FileId, expected: Option<&Path>) {
        if self
            .query
            .as_ref()
            .is_some_and(|q| q.file_identity_target() == Some(file))
        {
            return;
        }
        let Some(f) = self.files.get_mut(file) else {
            return;
        };
        if f.reading.is_some() || f.doc.path().is_none() {
            return;
        }
        if let Some(path) = expected
            && f.doc.path() != Some(path)
        {
            return;
        }
        if matches!(f.doc.needs_reload(), Ok(true))
            && let Some(path) = f.doc.path().map(Path::to_owned)
        {
            let ticket = self.session.next_job;
            if self.reader.read(ticket, path) {
                f.reading = Some(ticket);
                self.session.next_job += 1;
            }
        }
    }

    pub(super) fn track_reload_file(&mut self, id: FileId, path: &Path) {
        let sig = Sig::of(path);
        self.track_reload_file_with(id, path, sig);
    }
    pub(super) fn track_reload_file_with(&mut self, id: FileId, path: &Path, sig: Option<Sig>) {
        self.reload_scan
            .get_or_insert_with(ReloadScan::spawn)
            .track(id, path.to_owned(), sig);
    }
    pub(super) fn untrack_reload_file(&mut self, id: FileId) {
        if let Some(scan) = &self.reload_scan {
            scan.untrack(id);
        }
    }

    pub fn poll(&mut self) -> bool {
        let changed = self.refresh_theme() | self.poll_index() | self.poll_start();
        if self.session.reload {
            let diffs = self
                .reload_scan
                .as_ref()
                .map(ReloadScan::take_changed)
                .unwrap_or_default();
            for (file, path) in diffs {
                self.maybe_reload(file, Some(&path));
            }
            let len = self.files.entries.len();
            if len > 0 {
                let start = self.session.reload_cursor % len;
                let checks = len.min(SYNC_RELOAD_BUDGET);
                for offset in 0..checks {
                    let id = self.files.entries[(start + offset) % len].id;
                    self.maybe_reload(id, None);
                }
                self.session.reload_cursor = (start + checks) % len;
            }
        }
        changed
    }

    pub fn indexing(&self) -> bool {
        self.session.indexing || self.reading()
    }
    /// How long until `poll_index` has something new to do: soon while a
    /// worker job or disk read is in flight, otherwise when the quiet period
    /// of an edited buffer ends.
    pub fn index_wake(&self) -> std::time::Duration {
        if self.reading()
            || self
                .files
                .iter()
                .any(|f| f.pending.is_some() || f.reindex_now)
        {
            return std::time::Duration::from_millis(6);
        }
        let mut wait = std::time::Duration::from_millis(250);
        for f in self.files.iter() {
            if let Some((_, _, at)) = f.index_wait {
                wait = wait.min(INDEX_QUIET.saturating_sub(at.elapsed()));
            }
        }
        wait.max(std::time::Duration::from_millis(1))
    }
    pub(super) fn reading(&self) -> bool {
        self.files.iter().any(|f| f.reading.is_some())
    }

    /// Apply finished disk reads. Returns the files that changed, which wait
    /// for the next call to be indexed so a reload frame stays short.
    fn poll_reads(&mut self) -> Vec<FileId> {
        let mut applied = vec![];
        for (ticket, result) in self.reader.finished().collect::<Vec<_>>() {
            let Some(file) = self
                .files
                .iter()
                .find(|f| f.reading == Some(ticket))
                .map(|f| f.id)
            else {
                self.reader.free(result);
                continue;
            };
            self.files[file].reading = None;
            // A prompt for a file that changed on disk must not follow it.
            let Ok(read) = result else { continue };
            if self
                .query
                .as_ref()
                .is_some_and(|q| q.file_identity_target() == Some(file))
            {
                self.reader.free(read);
                continue;
            }
            let f = &mut self.files[file];
            let before = f.doc.buffer.revision();
            let (reloaded, data) = f.doc.apply_read(read, &mut f.views);
            self.reader.free(data);
            if reloaded {
                self.files[file].reindex_now = true;
                self.follow_reload(file, before);
                applied.push(file);
            }
        }
        applied
    }

    fn follow_reload(&mut self, file: FileId, before: u64) {
        let f = &mut self.files[file];
        if f.doc.buffer.revision() != before
            && self.agents.session(self.active).is_some()
            && let Some(path) = f.doc.path()
            && let Some(name) = self.agents.source(path)
            && let Some(pos) = f.doc.buffer.last_change()
            && let Some(dest) = self.agents.destination(self.panes.len())
        {
            f.views[dest].cursor = pos;
            self.panes[dest] = Pane {
                file,
                ..Pane::default()
            };
            self.replay = follow::Replay::new(file, &f.doc.buffer, name.clone());
            self.agents.activity = Some((name, std::time::Instant::now()));
        }
    }

    /// Drain bounded lexer queues independently from filesystem polling.
    /// Background files do not need a new frame when their index is ready.
    pub fn poll_index(&mut self) -> bool {
        let fresh = self.poll_reads();
        let mut changed = !fresh.is_empty();
        for (id, index, indents) in self.worker.ready() {
            // A buffer may disappear or move while its lexer task is running.
            let Some(f) = self.files.iter_mut().find(|f| f.pending == Some(id.ticket)) else {
                continue;
            };
            let file = f.id;
            f.pending = None;
            let Some(index) = index else {
                // The worker lost its mirror; the next snapshot is a full copy.
                f.synced = None;
                continue;
            };
            f.synced = Some(id.revision);
            if f.doc.buffer.revision() == id.revision {
                f.indexed = Some(id.revision);
                f.index_wait = None;
                if let Some(cols) = indents
                    && let Some(key) = id.indents
                    && self.view.virtual_whitespace
                    && f.code
                {
                    f.indents = Some((id.revision, cols));
                    f.indents_for = key;
                }
                let old = std::mem::replace(&mut f.syntax, index);
                self.worker.retire(old);
                changed |= self.panes.iter().any(|p| p.file == file);
            } else {
                self.worker.retire(index)
            }
        }
        self.session.indexing = false;
        let active = self.panes[self.active].file;
        let want = (self.view.regular_indent.max(1), self.view.tab);
        'files: for pass in 0..2 {
            for index in 0..self.files.entries.len() {
                let slot = self.files.entries[index].id;
                if (slot == active) != (pass == 0) {
                    continue;
                }
                let f = &mut self.files[slot];
                let revision = f.doc.buffer.revision();
                if f.pending.is_some() {
                    self.session.indexing = true;
                } else if f.code
                    && (f.indexed != Some(revision)
                        || (self.view.virtual_whitespace && f.indents_stale(want)))
                {
                    self.session.indexing = true;
                    if fresh.contains(&slot) {
                        f.index_wait = None;
                        f.reindex_now = true;
                        continue;
                    }
                    // After the first index, wait for a quiet period before
                    // re-lexing: rapid edits would otherwise make the worker
                    // re-lex the whole buffer for revisions nobody displays.
                    if f.indexed.is_some() && !f.reindex_now {
                        let now = std::time::Instant::now();
                        let quiet = match f.index_wait {
                            Some((rev, key, at)) if rev == revision && key == want => {
                                at.elapsed() >= INDEX_QUIET
                            }
                            _ => {
                                f.index_wait = Some((revision, want, now));
                                false
                            }
                        };
                        if !quiet {
                            continue;
                        }
                    }
                    let ticket = self.session.next_job;
                    let id = Snapshot {
                        ticket,
                        revision,
                        indents: (self.view.virtual_whitespace && f.large()).then_some(want),
                        key: f.id.0,
                    };
                    let job = match f.synced.and_then(|from| f.doc.buffer.changes_from(from)) {
                        Some(changes) => fiveed_syntax::index::Job::Changes(
                            changes.into_iter().map(|c| (c.at, c.old, c.new)).collect(),
                        ),
                        None => {
                            let mut bytes = self.worker.spare();
                            f.doc.buffer.copy_to(&mut bytes);
                            fiveed_syntax::index::Job::Full(bytes)
                        }
                    };
                    if !self.worker.submit(id, job) {
                        break 'files;
                    }
                    f.pending = Some(ticket);
                    f.index_wait = None;
                    f.reindex_now = false;
                    self.session.next_job += 1;
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_scan_finds_change_beyond_the_sync_budget() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let mut paths = Vec::new();
        for i in 0..80 {
            let path = dir.path().join(format!("f{i}.txt"));
            std::fs::write(&path, b"one").unwrap();
            paths.push(path);
        }
        for path in &paths {
            e.open(path, None).unwrap();
        }
        let last = paths[79].clone();
        std::fs::write(&last, b"two").unwrap();
        let started = std::time::Instant::now();
        let mut detected = false;
        while started.elapsed() < Duration::from_secs(3) {
            e.poll();
            if e.files
                .iter()
                .any(|f| f.doc.path() == Some(last.as_path()) && f.reading.is_some())
            {
                detected = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(detected, "background scanner did not report the change");
        let id = e
            .files
            .iter()
            .find(|f| f.doc.path() == Some(last.as_path()))
            .unwrap()
            .id;
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while e.files[id].reading.is_some() && std::time::Instant::now() < deadline {
            e.poll_index();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(e.files[id].doc.buffer.bytes().as_ref(), b"two");
    }

    #[test]
    fn reload_scan_coalesces_bursts_and_joins_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"one").unwrap();
        let scan = ReloadScan::spawn();
        let id = FileId(42);
        for _ in 0..10_000 {
            scan.track(id, path.clone(), None);
        }
        assert!(lock(&scan.shared.jobs).len() <= 1);
        let started = std::time::Instant::now();
        let mut changed = false;
        while started.elapsed() < Duration::from_secs(3) {
            let diffs = scan.take_changed();
            if diffs.iter().any(|(file, p)| *file == id && p == &path) {
                changed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(changed, "coalesced track job did not report the file");
        let started = std::time::Instant::now();
        drop(scan);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn reload_scan_drop_joins_an_idle_worker() {
        let scan = ReloadScan::spawn();
        let started = std::time::Instant::now();
        drop(scan);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
