#![forbid(unsafe_code)]
mod draw;
use Command::*;
use fiveed_config::{Bindings, COMMANDS, Command, Config, SHIFT};
use fiveed_core::{Buffer, Document, Edit, View};
use fiveed_syntax::index::{Index, Snapshot, Worker};
use std::{io, ops::Range, path::Path};

struct File {
    doc: Document,
    views: [View; 2],
    label: String,
    readonly: bool,
    code: bool,
    syntax: Index,
    indexed: Option<u64>,
    pending: bool,
}
impl File {
    fn new(doc: Document, label: &str, readonly: bool) -> Self {
        let mut file = Self {
            doc,
            views: [View::default(); 2],
            label: label.to_string(),
            readonly,
            code: false,
            syntax: Index::default(),
            indexed: None,
            pending: false,
        };
        file.refresh_name();
        file
    }
    fn refresh_name(&mut self) {
        if let Some(path) = self.doc.path() {
            self.label = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.code = matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("cpp" | "h" | "c" | "hpp" | "cc")
            );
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
    file: usize,
    top: usize,
    left: usize,
}

struct Prompt {
    cmd: Command,
    input: String,
    selected: usize,
}
impl Prompt {
    fn matches(&self) -> impl Iterator<Item = &'static fiveed_config::Entry> + '_ {
        COMMANDS.iter().filter(|c| c.name.contains(&self.input))
    }
}
pub struct Editor {
    files: Vec<File>,
    worker: Worker,
    jumps: Vec<(usize, usize)>,
    extensions: String,
    panes: [Pane; 2],
    active: usize,
    prompt: Option<Prompt>,
    bindings: Bindings,
    theme: Config,
    message: String,
    pub quit: bool,
    numbers: bool,
    hints: bool,
    rows: usize,
    cols: usize,
    tab: usize,
    clipboard: Vec<u8>,
    reload: bool,
}

impl Editor {
    pub fn new(cfg: &Config, bindings: Bindings, theme: Config, log: &str) -> Self {
        let mut messages = Document::scratch();
        messages.buffer = Buffer::new(log.as_bytes().to_vec());
        Self {
            worker: Worker::spawn(),
            jumps: vec![],
            extensions: cfg
                .string("treat_as_code")
                .unwrap_or(".cpp.c.h.hpp.cc")
                .into(),
            files: vec![
                File::new(Document::scratch(), "*scratch*", false),
                File::new(messages, "*messages*", true),
            ],
            panes: [
                Pane::default(),
                Pane {
                    file: 1,
                    ..Pane::default()
                },
            ],
            active: 0,
            prompt: None,
            bindings,
            theme,
            message: String::new(),
            quit: false,
            numbers: cfg.flag("show_line_number_margins", true),
            hints: cfg.flag("show_key_hints", true),
            rows: 20,
            cols: 40,
            tab: cfg.number("default_tab_width").unwrap_or(4).clamp(1, 64) as usize,
            clipboard: vec![],
            reload: cfg.flag("reload_changed_files", true),
        }
    }
    pub fn open(&mut self, path: &Path, pane: Option<usize>) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        let id = if let Some(i) = self
            .files
            .iter()
            .position(|file| file.doc.path() == Some(&path))
        {
            i
        } else {
            let doc = Document::open(&path)?;
            let mut file = File::new(doc, "", false);
            file.code &= path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| self.extensions.split('.').any(|ext| e == ext));
            self.files.push(file);
            self.files.len() - 1
        };
        if let Some(p) = pane {
            self.show(p, id)
        }
        Ok(())
    }
    fn show(&mut self, pane: usize, file: usize) {
        self.panes[pane] = Pane {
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
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if self.reload {
            for f in &mut self.files {
                if let Ok(true) = f.doc.reload(false, &mut f.views) {
                    changed = true
                }
            }
        }
        for (id, index) in self.worker.ready() {
            let f = &mut self.files[id.file];
            f.pending = false;
            if f.doc.buffer.revision() == id.revision {
                f.indexed = Some(id.revision);
                f.syntax = index;
                changed = true;
            }
        }
        for (file, f) in self.files.iter_mut().enumerate() {
            let revision = f.doc.buffer.revision();
            if f.code && !f.pending && f.indexed != Some(revision) {
                f.pending = self.worker.submit(
                    Snapshot { file, revision },
                    f.doc.buffer.bytes().into_owned(),
                );
                if !f.pending {
                    break;
                }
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
            self.files.iter().enumerate().find_map(|(i, candidate)| {
                if candidate.indexed != Some(candidate.doc.buffer.revision()) {
                    return None;
                }
                candidate
                    .syntax
                    .symbols
                    .iter()
                    .find(|s| s.name == name.as_ref())
                    .map(|s| (i, s.offset))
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
        if self.files.iter().any(|f| f.doc.buffer.is_dirty()) {
            self.ask(Exit5ed)
        } else {
            self.quit = true
        }
    }
    fn ask(&mut self, cmd: Command) {
        self.prompt = Some(Prompt {
            cmd,
            input: String::new(),
            selected: 0,
        })
    }
    fn insert(&mut self, text: &[u8]) {
        let p = self.active;
        let f = &mut self.files[self.panes[p].file];
        if f.readonly {
            return;
        }
        let pos = f.views[p].cursor;
        f.change(p, pos..pos, text);
    }

    pub fn input(&mut self, key: &str, mods: u8, text: Option<&str>) {
        self.message.clear();
        if let Some(mut q) = self.prompt.take() {
            match key {
                "Escape" => return,
                "Return" => {
                    if let Err(e) = self.answer(q) {
                        self.message = e.to_string();
                    }
                    return;
                }
                "Backspace" => {
                    q.input.pop();
                    q.selected = 0
                }
                "Down" => q.selected = (q.selected + 1).min(q.matches().count().saturating_sub(1)),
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
        let map = if self.file().code {
            "keys_code"
        } else {
            "keys_file"
        };
        if let Some(cmd) = self.bindings.resolve(map, key, mods) {
            if let Err(e) = self.run(cmd) {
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
        let first = self.buffer().line(0);
        if self.buffer().byte(first.end) == Some(b'\r') {
            self.insert(b"\r\n")
        } else {
            self.insert(b"\n")
        }
    }

    fn answer(&mut self, q: Prompt) -> io::Result<()> {
        let p = self.active;
        let id = self.panes[p].file;
        let f = &mut self.files[id];
        match q.cmd {
            Exit5ed => self.quit = q.input.eq_ignore_ascii_case("yes"),
            CommandLister => {
                if let Some(entry) = q.matches().nth(q.selected) {
                    return self.run(entry.id);
                }
                self.message = "No matching command".into();
            }
            SaveToQuery => {
                f.doc.save_new(Path::new(&q.input))?;
                f.refresh_name();
            }
            InteractiveOpenOrNew | OpenInOther | InteractiveNew => {
                self.open(
                    Path::new(&q.input),
                    Some(if q.cmd == OpenInOther { 1 - p } else { p }),
                )?;
            }
            InteractiveSwitchBuffer => {
                if let Some(i) = self.files.iter().position(|f| f.label.contains(&q.input)) {
                    self.show(p, i)
                } else {
                    self.message = "No matching buffer".into()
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
        let p = self.active;
        let id = self.panes[p].file;
        let f = &mut self.files[id];
        let view = f.views[p];
        let pos = view.cursor;
        let b = &mut f.doc.buffer;
        let row = b.row(pos);
        let line = b.line(row);
        match cmd {
            JumpToDefinitionAtCursor | JumpToLastPoint => self.jump(cmd == JumpToLastPoint),
            Exit5ed => self.close(),
            ChangeActivePanel | ChangeActivePanelBackwards => self.active = 1 - p,
            SwapPanels => {
                self.panes.swap(0, 1);
                for f in &mut self.files {
                    f.views.swap(0, 1)
                }
                self.active = 1 - p
            }
            ViewBufferOtherPanel => {
                f.views[1 - p] = view;
                self.show(1 - p, id)
            }
            ToggleLineNumbers => self.numbers = !self.numbers,
            InteractiveOpenOrNew
            | InteractiveNew
            | OpenInOther
            | InteractiveSwitchBuffer
            | CommandLister
            | Search
            | ReverseSearch
            | GotoLine
            | SaveToQuery => self.ask(cmd),
            Save if !f.readonly => {
                if f.doc.path().is_none() {
                    self.ask(SaveToQuery)
                } else {
                    f.doc.save()?;
                    self.message = "Saved".into()
                }
            }
            SaveAllDirtyBuffers => {
                for f in &mut self.files {
                    if f.doc.buffer.is_dirty() {
                        f.doc.save()?
                    }
                }
            }
            Reopen | ReloadFromDisk => {
                f.doc.reload(true, &mut f.views)?;
            }
            MoveLeft => f.views[p].cursor = b.prev(pos),
            MoveRight => f.views[p].cursor = b.next(pos),
            MoveUp | MoveDown | PageUp | PageDown => {
                let n = if matches!(cmd, PageUp | PageDown) {
                    self.rows.max(1)
                } else {
                    1
                };
                let to = if matches!(cmd, MoveUp | PageUp) {
                    row.saturating_sub(n)
                } else {
                    (row + n).min(b.line_count() - 1)
                };
                let col = column(b, line.start, pos, self.tab);
                f.views[p].cursor = position(b, to, col, self.tab);
            }
            GotoBeginningOfFile => f.views[p].cursor = 0,
            GotoEndOfFile => f.views[p].cursor = b.len(),
            SeekBeginningOfLine => f.views[p].cursor = line.start,
            SeekEndOfLine => f.views[p].cursor = line.end,
            SetMark => f.views[p].mark = Some(pos),
            CursorMarkSwap => {
                if let Some(mark) = view.mark {
                    f.views[p] = View {
                        cursor: mark,
                        mark: Some(pos),
                    }
                }
            }
            Copy => {
                if let Some(range) = view.selection() {
                    self.clipboard = b.slice(range).into_owned()
                }
            }
            _ if f.readonly => self.message = "Read-only buffer".into(),
            IfReadOnlyGotoPosition | IfReadOnlyGotoPositionSamePanel => self.newline(),
            Undo => {
                b.undo(&mut f.views);
            }
            Redo => {
                b.redo(&mut f.views);
            }
            BackspaceChar | DeleteChar => {
                let range = if cmd == BackspaceChar {
                    b.prev(pos)..pos
                } else {
                    pos..b.next(pos)
                };
                f.change(p, range, b"")
            }
            DeleteLine => {
                let end = b.start(row + 1);
                f.change(p, line.start..end, b"")
            }
            DuplicateLine => {
                let end = b.start(row + 1);
                let mut data = b.slice(line.start..end).into_owned();
                if end == line.end {
                    data.insert(0, b'\n');
                }
                f.change(p, end..end, &data);
            }
            Cut | DeleteRange => {
                if let Some(range) = view.selection() {
                    if cmd == Cut {
                        self.clipboard = b.slice(range.clone()).into_owned()
                    }
                    f.change(p, range, b"")
                }
            }
            PasteAndIndent => f.change(p, pos..pos, &self.clipboard),
            _ => self.message = format!("{cmd:?} is not available in the Rust build yet"),
        }
        Ok(())
    }
    pub fn click(&mut self, x: i32, y: i32, width: i32, cell: i32, height: i32) {
        if self.prompt.is_some() {
            return;
        }
        self.active = usize::from(x >= width / 2);
        let pane = self.panes[self.active];
        let f = &mut self.files[pane.file];
        let b = &f.doc.buffer;
        if y < draw::CONTENT_Y {
            return;
        }
        let row = (pane.top + ((y - draw::CONTENT_Y) / height) as usize).min(b.line_count() - 1);
        let left = self.active as i32 * (width / 2) + draw::gutter(self.numbers, b, cell);
        let col = pane.left + ((x - left).max(0) / cell) as usize;
        f.views[self.active].cursor = position(b, row, col, self.tab)
    }
}
fn column(b: &Buffer, mut at: usize, end: usize, tab: usize) -> usize {
    let mut col = 0;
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
