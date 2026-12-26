use super::*;
use std::fs;
use std::path::PathBuf;

/// Stable handle for a buffer. Never reused; frames keep resolving to the
/// same buffer even when other buffers are closed or moved in the file list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub(super) struct FileId(pub(super) u64);

#[derive(Default)]
pub(super) struct Files {
    pub(super) entries: Vec<File>,
    pub(super) slots: HashMap<FileId, usize>,
    pub(super) next: u64,
}
impl Files {
    pub(super) fn alloc(&mut self) -> FileId {
        let id = FileId(self.next);
        self.next += 1;
        id
    }
    /// Append `file`, giving it a fresh id.
    pub(super) fn push(&mut self, mut file: File) -> FileId {
        let id = self.alloc();
        file.id = id;
        let index = self.entries.len();
        self.entries.push(file);
        self.slots.insert(id, index);
        id
    }
    /// Insert `file` at `index`, giving it a fresh id and shifting later
    /// buffers down without changing their ids.
    pub(super) fn insert(&mut self, index: usize, mut file: File) -> FileId {
        let id = self.alloc();
        file.id = id;
        self.entries.insert(index, file);
        self.reindex_from(index);
        id
    }
    /// Replace a buffer's contents while keeping its id and position.
    pub(super) fn replace(&mut self, id: FileId, mut file: File) {
        let Some(index) = self.slot(id) else {
            return;
        };
        file.id = id;
        self.entries[index] = file;
    }
    /// Remove a buffer; every other buffer keeps its id.
    pub(super) fn remove(&mut self, id: FileId) -> Option<File> {
        let index = self.slot(id)?;
        self.slots.remove(&id);
        let file = self.entries.remove(index);
        self.reindex_from(index);
        Some(file)
    }
    /// Move a buffer to the end of the list while keeping its id.
    pub(super) fn move_to_end(&mut self, id: FileId) {
        let Some(index) = self.slot(id) else {
            return;
        };
        if index + 1 == self.entries.len() {
            return;
        }
        let file = self.entries.remove(index);
        self.entries.push(file);
        self.reindex_from(index);
    }
    fn reindex_from(&mut self, index: usize) {
        for (i, f) in self.entries.iter().enumerate().skip(index) {
            self.slots.insert(f.id, i);
        }
    }
    pub(super) fn slot(&self, id: FileId) -> Option<usize> {
        self.slots.get(&id).copied()
    }
    fn indexed_slot(&self, id: FileId) -> usize {
        self.slot(id).unwrap_or(0)
    }
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
    pub(super) fn get(&self, id: FileId) -> Option<&File> {
        self.slot(id).and_then(|i| self.entries.get(i))
    }
    pub(super) fn get_mut(&mut self, id: FileId) -> Option<&mut File> {
        self.slot(id).and_then(|i| self.entries.get_mut(i))
    }
    pub(super) fn iter(&self) -> std::slice::Iter<'_, File> {
        self.entries.iter()
    }
    pub(super) fn iter_mut(&mut self) -> std::slice::IterMut<'_, File> {
        self.entries.iter_mut()
    }
    /// Apply `f` to every jump-list hit targeting `id`, bumping a file's list
    /// revision at most once if any of its hits changed.
    pub(super) fn update_hits_target(
        &mut self,
        id: FileId,
        mut f: impl FnMut(&mut navigation::Hit),
    ) {
        for file in self.iter_mut() {
            let mut changed = false;
            for hit in &mut file.list.hits {
                if hit.target == Some(id) {
                    f(hit);
                    changed = true;
                }
            }
            if changed {
                file.list.bump();
            }
        }
    }
}
impl IndexOps<FileId> for Files {
    type Output = File;
    fn index(&self, id: FileId) -> &File {
        let index = self.indexed_slot(id);
        self.entries.get(index).unwrap_or(&self.entries[0])
    }
}
impl IndexMut<FileId> for Files {
    fn index_mut(&mut self, id: FileId) -> &mut File {
        let index = self.indexed_slot(id);
        &mut self.entries[index]
    }
}
#[cfg(test)]
impl IndexOps<usize> for Files {
    type Output = File;
    fn index(&self, index: usize) -> &File {
        &self.entries[index]
    }
}
#[cfg(test)]
impl IndexMut<usize> for Files {
    fn index_mut(&mut self, index: usize) -> &mut File {
        &mut self.entries[index]
    }
}

