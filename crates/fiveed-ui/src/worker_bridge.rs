//! Background work: disk reads and lexer indexing, and their follow-up.
use super::*;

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
        let order = std::iter::once(active)
            .chain(self.files.iter().map(|f| f.id).filter(|&s| s != active))
            .collect::<Vec<_>>();
        for slot in order {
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
                    continue;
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
                    break;
                }
                f.pending = Some(ticket);
                self.session.next_job += 1;
            }
        }
        changed
    }
}
