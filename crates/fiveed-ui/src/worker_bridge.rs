//! Background work: disk reads and lexer indexing, and their follow-up.
use super::*;

/// Quiet time after the last edit before the worker re-lexes an indexed buffer.
const INDEX_QUIET: std::time::Duration = std::time::Duration::from_millis(200);

impl Editor {
    pub fn poll(&mut self) -> bool {
        let changed = self.refresh_theme() | self.poll_index();
        if self.session.reload {
            for f in self.files.iter_mut() {
                let file = f.id;
                if self
                    .query
                    .as_ref()
                    .is_some_and(|q| q.file_identity_target() == Some(file))
                {
                    continue;
                }
                if f.reading.is_none()
                    && let Ok(true) = f.doc.needs_reload()
                    && let Some(path) = f.doc.path()
                {
                    self.reader.read(self.session.next_job, path.to_owned());
                    f.reading = Some(self.session.next_job);
                    self.session.next_job += 1;
                }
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