pub(super) struct File {
    /// Assigned by `Files` when the buffer is added.
    pub(super) id: FileId,
    pub(super) font_size: Option<u32>,
    pub(super) endings: Option<Endings>,
    pub(super) list: navigation::List,
    pub(super) doc: Document,
    pub(super) views: [View; layout::LIMIT],
    pub(super) label: String,
    pub(super) readonly: bool,
    pub(super) code: bool,
    pub(super) whitespace: bool,
    pub(super) syntax: Index,
    pub(super) indexed: Option<u64>,
    pub(super) pending: Option<usize>,
    /// Revision whose text the syntax worker keeps mirrored for this buffer.
    pub(super) synced: Option<u64>,
    /// Ticket of the disk read in flight for this file.
    pub(super) reading: Option<usize>,
    /// Line wrapping chosen with toggle_line_wrap, instead of the default.
    pub(super) wrap: Option<bool>,
    /// Virtual indentation columns and the revision they describe.
    pub(super) indents: Option<(u64, Vec<usize>)>,
    /// Regular indent and tab width that `indents` were computed with.
    pub(super) indents_for: (usize, usize),
    /// Revision and indentation settings waiting for the quiet period before
    /// the worker re-indexes an edited buffer.
    pub(super) index_wait: Option<(u64, (usize, usize), std::time::Instant)>,
    /// A disk reload wants indexing on the next poll without waiting out the
    /// edit quiet period.
    pub(super) reindex_now: bool,
}
impl File {
    pub(super) fn new(doc: Document, label: &str, readonly: bool) -> Self {
        Self {
            id: FileId::default(),
            font_size: None,
            endings: None,
            list: Default::default(),
            doc,
            views: [View::default(); layout::LIMIT],
            label: label.to_string(),
            readonly,
            code: false,
            whitespace: false,
            syntax: Index::default(),
            indexed: None,
            pending: None,
            synced: None,
            reading: None,
            wrap: None,
            indents: None,
            indents_for: (0, 0),
            index_wait: None,
            reindex_now: false,
        }
    }
    pub(super) fn newline(&self) -> &'static [u8] {
        self.endings
            .unwrap_or_else(|| self.doc.buffer.detect_endings())
            .newline()
    }
    pub(super) fn prepare_save(&mut self) {
        if let Some(mode) = self.endings {
            self.doc.buffer.normalize_endings(mode, &mut self.views);
        }
    }
    pub(super) fn save(&mut self) -> io::Result<()> {
        self.prepare_save();
        self.doc.save()
    }
    pub(super) fn refresh_name(&mut self, extensions: &str) {
        if let Some(path) = self.doc.path() {
            let raw = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.label = clean_limited(&raw, 1024);
            self.code = files::is_code(path, extensions)
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("cpp" | "h" | "c" | "hpp" | "cc")
                );
            if !self.code {
                self.indexed = None;
                self.pending = None;
                self.syntax = Index::default();
            }
        }
    }
    pub(super) fn change(&mut self, pane: usize, range: Range<usize>, text: &[u8]) {
        let next = range.start + text.len();
        if self
            .doc
            .buffer
            .edit(&[Edit { range, text }], &mut self.views)
            .is_err()
        {
            return;
        }
        self.views[pane].cursor = next;
    }
}

pub(super) fn is_code(path: &Path, extensions: &str) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            !ext.is_empty() && extensions.split('.').any(|candidate| candidate == ext)
        })
}

const MAX_CODE_ENTRIES: usize = 100_000;
const MAX_CODE_FILES: usize = 10_000;

