//! Keyboard and pointer state for the Git panel. Only the worker touches Git.
mod draw;
use super::Editor;
use fiveed_config::{ALT, CONTROL, SHIFT};
use fiveed_git::{Action, Item, Preview, Snapshot, Task, refresh};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

const TITLES: [&str; 5] = ["Status", "Files", "Branches", "Commits", "Stash"];
enum Question {
    Filter,
    Commit,
    Stash,
    Branch(OsString),
    Rename(OsString),
    Confirm(String, Action),
}
struct Prompt {
    kind: Question,
    text: String,
    description: String,
    multiline: bool,
}
impl Prompt {
    fn new(kind: Question) -> Self {
        Self {
            kind,
            text: String::new(),
            description: String::new(),
            multiline: false,
        }
    }
    fn submit(&self) -> Option<Action> {
        Some(match &self.kind {
            Question::Filter => return None,
            Question::Commit => Action::Commit(if self.description.is_empty() {
                self.text.clone()
            } else {
                format!("{}\n\n{}", self.text, self.description)
            }),
            Question::Stash => Action::Stash(self.text.clone()),
            Question::Branch(base) => Action::CreateBranch(self.text.clone(), base.clone()),
            Question::Rename(old) => Action::Rename(old.clone(), self.text.clone()),
            Question::Confirm(_, a) => a.clone(),
        })
    }
}
#[derive(Default)]
struct Stage {
    staged: bool,
    line: usize,
    anchor: Option<usize>,
    whole: bool,
    hunks: Vec<usize>,
    changes: Vec<usize>,
}
impl Stage {
    fn new(p: &Preview, staged: bool) -> Option<Self> {
        let mut s = Self {
            staged,
            ..Default::default()
        };
        for (i, line) in p.patch(staged).split(|&c| c == b'\n').enumerate() {
            if line.starts_with(b"@@ ") {
                s.hunks.push(i)
            } else if !s.hunks.is_empty() && matches!(line.first(), Some(b'+' | b'-')) {
                s.changes.push(i)
            }
        }
        s.line = *s.changes.first()?;
        Some(s)
    }
    fn index(&self) -> usize {
        self.hunks
            .partition_point(|&i| i <= self.line)
            .saturating_sub(1)
    }
    fn selection(&self) -> std::ops::RangeInclusive<usize> {
        if self.whole {
            let n = self.index();
            return self.hunks[n]..=self.hunks.get(n + 1).map_or(usize::MAX, |v| v - 1);
        }
        let a = self.anchor.unwrap_or(self.line);
        a.min(self.line)..=a.max(self.line)
    }
    fn step(&mut self, delta: isize, hunk: bool) {
        if hunk || self.whole {
            let i = self
                .index()
                .saturating_add_signed(delta)
                .min(self.hunks.len() - 1);
            self.line = self.changes[self
                .changes
                .partition_point(|&l| l < self.hunks[i])
                .min(self.changes.len() - 1)]
        } else {
            let i = self.changes.partition_point(|&l| l < self.line);
            self.line = self.changes[i.saturating_add_signed(delta).min(self.changes.len() - 1)]
        }
    }
}
#[derive(Default)]
struct List {
    cursor: usize,
    filter: String,
    rows: Vec<usize>,
}
pub(super) struct Panel {
    dir: PathBuf,
    count: usize,
    width: i32,
    state: Option<Arc<Snapshot>>,
    reading: Option<Task<Snapshot>>,
    loading: Option<Task<Preview>>,
    writing: Option<Task<String>>,
    lists: [List; 5],
    tab: usize,
    preview: Preview,
    lines: Vec<String>,
    scroll: usize,
    stage: Option<Stage>,
    prompt: Option<Prompt>,
    log: String,
    help: bool,
    pub(super) focus: bool,
    geometry: draw::Geometry,
}
impl Panel {
    fn new(dir: PathBuf, count: usize, width: i32) -> Self {
        Self {
            reading: Some(refresh(&dir, count)),
            dir,
            count,
            width,
            state: None,
            loading: None,
            writing: None,
            lists: Default::default(),
            tab: 1,
            preview: Preview::default(),
            lines: vec![],
            scroll: 0,
            stage: None,
            prompt: None,
            log: String::new(),
            help: false,
            focus: true,
            geometry: Default::default(),
        }
    }
    fn reindex(&mut self) {
        if let Some(state) = &self.state {
            for (list, rows) in self.lists.iter_mut().zip(&state.lists) {
                let filter = list.filter.to_lowercase();
                list.rows = rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| filter.is_empty() || r.label.to_lowercase().contains(&filter))
                    .map(|(i, _)| i)
                    .collect();
                list.cursor = list.cursor.min(list.rows.len().saturating_sub(1));
            }
        }
        self.select();
    }
    fn item(&self) -> Option<&Item> {
        let list = &self.lists[self.tab];
        Some(&self.state.as_ref()?.lists[self.tab][*list.rows.get(list.cursor)?].item)
    }
    fn select(&mut self) {
        self.help = false;
        self.stage = None;
        self.scroll = 0;
        self.preview = Preview::default();
        self.lines.clear();
        self.loading = self
            .state
            .as_ref()
            .zip(self.item())
            .map(|(s, i)| s.preview(i.clone()))
    }
    fn update_lines(&mut self) {
        self.lines.clear();
        self.scroll = 0;
        for staged in [false, true] {
            if self.stage.as_ref().is_some_and(|s| s.staged != staged) {
                continue;
            }
            let data = self.preview.patch(staged);
            if data.is_empty() {
                continue;
            }
            if staged && self.stage.is_none() {
                self.lines.push("STAGED".into())
            }
            self.lines.extend(
                String::from_utf8_lossy(data)
                    .lines()
                    .map(|s| s.replace('\t', "    ")),
            )
        }
    }
    fn reload(&mut self) {
        self.loading = None;
        self.stage = None;
        self.reading = Some(refresh(&self.dir, self.count));
    }
    fn apply(&mut self, action: Action) {
        if let Some(state) = &self.state {
            self.writing = Some(state.execute(action));
            self.loading = None;
        }
    }
    fn poll(&mut self) -> bool {
        if let Some(result) = self.writing.as_ref().and_then(Task::poll) {
            self.writing = None;
            match result {
                Ok(log) => {
                    self.log = log;
                    self.prompt = None;
                }
                Err(e) => self.log = e.to_string(),
            }
            self.reload();
            return true;
        }
        if let Some(result) = self.reading.as_ref().and_then(Task::poll) {
            self.reading = None;
            match result {
                Ok(state) => {
                    self.dir = state.root.clone();
                    self.state = Some(Arc::new(state));
                    self.reindex()
                }
                Err(e) => {
                    self.log = e.to_string();
                    self.state = None;
                    self.lists = Default::default();
                    self.select()
                }
            }
            return true;
        }
        if let Some(result) = self.loading.as_ref().and_then(Task::poll) {
            self.loading = None;
            match result {
                Ok(p) => {
                    self.preview = p;
                    self.update_lines()
                }
                Err(e) => self.log = e.to_string(),
            }
            return true;
        }
        false
    }
    fn answer(&mut self, key: &str, mods: u8, text: Option<&str>, clip: &[u8]) {
        let mut q = self.prompt.take().unwrap();
        if key == "Escape" {
            return;
        }
        if matches!(q.kind, Question::Confirm(..)) {
            if key == "Y" && mods & !SHIFT == 0 {
                self.apply(q.submit().unwrap())
            }
            return;
        }
        if key == "Return" && (!q.multiline || mods & CONTROL != 0) {
            if let Some(action) = q.submit() {
                self.apply(action);
                self.prompt = Some(q);
            } else {
                let list = &mut self.lists[self.tab];
                list.filter = q.text;
                list.cursor = 0;
                self.reindex()
            }
            return;
        }
        let field = if q.multiline {
            &mut q.description
        } else {
            &mut q.text
        };
        match key {
            "Tab" if matches!(q.kind, Question::Commit) => q.multiline = !q.multiline,
            "Backspace" => {
                field.pop();
            }
            "Return" => field.push('\n'),
            "V" if mods == CONTROL => {
                let paste = String::from_utf8_lossy(clip);
                field.push_str(if q.multiline {
                    &paste
                } else {
                    paste.lines().next().unwrap_or("")
                })
            }
            _ if mods & !SHIFT == 0 => field.push_str(text.unwrap_or("")),
            _ => (),
        }
        self.prompt = Some(q)
    }
    fn stage_key(&mut self, key: &str) {
        let stage = self.stage.as_mut().unwrap();
        match key {
            "Escape" | "Return" | "Q" => {
                self.stage = None;
                self.update_lines()
            }
            "Tab" => {
                if let Some(other) = Stage::new(&self.preview, !stage.staged) {
                    self.stage = Some(other);
                    self.update_lines()
                } else {
                    self.log = "No changes on the other side".into()
                }
            }
            "A" => {
                stage.whole = !stage.whole;
                stage.anchor = None
            }
            "V" if !stage.whole => stage.anchor = stage.anchor.is_none().then_some(stage.line),
            "J" | "Down" | "RightBracket" => stage.step(1, key == "RightBracket"),
            "K" | "Up" | "LeftBracket" => stage.step(-1, key == "LeftBracket"),
            "Space" | " " => {
                let patch = if stage.whole {
                    self.preview.hunk(stage.staged, stage.index())
                } else {
                    self.preview.lines(stage.staged, stage.selection())
                };
                if let Some(action) = patch {
                    self.apply(action)
                } else {
                    self.log = "Use Space in the file list to stage a whole file".into()
                }
            }
            _ => (),
        }
    }
    fn ask(&mut self, q: Question) {
        self.prompt = Some(Prompt::new(q))
    }
    fn confirm(&mut self, verb: &str, a: Action) {
        let list = &self.lists[self.tab];
        let label = self
            .state
            .as_ref()
            .and_then(|s| Some(&s.lists[self.tab][*list.rows.get(list.cursor)?].label));
        self.ask(Question::Confirm(
            format!("{verb} {}?", label.map_or("", String::as_str)),
            a,
        ))
    }
    fn move_by(&mut self, delta: isize) {
        let list = &mut self.lists[self.tab];
        list.cursor = list
            .cursor
            .saturating_add_signed(delta)
            .min(list.rows.len().saturating_sub(1));
        self.select()
    }

    fn input(&mut self, key: &str, mods: u8, text: Option<&str>, clip: &[u8]) -> Option<PathBuf> {
        if self.writing.is_some() || self.reading.is_some() {
            return None;
        }
        if self.prompt.is_some() {
            self.answer(key, mods, text, clip);
            return None;
        }
        if self.stage.is_some() {
            self.stage_key(key);
            return None;
        }
        let shift = mods & SHIFT != 0;
        let item = self.item().cloned();
        match (key, self.tab, item) {
            ("R", _, _) if mods == CONTROL => self.reload(),
            _ if mods & !SHIFT != 0 => (),
            ("?", _, _) => self.help = !self.help,
            ("Escape", _, _) if self.help => self.help = false,
            ("Escape", _, _) => {
                self.lists[self.tab].filter.clear();
                self.reindex()
            }
            ("ForwardSlash", _, _) => self.ask(Question::Filter),
            ("J" | "Down", _, _) => self.move_by(1),
            ("K" | "Up", _, _) => self.move_by(-1),
            ("Home" | "<", _, _) => self.move_by(isize::MIN),
            ("End" | ">", _, _) => self.move_by(isize::MAX),
            ("PageDown", _, _) => {
                self.scroll = (self.scroll + 15).min(self.lines.len().saturating_sub(1))
            }
            ("PageUp", _, _) => self.scroll = self.scroll.saturating_sub(15),
            ("Tab" | "H" | "L" | "Left" | "Right" | "LeftBracket" | "RightBracket", _, _) => {
                let prev = matches!(key, "H" | "Left" | "LeftBracket") || (key == "Tab" && shift);
                self.tab = (self.tab + if prev { 4 } else { 1 }) % 5;
                self.select()
            }
            ("1" | "2" | "3" | "4" | "5", _, _) => {
                self.tab = (key.as_bytes()[0] - b'1') as usize;
                self.select()
            }
            ("R", 2, Some(Item::Branch(b))) if shift => self.ask(Question::Rename(b)),
            ("R", _, _) if shift => self.reload(),
            ("F", t, _) if t != 3 && !shift => self.apply(Action::Fetch),
            ("P", _, _) if shift => self.ask(Question::Confirm(
                "Push to the configured remote?".into(),
                Action::Push,
            )),
            ("P", _, _) => self.apply(Action::Pull),
            _ if shift && key != "A" => (),
            ("Space" | " ", _, Some(Item::File(f))) => self.apply(Action::Toggle(f)),
            ("E", _, Some(Item::File(f))) => return Some(self.dir.join(f.path)),
            ("Return", _, Some(Item::File(f))) => {
                if f.status == *b"??"
                    || f.status.contains(&b'U')
                    || matches!(&f.status, b"AA" | b"DD")
                {
                    self.log = "Resolve conflicts or stage new files from the file list".into()
                } else {
                    self.stage = Stage::new(&self.preview, false)
                        .or_else(|| Stage::new(&self.preview, true));
                    self.update_lines()
                }
            }
            ("C", 1, _) => self.ask(Question::Commit),
            ("S", 1, _) => self.ask(Question::Stash),
            ("A", 1, _) if shift => self.ask(Question::Confirm(
                "Amend the last commit?".into(),
                Action::Amend,
            )),
            ("A", 1, _) if !self.lists[1].filter.is_empty() => {
                self.log = "Clear the filter first".into()
            }
            ("A", 1, _) => self.apply(Action::All),
            ("Space" | " ", _, Some(Item::Branch(b))) => self.apply(Action::Switch(b)),
            ("N", _, Some(Item::Branch(b))) => self.ask(Question::Branch(b)),
            ("N", _, Some(Item::Commit(c))) => self.ask(Question::Branch(c.into())),
            ("D", _, Some(Item::Branch(b))) => self.confirm("Delete branch", Action::Delete(b)),
            ("T", _, Some(Item::Commit(c))) => self.confirm("Revert", Action::Revert(c)),
            ("Space" | " ", _, Some(Item::Stash(s))) => self.apply(Action::ApplyStash(s)),
            ("G", _, Some(Item::Stash(s))) => self.apply(Action::PopStash(s)),
            ("D", _, Some(Item::Stash(s))) => self.confirm("Drop", Action::DropStash(s)),
            _ => self.log = "Press ? for supported keys".into(),
        }
        None
    }
}
impl Editor {
    pub fn poll_git(&mut self) -> bool {
        self.git.as_mut().is_some_and(Panel::poll)
    }
    pub fn git_busy(&self) -> bool {
        self.git
            .as_ref()
            .is_some_and(|g| g.reading.is_some() || g.writing.is_some() || g.loading.is_some())
    }
    pub(super) fn open_git(&mut self) {
        if let Some(g) = &mut self.git {
            g.focus = true;
            return;
        }
        let cfg = &self.build.settings;
        let dir = self
            .file()
            .doc
            .path()
            .and_then(Path::parent)
            .or_else(|| self.build.project.as_ref().map(|p| p.root.as_path()))
            .unwrap_or(&self.build.directory);
        self.git = Some(Panel::new(
            dir.to_owned(),
            cfg.number("git_panel_commit_count").unwrap_or(300) as usize,
            cfg.number("git_panel_width_percent")
                .unwrap_or(85)
                .clamp(30, 95) as i32,
        ));
    }
    pub(super) fn git_input(&mut self, key: &str, mods: u8, text: Option<&str>) -> bool {
        let Some(g) = &mut self.git else { return false };
        if key == "Comma" && mods == CONTROL {
            g.focus = !g.focus;
            if g.focus && g.writing.is_none() && g.prompt.is_none() {
                g.reload()
            }
            return true;
        }
        if !g.focus {
            return false;
        }
        if mods == ALT && matches!(key, "A" | "F4") {
            g.focus = false;
            return false;
        }
        if (mods == ALT && key == "G")
            || (mods == 0 && key == "Q" && g.stage.is_none() && g.prompt.is_none())
        {
            if g.writing.is_none() {
                self.git = None
            } else {
                g.focus = false
            }
            return true;
        }
        if let Some(path) = g.input(key, mods, text, self.clipboard.top()) {
            g.focus = false;
            if let Err(e) = self.open(&path, Some(self.active)) {
                self.message = e.to_string()
            }
        }
        true
    }
    pub fn scroll_git(&mut self, x: i32, y: i32, delta: isize) -> bool {
        if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
            g.pointer(x, y, Some(delta));
            return true;
        }
        false
    }
}
