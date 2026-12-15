#![forbid(unsafe_code)]
mod agents;
mod buffers;
mod build;
mod chrome;
mod clipboard;
mod code;
mod completion;
mod cursor;
mod deck;
mod draw;
mod editing;
mod files;
mod follow;
mod git;
mod hints;
mod layout;
mod macros;
mod menus;
mod metrics;
mod navigation;
mod open;
mod palette;
mod reader;
mod replace;
mod themes;
mod window_chrome;
mod wrap;
use Command::*;
use fiveed_config::{Bindings, COMMANDS, Command, Config, SHIFT};
use fiveed_core::{Buffer, Document, Edit, Endings, View};
use fiveed_syntax::index::{Index, Snapshot, Worker};
use std::{
    collections::HashMap,
    io,
    ops::{Index as IndexOps, IndexMut, Range},
    path::Path,
};
pub use window_chrome::WindowChrome;

/// Stable handle for a buffer. Never reused; frames keep resolving to the
/// same buffer even when other buffers are closed or moved in the file list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
struct FileId(u64);

struct Files {
    entries: Vec<File>,
    slots: HashMap<FileId, usize>,
    next: u64,
}
impl Files {
    fn new() -> Self {
        Self {
            entries: vec![],
            slots: HashMap::new(),
            next: 0,
        }
    }
    fn alloc(&mut self) -> FileId {
        let id = FileId(self.next);
        self.next += 1;
        id
    }
    /// Append `file`, giving it a fresh id.
    fn push(&mut self, mut file: File) -> FileId {
        let id = self.alloc();
        file.id = id;
        let index = self.entries.len();
        self.entries.push(file);
        self.slots.insert(id, index);
        id
    }
    /// Insert `file` at `index`, giving it a fresh id and shifting later
    /// buffers down without changing their ids.
    fn insert(&mut self, index: usize, mut file: File) -> FileId {
        let id = self.alloc();
        file.id = id;
        self.entries.insert(index, file);
        for (i, f) in self.entries.iter().enumerate().skip(index) {
            self.slots.insert(f.id, i);
        }
        id
    }
    /// Replace a buffer's contents while keeping its id and position.
    fn replace(&mut self, id: FileId, mut file: File) {
        file.id = id;
        let index = self.slot(id);
        self.entries[index] = file;
    }
    /// Remove a buffer; every other buffer keeps its id.
    fn remove(&mut self, id: FileId) -> File {
        let index = self.slots.remove(&id).expect("valid file id");
        let file = self.entries.remove(index);
        for (i, f) in self.entries.iter().enumerate().skip(index) {
            self.slots.insert(f.id, i);
        }
        file
    }
    /// Move a buffer to the end of the list while keeping its id.
    fn move_to_end(&mut self, id: FileId) {
        let index = self.slot(id);
        if index + 1 == self.entries.len() {
            return;
        }
        let file = self.entries.remove(index);
        self.entries.push(file);
        for (i, f) in self.entries.iter().enumerate().skip(index) {
            self.slots.insert(f.id, i);
        }
    }
    fn slot(&self, id: FileId) -> usize {
        *self.slots.get(&id).expect("valid file id")
    }
    fn len(&self) -> usize {
        self.entries.len()
    }
    fn get(&self, id: FileId) -> Option<&File> {
        self.slots.get(&id).map(|&i| &self.entries[i])
    }
    fn get_mut(&mut self, id: FileId) -> Option<&mut File> {
        self.slots.get(&id).map(|&i| &mut self.entries[i])
    }
    fn iter(&self) -> std::slice::Iter<'_, File> {
        self.entries.iter()
    }
    fn iter_mut(&mut self) -> std::slice::IterMut<'_, File> {
        self.entries.iter_mut()
    }
}
impl IndexOps<FileId> for Files {
    type Output = File;
    fn index(&self, id: FileId) -> &File {
        &self.entries[self.slot(id)]
    }
}
impl IndexMut<FileId> for Files {
    fn index_mut(&mut self, id: FileId) -> &mut File {
        let index = self.slot(id);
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

struct File {
    /// Assigned by `Files` when the buffer is added.
    id: FileId,
    font_size: Option<u32>,
    endings: Option<Endings>,
    list: navigation::List,
    doc: Document,
    views: [View; layout::LIMIT],
    label: String,
    readonly: bool,
    code: bool,
    whitespace: bool,
    syntax: Index,
    indexed: Option<u64>,
    pending: Option<usize>,
    /// Ticket of the disk read in flight for this file.
    reading: Option<usize>,
    /// Line wrapping chosen with toggle_line_wrap, instead of the default.
    wrap: Option<bool>,
    /// Virtual indentation columns and the revision they describe.
    indents: Option<(u64, Vec<usize>)>,
    /// Regular indent and tab width that `indents` were computed with.
    indents_for: (usize, usize),
}
impl File {
    fn new(doc: Document, label: &str, readonly: bool) -> Self {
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
            reading: None,
            wrap: None,
            indents: None,
            indents_for: (0, 0),
        }
    }
    fn newline(&self) -> &'static [u8] {
        self.endings
            .unwrap_or_else(|| self.doc.buffer.detect_endings())
            .newline()
    }
    fn prepare_save(&mut self) {
        if let Some(mode) = self.endings {
            self.doc.buffer.normalize_endings(mode, &mut self.views);
        }
    }
    fn save(&mut self) -> io::Result<()> {
        self.prepare_save();
        self.doc.save()
    }
    fn refresh_name(&mut self, extensions: &str) {
        if let Some(path) = self.doc.path() {
            self.label = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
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
    fn change(&mut self, pane: usize, range: Range<usize>, text: &[u8]) {
        let next = range.start + text.len();
        self.doc
            .buffer
            .edit(&[Edit { range, text }], &mut self.views)
            .expect("view bounded by buffer");
        self.views[pane].cursor = next;
    }
}
#[derive(Clone, Copy, Default)]
struct Pane {
    metrics: Option<(i32, i32)>,
    rect: Option<fiveed_render::Rect>,
    hide_bar: bool,
    show_scrollbar: bool,
    scrolled: bool,
    previous: Option<FileId>,
    file: FileId,
    top: usize,
    /// Wrapped row of the top line shown first.
    sub: usize,
    left: usize,
    /// Text columns at the last frame, the wrap width.
    cols: usize,
}

struct Prompt {
    target: FileId,
    cmd: Command,
    input: String,
    selected: usize,
    /// The listing of an open prompt.
    open: Option<open::Open>,
}
impl Prompt {
    fn matches(&self) -> impl Iterator<Item = &'static fiveed_config::Entry> + '_ {
        COMMANDS.iter().filter(|c| c.name.contains(&self.input))
    }
}
pub struct Editor {
    recording: macros::Recording,
    completion: Option<completion::Completion>,
    git: Option<git::Panel>,
    agents: agents::Agents,
    replay: Option<follow::Replay>,
    build: build::Builds,
    files: Files,
    /// Handle of the built-in `*scratch*` buffer.
    scratch: FileId,
    /// Handle of the built-in `*messages*` buffer.
    messages: FileId,
    worker: Worker,
    reader: reader::Reader,
    next_job: usize,
    indexing: bool,
    jumps: Vec<(FileId, usize)>,
    jump_list: Option<FileId>,
    pub user_directory: Option<std::path::PathBuf>,
    extensions: String,
    layout: layout::Layout,
    panes: Vec<Pane>,
    active: usize,
    prompt: Option<Prompt>,
    replace: Option<replace::Replace>,
    bindings: Bindings,
    theme: Config,
    themes: themes::Themes,
    message: String,
    pub quit: bool,
    numbers: bool,
    highlight_line: bool,
    highlight_scopes: bool,
    highlight_parens: bool,
    notepad: bool,
    mouse_enabled: bool,
    drag_anchor: Option<(usize, usize)>,
    divider_drag: Option<layout::Divider>,
    scroll_drag: Option<i32>,
    fps: Option<draw::Meter>,
    cursors: cursor::Cursors,
    pub font_size: u32,
    pub toggle_fullscreen: bool,
    hints: bool,
    rows: usize,
    cols: usize,
    tab: usize,
    clipboard: clipboard::Clipboard,
    reload: bool,
    wrap_code: bool,
    wrap_output: bool,
    virtual_whitespace: bool,
    regular_indent: usize,
    indent_on_save: bool,
}

impl Editor {
    pub fn new(cfg: &Config, bindings: Bindings, theme: Config, log: &str) -> Self {
        let mut messages_doc = Document::scratch();
        messages_doc.buffer = Buffer::new(log.as_bytes().to_vec());
        let mut files = Files::new();
        let scratch = files.push(File::new(Document::scratch(), "*scratch*", false));
        let messages = files.push(File::new(messages_doc, "*messages*", true));
        Self {
            build: build::Builds::new(cfg),
            git: None,
            recording: Default::default(),
            completion: None,
            agents: agents::Agents::new(cfg),
            replay: None,
            worker: Worker::spawn(code::indents_of),
            reader: reader::Reader::spawn(),
            next_job: 0,
            indexing: false,
            jumps: vec![],
            jump_list: None,
            user_directory: None,
            extensions: cfg
                .string("treat_as_code")
                .unwrap_or(".cpp.c.h.hpp.cc")
                .into(),
            files,
            scratch,
            messages,
            layout: layout::Layout::pair(true),
            panes: vec![
                Pane {
                    hide_bar: !cfg.flag("use_file_bars", true),
                    file: scratch,
                    ..Default::default()
                },
                Pane {
                    hide_bar: !cfg.flag("use_file_bars", true),
                    file: messages,
                    ..Pane::default()
                },
            ],
            active: 0,
            prompt: None,
            replace: None,
            bindings,
            theme,
            themes: Default::default(),
            message: String::new(),
            quit: false,
            notepad: cfg.string("mode") == Some("notepad-like"),
            mouse_enabled: true,
            drag_anchor: None,
            divider_drag: None,
            scroll_drag: None,
            fps: None,
            cursors: Default::default(),
            font_size: cfg.number("default_font_size").unwrap_or(13).clamp(6, 128),
            toggle_fullscreen: false,
            highlight_line: false,
            highlight_scopes: cfg.flag("use_scope_highlight", true),
            highlight_parens: cfg.flag("use_paren_helper", true),
            numbers: cfg.flag("show_line_number_margins", true),
            hints: cfg.flag("show_key_hints", true),
            rows: 20,
            cols: 40,
            tab: cfg.number("default_tab_width").unwrap_or(4).clamp(1, 64) as usize,
            clipboard: Default::default(),
            reload: cfg.flag("reload_changed_files", true),
            wrap_code: cfg.flag("enable_code_wrapping", false),
            wrap_output: cfg.flag("enable_output_wrapping", false),
            virtual_whitespace: cfg.flag("enable_virtual_whitespace", false),
            regular_indent: cfg
                .number("virtual_whitespace_regular_indent")
                .unwrap_or(4)
                .clamp(0, 64) as usize,
            indent_on_save: cfg.flag("automatically_indent_text_on_save", false),
        }
    }
    pub fn open(&mut self, path: &Path, pane: Option<usize>) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        let id = if let Some(id) = self
            .files
            .iter()
            .find(|file| file.doc.path() == Some(&path))
            .map(|file| file.id)
        {
            id
        } else {
            let doc = Document::open(&path)?;
            let mut file = File::new(doc, "", false);
            file.refresh_name(&self.extensions);
            self.files.push(file)
        };
        if let Some(p) = pane {
            self.show(p, id)
        }
        Ok(())
    }
    fn show(&mut self, pane: usize, file: FileId) {
        self.agents.hide(pane);
        if self.panes[pane].file == file {
            return;
        }
        self.panes[pane] = Pane {
            hide_bar: self.panes[pane].hide_bar,
            show_scrollbar: self.panes[pane].show_scrollbar,
            previous: Some(self.panes[pane].file),
            file,
            ..Pane::default()
        };
    }
    fn file(&self) -> &File {
        &self.files[self.panes[self.active].file]
    }
    pub fn buffer(&self) -> &Buffer {
        &self.file().doc.buffer
    }
    /// Append a line to the `*messages*` buffer, keeping the existing 4 MiB cap.
    fn log_to_messages(&mut self, msg: &str) {
        let log = &mut self.files[self.messages].doc.buffer;
        if log.len() < 4 << 20 {
            log.append_output(format!("{msg}\n").as_bytes())
        }
    }
    pub fn poll(&mut self) -> bool {
        let changed = self.refresh_theme() | self.poll_index();
        if self.reload {
            for f in self.files.iter_mut() {
                let file = f.id;
                if self.prompt.as_ref().is_some_and(|q| {
                    q.target == file && matches!(q.cmd, DeleteFileQuery | RenameFileQuery)
                }) {
                    continue;
                }
                if f.reading.is_none()
                    && let Ok(true) = f.doc.needs_reload()
                    && let Some(path) = f.doc.path()
                {
                    self.reader.read(self.next_job, path.to_owned());
                    f.reading = Some(self.next_job);
                    self.next_job += 1;
                }
            }
        }
        changed
    }

    pub fn indexing(&self) -> bool {
        self.indexing || self.reading()
    }
    fn reading(&self) -> bool {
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
            if self.prompt.as_ref().is_some_and(|q| {
                q.target == file && matches!(q.cmd, DeleteFileQuery | RenameFileQuery)
            }) {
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
            if f.doc.buffer.revision() == id.revision {
                f.indexed = Some(id.revision);
                if let Some(cols) = indents
                    && let Some(key) = id.indents
                    && self.virtual_whitespace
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
        self.indexing = false;
        let active = self.panes[self.active].file;
        let want = (self.regular_indent.max(1), self.tab);
        let order = std::iter::once(active)
            .chain(self.files.iter().map(|f| f.id).filter(|&s| s != active))
            .collect::<Vec<_>>();
        for slot in order {
            let f = &mut self.files[slot];
            let revision = f.doc.buffer.revision();
            if f.pending.is_some() {
                self.indexing = true;
            } else if f.code
                && (f.indexed != Some(revision)
                    || (self.virtual_whitespace && f.indents_stale(want)))
            {
                self.indexing = true;
                if fresh.contains(&slot) {
                    continue;
                }
                let ticket = self.next_job;
                let mut bytes = self.worker.spare();
                f.doc.buffer.copy_to(&mut bytes);
                if !self.worker.submit(
                    Snapshot {
                        ticket,
                        revision,
                        indents: (self.virtual_whitespace && f.large()).then_some(want),
                    },
                    bytes,
                ) {
                    break;
                }
                f.pending = Some(ticket);
                self.next_job += 1;
            }
        }
        changed
    }

    fn jump(&mut self, back: bool) {
        let pane = self.active;
        let id = self.panes[pane].file;
        let f = &self.files[id];
        let pos = f.views[pane].cursor;
        let target = if back {
            self.jumps.pop()
        } else {
            if f.indexed != Some(f.doc.buffer.revision()) {
                return;
            }
            let Some(token) = f.syntax.at(pos) else {
                return;
            };
            let name = f.doc.buffer.slice(token.at..token.end);
            self.files.iter().find_map(|candidate| {
                if candidate.indexed != Some(candidate.doc.buffer.revision()) {
                    return None;
                }
                candidate
                    .syntax
                    .symbols
                    .iter()
                    .find(|s| s.name == name.as_ref())
                    .map(|s| (candidate.id, s.offset))
            })
        };
        if let Some((file, at)) = target {
            if !back {
                self.jumps.push((id, pos))
            }
            self.show(pane, file);
            self.files[file].views[pane].cursor = at.min(self.files[file].doc.buffer.len());
        }
    }
    pub fn close(&mut self) {
        if let Some(g) = &mut self.git {
            g.focus = false;
        }
        if self.files.iter().any(|f| f.doc.buffer.is_dirty()) {
            self.ask(Exit5ed)
        } else {
            self.quit = true
        }
    }
    fn ask(&mut self, cmd: Command) {
        if !matches!(
            cmd,
            QueryReplace
                | QueryReplaceSelection
                | QueryReplaceIdentifier
                | ReplaceInBuffer
                | ReplaceInAllBuffers
                | ReplaceInRange
        ) {
            self.replace = None;
        }
        let (input, open) = self.open_start(cmd);
        self.prompt = Some(Prompt {
            target: self.panes[self.active].file,
            cmd,
            input,
            selected: 0,
            open,
        })
    }
    fn insert(&mut self, text: &[u8]) {
        let p = self.active;
        let f = &mut self.files[self.panes[p].file];
        if f.readonly {
            return;
        }
        let pos = f.views[p].cursor;
        let selection = f.views[p].selection().filter(|_| self.notepad);
        let before = selection.clone().unwrap_or(pos..pos);
        f.change(p, before.clone(), text);
        if self.notepad {
            f.views[p].mark = None
        }
        // write_text_and_auto_indent: layout punctuation reindents the lines.
        if f.code && text.iter().any(|c| b";:{}()[]#\n\t".contains(c)) {
            let at = f.views[p].cursor;
            // The old selection end is no longer a position in the edited text.
            let span = before.start..at;
            f.indent_span(p, span, true, &self.build.settings, self.tab)
        }
    }

    fn dispatch(&mut self, key: &str, mods: u8, text: Option<&str>) {
        if !matches!(
            self.key_command(key, mods),
            Some(PasteNext | PasteNextAndIndent | MultiPaste)
        ) {
            self.clipboard.reset()
        }
        if self.prompt.is_none() && self.git_input(key, mods, text) {
            return;
        }
        if self.prompt.is_none()
            && !matches!(
                self.key_command(key, mods),
                Some(WordComplete | WordCompleteDropDown)
            )
        {
            self.completion = None
        }
        self.end_drag();
        self.panes[self.active].scrolled = false;
        self.message.clear();
        if let Some(mut q) = self.prompt.take() {
            if self.replace.is_some() {
                self.replace_input(q, key, mods, text);
                return;
            }
            if matches!(q.cmd, MultiPasteInteractive | BeginClipboardCollectionMode) {
                self.clipboard_prompt_input(q, key, mods);
                return;
            }
            if matches!(q.cmd, KillBuffer | DeleteFileQuery) {
                if key == "Y"
                    && mods & !SHIFT == 0
                    && let Err(e) = self.confirm_close(q)
                {
                    self.message = e.to_string()
                }
                return;
            }
            if q.open.is_some() {
                self.open_input(q, key, mods, text);
                return;
            }
            if q.cmd == ProjectFkeyCommand {
                let allow = key == "Y" && mods & !SHIFT == 0;
                if let Err(e) = self.confirm(allow) {
                    self.message = e.to_string();
                }
                return;
            }
            match key {
                "V" if mods == fiveed_config::CONTROL => {
                    q.input
                        .push_str(&String::from_utf8_lossy(self.clipboard.top()));
                    q.selected = 0;
                }
                "Escape" => return,
                "Return" => {
                    let reset = q.cmd != CommandLister;
                    if let Err(e) = self.answer(q) {
                        self.message = e.to_string();
                    }
                    if reset && self.notepad && self.prompt.is_none() {
                        self.snap_mark()
                    }
                    return;
                }
                "Backspace" => {
                    q.input.pop();
                    q.selected = 0
                }
                "Down" => {
                    let count = if matches!(
                        q.cmd,
                        ViewJumpListWithLister | WordCompleteDropDown | SnippetLister
                    ) {
                        self.choices(&q).len()
                    } else if q.cmd == ThemeLister {
                        self.themes.choices(&q.input).count()
                    } else if matches!(q.cmd, InteractiveSwitchBuffer | InteractiveKillBuffer) {
                        self.buffer_choices(&q).len()
                    } else if q.cmd == AgentOpen {
                        self.agents
                            .definitions
                            .iter()
                            .filter(|a| a.name.contains(&q.input))
                            .count()
                    } else if q.cmd == ProjectCommandLister {
                        self.project_commands()
                            .filter(|name| name.contains(&q.input))
                            .count()
                    } else {
                        q.matches().count()
                    };
                    q.selected = (q.selected + 1).min(count.saturating_sub(1))
                }
                "Up" => q.selected = q.selected.saturating_sub(1),
                _ => {
                    if let Some(s) = text {
                        q.input.push_str(s);
                        q.selected = 0
                    }
                }
            }
            self.prompt = Some(q);
            return;
        }
        if self.agent_focused() {
            let result = if let Some(cmd) = self.key_command(key, mods) {
                self.run(cmd)
            } else {
                let term = self.agents.session_mut(self.active).unwrap();
                term.input(key, mods, text)
            };
            if let Err(e) = result {
                self.message = e.to_string()
            }
            return;
        }
        self.replay = None;
        self.agents.activity = None;
        let mut command = self.key_command(key, mods);
        let mut extend = false;
        if self.notepad
            && mods & SHIFT != 0
            && command.is_none()
            && matches!(
                key,
                "Up" | "Down" | "Right" | "Left" | "Home" | "End" | "PageUp" | "PageDown"
            )
        {
            command = self.key_command(key, mods & !SHIFT);
            extend = true;
        }
        if let Some(cmd) = command {
            let result = if cmd == ProjectFkeyCommand {
                let fkey = match key {
                    "0" => "F10".into(),
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => format!("F{key}"),
                    _ => key.into(),
                };
                self.project_key(&fkey)
            } else if extend {
                let p = self.active;
                let file = self.panes[p].file;
                let v = self.files[file].views[p];
                let result = self.run(cmd);
                if self.panes.get(p).is_some_and(|pane| pane.file == file) {
                    let f = &mut self.files[file];
                    f.views[p].mark = Some(v.mark.unwrap_or(v.cursor).min(f.doc.buffer.len()))
                }
                result
            } else {
                self.run(cmd)
            };
            if let Err(e) = result {
                self.message = e.to_string()
            }
        } else if mods & !SHIFT == 0 {
            match key {
                "Return" => self.newline(),
                "Tab" => self.insert(b"\t"),
                _ => {
                    if let Some(s) = text {
                        self.insert(s.as_bytes())
                    }
                }
            }
        }
    }
    fn newline(&mut self) {
        let b = self.buffer();
        let mut text = self.file().newline().to_vec();
        if self.file().code {
            let pos = self.file().views[self.active].cursor;
            let line = b.line(b.row(pos));
            let prefix = b.slice(line.start..pos);
            text.extend(prefix.iter().take_while(|&&c| matches!(c, b' ' | b'\t')));
            if prefix.trim_ascii_end().ends_with(b"{") {
                let cfg = &self.build.settings;
                if cfg.flag("indent_with_tabs", false) {
                    text.push(b'\t')
                } else {
                    text.extend(std::iter::repeat_n(
                        b' ',
                        cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize,
                    ));
                }
            }
        }
        self.insert(&text)
    }

    fn answer(&mut self, q: Prompt) -> io::Result<()> {
        let p = self.active;
        let id = self.panes[p].file;
        let f = &mut self.files[id];
        match q.cmd {
            SnippetLister | WordCompleteDropDown => return self.expand(&q),
            ViewJumpListWithLister => return self.pick_jump(&q),
            ListAllLocations
            | ListAllLocationsCaseInsensitive
            | ListAllSubstringLocations
            | ListAllSubstringLocationsCaseInsensitive
            | ListAllLocationsOfTypeDefinition => {
                return self.collect_locations(q.cmd, Some(&q.input));
            }
            ThemeLister => return self.choose_theme(&q),
            AgentOpen => {
                let (idx, _) = self
                    .agents
                    .definitions
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.name.contains(&q.input))
                    .nth(q.selected)
                    .ok_or_else(|| io::Error::other("No matching agent"))?;
                return self.open_agent(idx);
            }
            ExecuteAnyCli => {
                if let Some(out) = self.build.shell_out.take() {
                    if !q.input.is_empty() {
                        let spec =
                            fiveed_project::Build::shell(&self.build.directory, &q.input, &out);
                        self.start(spec.clone())?;
                        self.build.previous_shell = Some(spec);
                    }
                } else {
                    self.build.shell_out = Some(if q.input.is_empty() {
                        "*dump*".into()
                    } else {
                        q.input
                    });
                    self.ask(ExecuteAnyCli)
                }
            }
            ProjectCommandLister => {
                let name = self
                    .project_commands()
                    .filter(|name| name.contains(&q.input))
                    .nth(q.selected)
                    .map(str::to_owned);
                return self
                    .project_command(name.ok_or_else(|| io::Error::other("No matching command"))?);
            }
            Exit5ed => self.quit = q.input.eq_ignore_ascii_case("yes"),
            MultiPasteInteractiveQuick => self.answer_multi_paste_count(&q.input),
            CommandLister => {
                if let Some(entry) = q.matches().nth(q.selected) {
                    return self.run(entry.id);
                }
                self.message = "No matching command".into();
            }
            SetFaceSize | SetFaceSizeThisBuffer => {
                let size = q
                    .input
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (6..=128).contains(n))
                    .ok_or_else(|| io::Error::other("Enter a font size from 6 to 128"))?;
                self.resize_face(q.target, size, q.cmd == SetFaceSizeThisBuffer)
            }
            SaveToQuery if f.readonly => return Err(io::Error::other("Read-only buffer")),
            RenameFileQuery | SaveToQuery => {
                self.save_as(q.target, &q.input, q.cmd == RenameFileQuery)?
            }
            MakeDirectoryQuery => {
                if !q.input.is_empty() {
                    std::fs::create_dir(self.build.directory.join(&q.input))?;
                }
            }
            InteractiveSwitchBuffer | InteractiveKillBuffer => {
                let &(id, _) = self
                    .buffer_choices(&q)
                    .get(q.selected)
                    .ok_or_else(|| io::Error::other("No matching buffer"))?;
                if q.cmd == InteractiveKillBuffer {
                    self.kill(id, false)?
                } else {
                    self.show(p, id)
                }
            }
            GotoLine => {
                let n = q.input.parse::<usize>().map_err(io::Error::other)?;
                f.views[p].cursor = f.doc.buffer.start(n.saturating_sub(1))
            }
            Search | ReverseSearch => {
                let b = &f.doc.buffer;
                let reverse = q.cmd == ReverseSearch;
                let found = b
                    .find(q.input.as_bytes(), f.views[p].cursor, reverse)
                    .or_else(|| {
                        b.find(
                            q.input.as_bytes(),
                            if reverse { b.len() } else { 0 },
                            reverse,
                        )
                    });
                if let Some(i) = found {
                    f.views[p].cursor = i
                } else {
                    self.message = "No match".into()
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    pub fn run(&mut self, cmd: Command) -> io::Result<()> {
        let result = self.execute(cmd);
        if self.notepad
            && self.prompt.is_none()
            && !matches!(
                cmd,
                KeyboardMacroReplay
                    | SelectAll
                    | SelectPrevScopeAbsolute
                    | SelectPrevTopMostScope
                    | SelectNextScopeAbsolute
                    | SelectNextScopeAfterCurrent
                    | SelectSurroundingScope
                    | SelectSurroundingScopeMaximal
                    | SnippetLister
            )
        {
            self.snap_mark()
        }
        result
    }
    fn snap_mark(&mut self) {
        self.files[self.panes[self.active].file].views[self.active].mark = None
    }
    fn execute(&mut self, cmd: Command) -> io::Result<()> {
        match cmd {
            ThemeLister
            | ClearAllThemes
            | LoadThemesDefaultFolder
            | LoadThemesHotDirectory
            | LoadThemeCurrentBuffer => return self.theme_action(cmd),
            SetModeToNotepadLike | SetModeToOriginal => {
                self.notepad = cmd == SetModeToNotepadLike;
                for file in self.files.iter_mut() {
                    for v in &mut file.views {
                        v.mark = None
                    }
                }
                return Ok(());
            }
            ToggleFullscreen => {
                self.toggle_fullscreen = !self.toggle_fullscreen;
                return Ok(());
            }
            AllowMouse | SuppressMouse | ToggleMouse => {
                self.mouse_enabled =
                    cmd == AllowMouse || (cmd == ToggleMouse && !self.mouse_enabled);
                return Ok(());
            }
            KeyboardMacroStartRecording | KeyboardMacroFinishRecording | KeyboardMacroReplay => {
                self.macro_command(cmd);
                return Ok(());
            }
            GitOpen => {
                self.open_git();
                return Ok(());
            }
            AgentOpen1 => return self.open_agent(0),
            AgentOpen2 => return self.open_agent(1),
            AgentOpen3 => return self.open_agent(2),
            AgentOpen4 => return self.open_agent(3),
            AgentOpen => {
                self.ask(cmd);
                return Ok(());
            }
            AgentClose | AgentScrollPageUp | AgentScrollPageDown | AgentFollowToggle
            | AgentCopyScreen | AgentPaste => return self.agent_command(cmd),
            KillBuffer if self.agent_focused() => return self.agent_command(cmd),
            _ if self.agent_focused()
                && !matches!(
                    cmd,
                    Exit5ed
                        | ChangeActivePanel
                        | ClosePanel
                        | SwapPanels
                        | ChangeActivePanelBackwards
                        | CommandLister
                        | ProjectCommandLister
                        | OpenInOther
                        | InteractiveSwitchBuffer
                        | QuickSwapBuffer
                        | BuildInBuildPanel
                        | GitOpen
                ) =>
            {
                return Err(io::Error::other("Switch to an editor pane first"));
            }
            ClearClipboard
            | BeginClipboardCollectionMode
            | Paste
            | PasteAndIndent
            | PasteNext
            | PasteNextAndIndent
            | MultiPaste
            | MultiPasteInteractive
            | MultiPasteInteractiveQuick => return self.clipboard_command(cmd),
            _ => (),
        }
        let p = self.active;
        self.panes[p].scrolled = false;
        let id = self.panes[p].file;
        let f = &mut self.files[id];
        let view = f.views[p];
        let pos = view.cursor;
        let b = &mut f.doc.buffer;
        let row = b.row(pos);
        let line = b.line(row);
        match cmd {
            ViewJumpListWithLister
            | ListAllLocations
            | ListAllLocationsCaseInsensitive
            | ListAllSubstringLocations
            | ListAllSubstringLocationsCaseInsensitive
            | ListAllLocationsOfTypeDefinition => self.ask(cmd),
            ListAllLocationsOfIdentifier
            | ListAllLocationsOfIdentifierCaseInsensitive
            | ListAllLocationsOfSelection
            | ListAllLocationsOfSelectionCaseInsensitive
            | ListAllLocationsOfTypeDefinitionOfIdentifier
            | ListAllFunctionsAllBuffers
            | ListAllFunctionsAllBuffersLister
            | ListAllFunctionsCurrentBuffer
            | ListAllFunctionsCurrentBufferLister
            | JumpToDefinition => self.collect_locations(cmd, None)?,
            GotoJumpAtCursor | GotoJumpAtCursorSamePanel => {
                self.jump_at_cursor(cmd == GotoJumpAtCursorSamePanel)?
            }
            IfReadOnlyGotoPosition | IfReadOnlyGotoPositionSamePanel if f.readonly => {
                self.jump_at_cursor(cmd == IfReadOnlyGotoPositionSamePanel)?
            }
            JumpToDefinitionAtCursor | JumpToLastPoint => self.jump(cmd == JumpToLastPoint),
            Exit5ed => self.close(),
            BasicChangeActivePanel | ChangeActivePanel | ChangeActivePanelBackwards => {
                self.active = self.neighbor(cmd == ChangeActivePanelBackwards)
            }
            SwapPanels => self.swap_panels(),
            ClosePanel => self.close_panel(),
            OpenPanelHsplit | OpenPanelVsplit => self.split(cmd == OpenPanelVsplit)?,
            ShowScrollbar | HideScrollbar => self.panes[p].show_scrollbar = cmd == ShowScrollbar,
            ToggleFpsMeter => self.fps = self.fps.is_none().then(draw::Meter::new),
            ToggleFilebar | HideFilebar | ShowFilebar => {
                self.panes[p].hide_bar =
                    cmd == HideFilebar || (cmd == ToggleFilebar && !self.panes[p].hide_bar)
            }
            ViewBufferOtherPanel => {
                let other = self.other()?;
                self.files[id].views[other] = view;
                self.show(other, id)
            }
            SetFaceSize | SetFaceSizeThisBuffer => self.ask(cmd),
            IncreaseFaceSize => self.zoom(1),
            DecreaseFaceSize => self.zoom(-1),
            ToggleLineNumbers => self.numbers = !self.numbers,
            ToggleShowWhitespace => f.whitespace = !f.whitespace,
            ToggleHighlightLineAtCursor => self.highlight_line = !self.highlight_line,
            ToggleHighlightEnclosingScopes => self.highlight_scopes = !self.highlight_scopes,
            ToggleParenMatchingHelper => self.highlight_parens = !self.highlight_parens,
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
                self.message = self.build.directory.display().to_string();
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
            | Search
            | ReverseSearch
            | GotoLine
            | SaveToQuery => self.ask(cmd),
            QueryReplace
            | QueryReplaceIdentifier
            | QueryReplaceSelection
            | ReplaceInRange
            | ReplaceInBuffer
            | ReplaceInAllBuffers => self.start_replace(cmd)?,
            SearchIdentifier | ReverseSearchIdentifier => {
                let range = f.identifier(p);
                let b = &f.doc.buffer;
                let needle = b.slice(range.clone());
                let rev = cmd == ReverseSearchIdentifier;
                let start = if rev { range.start } else { range.end };
                if let Some(at) = b
                    .find(&needle, start, rev)
                    .or_else(|| b.find(&needle, if rev { b.len() } else { 0 }, rev))
                {
                    f.views[p].cursor = at;
                } else {
                    self.message = "No match".into()
                }
            }
            Save if !f.readonly => {
                if f.doc.path().is_none() {
                    self.ask(SaveToQuery)
                } else {
                    self.indent_before_save(id);
                    self.files[id].save()?;
                    self.message = "Saved".into()
                }
            }
            SaveAllDirtyBuffers => self.save_all()?,
            LoadProject => self.load_project(&self.build.directory.clone())?,
            ProjectReprint => self.reprint_project()?,
            ProjectGoToRootDirectory => {
                if let Some(project) = &self.build.project {
                    self.build.directory = project.root.clone();
                    self.message = self.build.directory.display().to_string()
                }
            }
            ExecuteAnyCli => {
                self.build.shell_out = None;
                self.ask(ExecuteAnyCli)
            }
            ExecutePreviousCli => {
                if let Some(spec) = self.build.previous_shell.clone() {
                    self.start(spec)?
                }
            }
            ProjectCommandLister => self.ask(ProjectCommandLister),
            BuildInBuildPanel | BuildSearch => self.automatic_build(cmd == BuildInBuildPanel)?,
            CloseBuildPanel => self.build.visible = false,
            ChangeToBuildPanel => {
                if let Some(id) = self.build.output {
                    self.show(self.active, id);
                    self.build.visible = false
                }
            }
            GotoNextJump
            | GotoNextJumpNoSkips
            | GotoPrevJump
            | GotoPrevJumpNoSkips
            | GotoFirstJump
            | GotoFirstJumpSamePanelSticky => self.next_jump(cmd)?,
            ProjectCommandF1 => self.project_key("F1")?,
            ProjectCommandF2 => self.project_key("F2")?,
            ProjectCommandF3 => self.project_key("F3")?,
            ProjectCommandF4 => self.project_key("F4")?,
            ProjectCommandF5 => self.project_key("F5")?,
            ProjectCommandF6 => self.project_key("F6")?,
            ProjectCommandF7 => self.project_key("F7")?,
            ProjectCommandF8 => self.project_key("F8")?,
            ProjectCommandF9 => self.project_key("F9")?,
            ProjectCommandF10 => self.project_key("F10")?,
            ProjectCommandF11 => self.project_key("F11")?,
            ProjectCommandF12 => self.project_key("F12")?,
            ProjectCommandF13 => self.project_key("F13")?,
            ProjectCommandF14 => self.project_key("F14")?,
            ProjectCommandF15 => self.project_key("F15")?,
            ProjectCommandF16 => self.project_key("F16")?,
            Reopen | ReloadFromDisk => {
                f.doc.reload(true, &mut f.views)?;
            }
            MoveLeft => f.views[p].cursor = b.prev(pos),
            MoveRight => f.views[p].cursor = b.next(pos),
            MoveUp | MoveDown | MoveUp10 | MoveDown10 | MoveDownTextual | PageUp | PageDown => {
                let n = if matches!(cmd, PageUp | PageDown) {
                    self.rows.max(1)
                } else if matches!(cmd, MoveUp10 | MoveDown10) {
                    10
                } else {
                    1
                };
                let up = matches!(cmd, MoveUp | MoveUp10 | PageUp);
                let cols = self.panes[p].cols;
                let wrapping = f.wraps(self.wrap_code, self.wrap_output) && cols > 0;
                let to = if wrapping || f.indents.is_some() {
                    let shape = f.shape(wrapping, cols, self.tab, self.regular_indent);
                    let (_, _, col) = shape.locate(pos);
                    shape.vertical(pos, n, !up, col)
                } else {
                    let b = &f.doc.buffer;
                    let to = if up {
                        row.saturating_sub(n)
                    } else {
                        (row + n).min(b.line_count() - 1)
                    };
                    position(b, to, column(b, line.start, pos, self.tab), self.tab)
                };
                f.views[p].cursor = to;
            }
            GotoBeginningOfFile => f.views[p].cursor = 0,
            GotoEndOfFile => f.views[p].cursor = b.len(),
            SeekBeginningOfLine | SeekBeginningOfTextualLine => f.views[p].cursor = line.start,
            SeekEndOfLine | SeekEndOfTextualLine => f.views[p].cursor = line.end,
            MoveLeftAlphaNumericBoundary
            | MoveRightAlphaNumericBoundary
            | MoveLeftAlphaNumericOrCamelBoundary
            | MoveRightAlphaNumericOrCamelBoundary
            | MoveLeftWhitespaceBoundary
            | MoveRightWhitespaceBoundary
            | MoveLeftTokenBoundary
            | MoveRightTokenBoundary
            | MoveLeftWhitespaceOrTokenBoundary
            | MoveRightWhitespaceOrTokenBoundary => f.views[p].cursor = f.seek(cmd, pos),
            MoveUpToBlankLine
            | MoveUpToBlankLineEnd
            | MoveUpToBlankLineSkipWhitespace
            | MoveDownToBlankLine
            | MoveDownToBlankLineEnd
            | MoveDownToBlankLineSkipWhitespace => f.seek_blank(p, cmd),
            CenterView => {
                let shape = self.shape(p);
                let (line, sub, _) = shape.locate(pos);
                let top = shape.backward(line, sub, self.rows / 2);
                (self.panes[p].top, self.panes[p].sub) = top;
                self.panes[p].scrolled = true
            }
            ToggleLineWrap => {
                let wrapping = f.wraps(self.wrap_code, self.wrap_output);
                f.wrap = Some(!wrapping);
                self.panes[p].left = 0;
                self.message = if wrapping {
                    "Line wrap off"
                } else {
                    "Line wrap on"
                }
                .into()
            }
            ToggleVirtualWhitespace => {
                self.virtual_whitespace = !self.virtual_whitespace;
                self.refresh_indents();
                self.message = if self.virtual_whitespace {
                    "Virtual whitespace on"
                } else {
                    "Virtual whitespace off"
                }
                .into()
            }
            LeftAdjustView => {
                self.panes[p].left = column(b, line.start, pos, self.tab).saturating_sub(1)
            }
            SelectAll => {
                f.views[p] = View {
                    mark: Some(0),
                    cursor: b.len(),
                }
            }
            SetMark => f.views[p].mark = Some(pos),
            CursorMarkSwap => {
                if let Some(mark) = view.mark {
                    f.views[p] = View {
                        cursor: mark,
                        mark: Some(pos),
                    }
                }
            }
            ClipboardRecordClip => (),
            Copy => {
                if let Some(range) = view.selection() {
                    self.clipboard.record(b.slice(range).into_owned(), true)
                }
            }
            SelectSurroundingScope
            | SelectSurroundingScopeMaximal
            | SelectNextScopeAbsolute
            | SelectNextScopeAfterCurrent
            | SelectPrevScopeAbsolute
            | SelectPrevTopMostScope => f.scope(p, cmd),
            _ if f.readonly => self.message = "Read-only buffer".into(),
            SetEolModeFromContents | SetEolModeToLf | SetEolModeToCrlf | SetEolModeToBinary => {
                let mode = match cmd {
                    SetEolModeToLf => Endings::Lf,
                    SetEolModeToCrlf => Endings::Crlf,
                    SetEolModeToBinary => Endings::Binary,
                    _ => b.detect_endings(),
                };
                f.endings = Some(mode);
                self.message = match mode {
                    Endings::Lf => "Convert to LF on save",
                    Endings::Crlf => "Convert to CRLF on save",
                    Endings::Binary => "Binary mode, keep original line endings",
                }
                .into();
            }
            DeleteCurrentScope => f.scope(p, cmd),
            AutoIndentLineAtCursor | AutoIndentRange | AutoIndentWholeFile => {
                f.indent(p, cmd, &self.build.settings, self.tab)
            }
            WordComplete | WordCompleteDropDown => self.complete(cmd == WordCompleteDropDown),
            SnippetLister => self.ask(cmd),
            IfReadOnlyGotoPosition | IfReadOnlyGotoPositionSamePanel => self.newline(),
            Undo => {
                b.undo(&mut f.views);
            }
            Redo => {
                b.redo(&mut f.views);
            }
            BackspaceChar | DeleteChar => {
                let range = if self.notepad
                    && let Some(selected) = view.selection().filter(|s| !s.is_empty())
                {
                    selected
                } else if cmd == BackspaceChar {
                    b.prev(pos)..pos
                } else {
                    pos..b.next(pos)
                };
                f.change(p, range, b"")
            }
            DeleteLine
            | DuplicateLine
            | MoveLineUp
            | MoveLineDown
            | CommentLine
            | CommentLineToggle
            | UncommentLine
            | CleanAllLines
            | CleanTrailingWhitespace => f.line_edit(p, cmd),
            WriteSpace
            | WriteUnderscore
            | WriteZeroStruct
            | WriteNote
            | WriteTodo
            | WriteHack
            | WriteBlock
            | If0Off
            | PlaceInScope
            | OpenLongBraces
            | OpenLongBracesSemicolon
            | OpenLongBracesBreak => f.write_code(p, cmd, &self.build.settings),
            DeleteAlphaNumericBoundary
            | BackspaceAlphaNumericBoundary
            | SnipeBackwardWhitespaceOrTokenBoundary
            | SnipeForwardWhitespaceOrTokenBoundary => {
                let to = f.seek(cmd, pos);
                let range = match cmd {
                    SnipeBackwardWhitespaceOrTokenBoundary => {
                        to..pos.min(f.seek(SnipeForwardWhitespaceOrTokenBoundary, to))
                    }
                    SnipeForwardWhitespaceOrTokenBoundary => {
                        pos.max(f.seek(SnipeBackwardWhitespaceOrTokenBoundary, to))..to
                    }
                    _ => to.min(pos)..to.max(pos),
                };
                if !range.is_empty() {
                    f.change(p, range, b"")
                }
            }
            ToUppercase | ToLowercase => {
                if let Some(range) = view.selection() {
                    let mut text = b.slice(range.clone()).into_owned();
                    if cmd == ToUppercase {
                        text.make_ascii_uppercase()
                    } else {
                        text.make_ascii_lowercase()
                    }
                    f.change(p, range, &text);
                    f.views[p] = view;
                }
            }
            Cut | DeleteRange => {
                if let Some(range) = view.selection() {
                    if cmd == Cut {
                        self.clipboard
                            .record(b.slice(range.clone()).into_owned(), true)
                    }
                    f.change(p, range, b"")
                }
            }
            _ => self.message = format!("{cmd:?} is not available in the Rust build yet"),
        }
        Ok(())
    }
    pub fn click(&mut self, x: i32, y: i32, cell: i32, height: i32) {
        self.end_drag();
        if !self.mouse_enabled {
            return;
        }
        if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
            g.pointer(x, y, None);
            return;
        }
        if self.prompt.is_some() {
            return;
        }
        if self.grab_divider(x, y) {
            return;
        }
        let Some(i) = self.panel_at(x, y) else { return };
        self.active = i;
        if self.agent_button(x, y, 0, true) || self.agent_focused() || self.grab_scrollbar(x, y) {
            return;
        }
        self.place_cursor(x, y, cell, height);
    }
    fn place_cursor(&mut self, x: i32, y: i32, cell: i32, height: i32) {
        self.replay = None;
        self.agents.activity = None;
        let pane = self.panes[self.active];
        let f = &mut self.files[pane.file];
        let b = &f.doc.buffer;
        let rect = pane.rect.unwrap();
        let (cell, height) = pane.metrics.unwrap_or((cell, height));
        let top = rect.y + pane.inset();
        if y < top || y >= rect.y + rect.h - 28 {
            return;
        }
        let wrapping = f.wraps(self.wrap_code, self.wrap_output) && pane.cols > 0;
        let shape = f.shape(wrapping, pane.cols, self.tab, self.regular_indent);
        let first = (pane.top.min(b.line_count() - 1), pane.sub);
        let (line, sub) = shape.forward(first.0, first.1, ((y - top) / height) as usize);
        let left = rect.x + draw::gutter(self.numbers, b, cell);
        let col = pane.left + ((x - left).max(0) / cell) as usize;
        let rows = shape.rows(line);
        let pos = shape.position_in(&rows[sub.min(rows.len() - 1)], col);
        f.views[self.active].cursor = pos;
        if self.notepad {
            f.views[self.active].mark = None
        }
        self.drag_anchor = Some((self.active, pos))
    }
    pub fn end_drag(&mut self) {
        self.drag_anchor = None;
        self.divider_drag = None;
        self.scroll_drag = None;
        for t in self.agents.sessions_mut() {
            t.select_finish()
        }
    }
    pub fn drag(&mut self, x: i32, y: i32, cell: i32, height: i32) -> bool {
        if self.resize_divider(x, y) || self.drag_scrollbar(y) {
            return true;
        }
        let Some((i, start)) = self.drag_anchor else {
            return false;
        };
        if self.panel_at(x, y) != Some(i) || self.prompt.is_some() || self.active != i {
            return false;
        }
        self.place_cursor(x, y, cell, height);
        self.drag_anchor = Some((i, start));
        let file = &mut self.files[self.panes[i].file];
        file.views[i].mark = Some(start.min(file.doc.buffer.len()));
        true
    }
}
fn column(b: &Buffer, at: usize, end: usize, tab: usize) -> usize {
    advance_column(b, at, end, tab, 0)
}
fn advance_column(b: &Buffer, mut at: usize, end: usize, tab: usize, mut col: usize) -> usize {
    while at < end && at < b.len() {
        col += if b.byte(at) == Some(b'\t') {
            tab - col % tab
        } else {
            1
        };
        at = b.next(at);
    }
    col
}
fn position(b: &Buffer, row: usize, col: usize, tab: usize) -> usize {
    let line = b.line(row);
    let mut at = line.start;
    let mut x = 0;
    while at < line.end && x < col {
        x += if b.byte(at) == Some(b'\t') {
            tab - x % tab
        } else {
            1
        };
        at = b.next(at);
    }
    at
}

#[cfg(test)]
mod tests;