/// Safety bounds for opening files discovered by a project load or directory
/// scan. Generous for normal trees, but stops a hostile project from opening
/// an unbounded number or size of files synchronously.
#[derive(Clone, Copy, Debug)]
pub(super) struct AutoOpenLimits {
    pub files: usize,
    pub bytes: u64,
    pub file_bytes: u64,
}
impl Default for AutoOpenLimits {
    fn default() -> Self {
        Self {
            files: 2048,
            bytes: 128 << 20,
            file_bytes: 16 << 20,
        }
    }
}

/// What a bounded auto-open pass did, for reporting skipped files and why.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct OpenReport {
    pub opened: usize,
    pub not_regular: usize,
    pub too_large: usize,
    pub unreadable: usize,
    pub count_limited: usize,
    pub size_limited: usize,
}
impl OpenReport {
    pub(super) fn skipped(&self) -> usize {
        self.not_regular + self.too_large + self.unreadable + self.count_limited + self.size_limited
    }
    pub(super) fn skipped_summary(&self) -> Option<String> {
        let skipped = self.skipped();
        if skipped == 0 {
            return None;
        }
        let mut reasons = Vec::new();
        if self.not_regular > 0 {
            reasons.push(format!("{} not regular files", self.not_regular));
        }
        if self.too_large > 0 {
            reasons.push(format!("{} too large", self.too_large));
        }
        if self.unreadable > 0 {
            reasons.push(format!("{} unreadable", self.unreadable));
        }
        if self.count_limited > 0 {
            reasons.push(format!("{} over the file limit", self.count_limited));
        }
        if self.size_limited > 0 {
            reasons.push(format!("{} over the size limit", self.size_limited));
        }
        Some(format!("skipped {skipped}: {}", reasons.join(", ")))
    }
}

/// Walk a directory tree for code files, bounded by `limits` = (entries, files).
pub(super) fn collect_code_files(
    start: PathBuf,
    recursive: bool,
    extensions: &str,
    limits: (usize, usize),
) -> io::Result<Vec<PathBuf>> {
    let (max_entries, max_files) = limits;
    let mut dirs = vec![start];
    let mut paths = vec![];
    let mut entries = 0usize;
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            entries += 1;
            if entries > max_entries {
                return Err(io::Error::other("Too many directory entries"));
            }
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let ty = entry.file_type()?;
            if recursive && ty.is_dir() {
                dirs.push(entry.path());
            } else if ty.is_file() && is_code(&entry.path(), extensions) {
                if paths.len() >= max_files {
                    return Err(io::Error::other("Too many code files"));
                }
                paths.push(entry.path());
            }
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

impl Editor {
    pub(super) fn global_history(&mut self, redo: bool) {
        let groups = self
            .files
            .iter()
            .filter(|f| !f.readonly)
            .filter_map(|f| f.doc.buffer.history_group(redo));
        let Some(group) = (if redo { groups.min() } else { groups.max() }) else {
            return;
        };
        let mut first = None;
        let mut visible = false;
        for f in self.files.iter_mut() {
            let id = f.id;
            if f.readonly {
                continue;
            }
            let b = &mut f.doc.buffer;
            while b.history_group(redo) == Some(group) {
                if redo {
                    b.redo(&mut f.views);
                } else {
                    b.undo(&mut f.views);
                }
                first.get_or_insert(id);
                visible |= self.panes.iter().any(|p| p.file == id);
            }
        }
        if !visible && let Some(id) = first {
            self.show(self.active, id);
        }
    }

    /// Open scanned paths under per-file, total-byte and file-count bounds.
    /// Already-open buffers are left alone and not counted again. Individual
    /// unreadable, non-regular or oversized files are skipped and reported
    /// instead of aborting the whole batch.
    pub(super) fn open_scanned(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        limits: AutoOpenLimits,
    ) -> OpenReport {
        let mut report = OpenReport::default();
        let mut open_paths = self
            .files
            .iter()
            .filter_map(|f| f.doc.path().map(Path::to_path_buf))
            .collect::<std::collections::HashSet<_>>();
        let mut opened_bytes = 0u64;
        let mut size_stopped = false;
        for path in paths {
            let Ok(path) = std::path::absolute(&path) else {
                report.unreadable += 1;
                continue;
            };
            if open_paths.contains(&path) {
                continue;
            }
            if size_stopped {
                report.size_limited += 1;
                continue;
            }
            if report.opened >= limits.files {
                report.count_limited += 1;
                continue;
            }
            let Ok(meta) = fs::metadata(&path) else {
                report.unreadable += 1;
                continue;
            };
            if !meta.is_file() {
                report.not_regular += 1;
                continue;
            }
            let size = meta.len();
            if size > limits.file_bytes {
                report.too_large += 1;
                continue;
            }
            if opened_bytes.saturating_add(size) > limits.bytes {
                report.size_limited += 1;
                size_stopped = true;
                continue;
            }
            match self.open(&path, None) {
                Ok(()) => {
                    report.opened += 1;
                    opened_bytes += size;
                    open_paths.insert(path);
                }
                Err(_) => report.unreadable += 1,
            }
        }
        report
    }

    /// Bounds for opening all code in a directory tree.
    pub(super) fn open_code(&mut self, recursive: bool) -> io::Result<()> {
        self.open_code_with_limits(recursive, AutoOpenLimits::default())
    }

    pub(super) fn open_code_with_limits(
        &mut self,
        recursive: bool,
        limits: AutoOpenLimits,
    ) -> io::Result<()> {
        let paths = collect_code_files(
            self.build.directory.clone(),
            recursive,
            &self.session.extensions,
            (MAX_CODE_ENTRIES, MAX_CODE_FILES),
        )?;
        let report = self.open_scanned(paths, limits);
        let message = match report.skipped_summary() {
            Some(summary) => format!("Opened {} files ({summary})", report.opened),
            None => format!("Opened {} files", report.opened),
        };
        if report.skipped() > 0 {
            self.log_to_messages(&message);
        }
        self.session.message = message;
        Ok(())
    }

    pub(super) fn close_code(&mut self) -> io::Result<()> {
        let mut kept = 0;
        let ids = self
            .files
            .iter()
            .rev()
            .filter(|f| f.id != self.scratch && f.id != self.messages)
            .map(|f| f.id)
            .collect::<Vec<_>>();
        for id in ids {
            let f = &self.files[id];
            if !f.readonly
                && f.doc
                    .path()
                    .is_some_and(|p| is_code(p, &self.session.extensions))
            {
                if f.doc.buffer.is_dirty() {
                    kept += 1;
                } else {
                    self.kill(id, false)?;
                }
            }
        }
        if kept > 0 {
            self.session.message = format!("Kept {kept} unsaved buffers open");
        }
        Ok(())
    }

    pub(super) fn file_query(&mut self, cmd: Command) -> io::Result<()> {
        let file = self.panes[self.active].file;
        if self.files[file].readonly || self.files[file].doc.path().is_none() {
            return Err(io::Error::other("Choose a saved file first"));
        }
        self.ask(cmd);
        Ok(())
    }

    pub(super) fn confirm_close(
        &mut self,
        target: FileId,
        action: command::CloseConfirm,
    ) -> io::Result<()> {
        if action == command::CloseConfirm::Delete {
            self.files[target].doc.delete()?;
        }
        self.kill(target, true)
    }

    pub(super) fn save_as(&mut self, id: FileId, name: &str, rename: bool) -> io::Result<()> {
        if name.is_empty() {
            return Ok(());
        }
        let f = &self.files[id];
        let dir = if rename {
            f.doc
                .path()
                .and_then(Path::parent)
                .ok_or_else(|| io::Error::other("Missing parent"))?
        } else {
            &self.build.directory
        };
        let path = std::path::absolute(dir.join(name))?;
        if self.files.iter().any(|f| f.doc.path() == Some(&path)) {
            return Err(io::Error::other("Destination is already open"));
        }
        let f = &mut self.files[id];
        if rename {
            f.doc.rename(&path)?;
        } else {
            f.prepare_save();
            f.doc.save_new(&path)?;
        }
        f.refresh_name(&self.session.extensions);
        self.track_reload_file(id, &path);
        // A freshly named scratch buffer takes over the old scratch handle;
        // a new empty scratch buffer goes back into the first slot. Other
        // holders keep their stable FileId, so no references need rewriting.
        if id == self.scratch {
            self.files.move_to_end(id);
            let fresh = self
                .files
                .insert(0, File::new(Document::scratch(), "*scratch*", false));
            self.scratch = fresh;
        }
        self.files
            .update_hits_target(id, |hit| hit.path = Some(path.clone()));
        if rename {
            self.indent_before_save(id);
            self.files[id].save()?;
        }
        Ok(())
    }
}

impl Editor {
    pub(super) fn files_command(&mut self, cmd: Command) -> io::Result<bool> {
        let p = self.active;
        let id = self.panes[p].file;
        match cmd {
            KillBuffer => self.kill(id, false)?,
            DeleteFileQuery | RenameFileQuery => self.file_query(cmd)?,
            MakeDirectoryQuery => self.ask(cmd),
            GoToUserDirectory => {
                let dir = self
                    .user_directory
                    .as_ref()
                    .ok_or_else(|| io::Error::other("No user configuration directory"))?;
                std::fs::create_dir_all(dir)?;
                self.build.directory = std::path::absolute(dir)?;
                self.session.message = self.build.directory.display().to_string();
            }
            OpenAllCode | OpenAllCodeRecursive => self.open_code(cmd == OpenAllCodeRecursive)?,
            CloseAllCode => self.close_code()?,
            UndoAllBuffers | RedoAllBuffers => self.global_history(cmd == RedoAllBuffers),
            QuickSwapBuffer => self.quick_swap(),
            OpenFileInQuotes | OpenMatchingFileCpp => self.related_file(cmd)?,
            InteractiveOpen
            | InteractiveKillBuffer
            | InteractiveOpenOrNew
            | InteractiveNew
            | OpenInOther
            | InteractiveSwitchBuffer
            | CommandLister
            | SaveToQuery => self.ask(cmd),
            QueryReplace
            | QueryReplaceIdentifier
            | QueryReplaceSelection
            | ReplaceInRange
            | ReplaceInBuffer
            | ReplaceInAllBuffers => self.start_replace(cmd)?,
            Save => {
                if self.files[id].readonly {
                    return Ok(false);
                }
                if self.files[id].doc.path().is_none() {
                    self.ask(SaveToQuery)
                } else {
                    self.indent_before_save(id);
                    self.files[id].save()?;
                    self.session.message = "Saved".into()
                }
            }
            SaveAllDirtyBuffers => self.save_all()?,
            Reopen | ReloadFromDisk => {
                let f = &mut self.files[id];
                f.doc.reload(true, &mut f.views)?;
            }
            SetEolModeFromContents | SetEolModeToLf | SetEolModeToCrlf | SetEolModeToBinary => {
                if self.files[id].readonly {
                    return Ok(false);
                }
                let f = &mut self.files[id];
                let b = &f.doc.buffer;
                let mode = match cmd {
                    SetEolModeToLf => Endings::Lf,
                    SetEolModeToCrlf => Endings::Crlf,
                    SetEolModeToBinary => Endings::Binary,
                    _ => b.detect_endings(),
                };
                f.endings = Some(mode);
                self.session.message = match mode {
                    Endings::Lf => "Convert to LF on save",
                    Endings::Crlf => "Convert to CRLF on save",
                    Endings::Binary => "Binary mode, keep original line endings",
                }
                .into();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with(dir: &Path, ext: &str) -> Editor {
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        e.build.directory = dir.to_path_buf();
        e.session.extensions = ext.to_owned();
        e
    }

    fn opened_labels(e: &Editor) -> Vec<String> {
        e.files
            .iter()
            .filter(|f| f.doc.path().is_some())
            .map(|f| f.label.clone())
            .collect()
    }

    #[test]
    fn open_code_opens_normal_small_trees() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn a() {}").unwrap();
        std::fs::write(dir.path().join("b.rs"), "fn b() {}").unwrap();
        let mut e = editor_with(dir.path(), ".rs");
        e.open_code(false).unwrap();
        assert_eq!(opened_labels(&e), ["a.rs", "b.rs"]);
        assert_eq!(e.session.message, "Opened 2 files");
    }

    #[test]
    fn open_code_enforces_count_and_byte_budgets() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            std::fs::write(dir.path().join(format!("f{i}.rs")), "x").unwrap();
        }
        let mut e = editor_with(dir.path(), ".rs");
        e.open_code_with_limits(
            false,
            AutoOpenLimits {
                files: 2,
                bytes: 1 << 20,
                file_bytes: 1 << 20,
            },
        )
        .unwrap();
        assert_eq!(opened_labels(&e), ["f0.rs", "f1.rs"]);
        assert!(
            e.session.message.contains("Opened 2 files")
                && e.session
                    .message
                    .contains("skipped 3: 3 over the file limit"),
            "{}",
            e.session.message
        );
        let log = e.files[e.messages].doc.buffer.bytes();
        assert!(String::from_utf8_lossy(&log).contains("skipped 3"));

        let dir = tempfile::tempdir().unwrap();
        for i in 0..4 {
            std::fs::write(dir.path().join(format!("g{i}.rs")), [b'x'; 64]).unwrap();
        }
        let mut e = editor_with(dir.path(), ".rs");
        e.open_code_with_limits(
            false,
            AutoOpenLimits {
                files: 10,
                bytes: 100,
                file_bytes: 1000,
            },
        )
        .unwrap();
        assert_eq!(opened_labels(&e), ["g0.rs"]);
        assert!(
            e.session.message.contains("3 over the size limit"),
            "{}",
            e.session.message
        );
    }

    #[test]
    fn open_code_skips_oversized_files_before_reading() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn a() {}").unwrap();
        let big = dir.path().join("b.rs");
        std::fs::File::create(&big)
            .unwrap()
            .set_len((16 << 20) + 1)
            .unwrap();
        let mut e = editor_with(dir.path(), ".rs");
        e.open_code(false).unwrap();
        assert_eq!(opened_labels(&e), ["a.rs"]);
        assert!(
            e.session.message.contains("skipped 1: 1 too large"),
            "{}",
            e.session.message
        );
    }

    #[test]
    fn unknown_file_ids_are_handled_gracefully() {
        let mut files = Files::default();
        let id = files.push(File::new(Document::scratch(), "a.txt", false));
        let missing = FileId(999);
        assert_eq!(files.slot(id), Some(0));
        assert_eq!(files.slot(missing), None);
        assert!(files.get(missing).is_none());
        assert!(files.get_mut(missing).is_none());
        files.replace(missing, File::new(Document::scratch(), "ghost.txt", false));
        files.move_to_end(missing);
        assert!(files.remove(missing).is_none());
        assert_eq!(files.len(), 1);
        assert_eq!(files.remove(id).map(|f| f.label), Some("a.txt".into()));
        assert_eq!(files.len(), 0);
    }

    #[test]
    fn invalid_file_change_is_a_noop() {
        let mut file = File::new(Document::scratch(), "a.txt", false);
        file.doc.buffer = Buffer::new(b"abc".to_vec());
        file.views[0].cursor = 1;
        file.change(0, 0..99, b"z");
        assert_eq!(file.doc.buffer.bytes().as_ref(), b"abc");
        assert_eq!(file.views[0].cursor, 1);
    }
}
