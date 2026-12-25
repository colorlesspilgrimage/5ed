//! Keyboard and pointer state for the Git panel. Only the worker touches Git.
//! Keys that belong to one list live in the list's module; each module also
//! exports its section of the help text.
mod branches;
mod commits;
mod draw;
mod files;
mod menu;
mod stash;
use super::Editor;
use crate::chrome;
use crate::{clean_limited, clean_lines};
use fiveed_config::{ALT, CONTROL, SHIFT};
use fiveed_git::{
    Action, Item, ListKind, Preview, Snapshot, TABS, Task, ops::OpAction, refresh_graph,
};
use std::{
    collections::VecDeque,
    ffi::OsString,
    ops::{Index, IndexMut},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Command results kept for the command log (C++ GIT_LOG_MAX).
const LOG_MAX: usize = 40;
/// Byte cap on each prompt field (summary/description/filter/path).
const MAX_PROMPT_FIELD: usize = 8192;

/// Append `text` to a prompt field, dropping anything past `MAX_PROMPT_FIELD`
/// bytes and never splitting a UTF-8 character.
fn append_prompt_field(field: &mut String, text: &str) {
    if text.is_empty() || field.len() >= MAX_PROMPT_FIELD {
        return;
    }
    let room = MAX_PROMPT_FIELD - field.len();
    if text.len() <= room {
        field.push_str(text);
        return;
    }
    let mut end = room;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    field.push_str(&text[..end]);
}

/// One finished command in the command log.
struct Entry {
    ok: bool,
    /// The summary, or for an error the command and Git's whole message.
    text: String,
}

/// What a list's key handler did with a key.
pub(super) enum Key {
    /// Not a key of this list; the general keys get it.
    Unhandled,
    Done,
    /// Open this file in the editor and leave the panel.
    Open(PathBuf),
}

/// One answer of a `Question::Choice`: the key to press, its label and the
/// action it runs.
pub(super) struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    pub action: Action,
}

enum Question {
    Filter,
    Commit,
    Stash,
    Branch(OsString),
    Rename(OsString),
    Confirm(String, Action),
    /// Pick one action by its key; Escape cancels.
    Choice(String, Vec<Choice>),
    /// One line of text, turned into an action on Return.
    Text(String, Box<dyn Fn(String) -> Action>),
    /// A summary and description (Tab switches), like a commit message.
    Message(String, Box<dyn Fn(String) -> Action>),
    /// The commands of the list (x): pressing an item's key runs the key.
    Menu(Vec<(&'static str, &'static str)>),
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
    /// The title line the panel draws above the prompt.
    fn title(&self) -> &str {
        match &self.kind {
            Question::Commit => "Commit   /   Tab description    Ctrl+Enter commit",
            Question::Branch(_) => "New branch",
            Question::Rename(_) => "Rename branch",
            Question::Filter => "Filter",
            Question::Stash => "Stash message",
            Question::Confirm(msg, _)
            | Question::Choice(msg, _)
            | Question::Text(msg, _)
            | Question::Message(msg, _) => msg.as_str(),
            Question::Menu(_) => "Commands   /   press a key    Esc close",
        }
    }
    fn message(&self) -> String {
        if self.description.is_empty() {
            self.text.clone()
        } else {
            format!("{}\n\n{}", self.text, self.description)
        }
    }
    fn submit(&self) -> Option<Action> {
        Some(match &self.kind {
            Question::Filter => return None,
            Question::Commit => Action::Commit(self.message()),
            Question::Message(_, f) => f(self.message()),
            Question::Text(_, f) => f(self.text.clone()),
            Question::Choice(..) | Question::Menu(_) => return None,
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
#[derive(Default)]
struct ListBank([List; ListKind::COUNT]);
impl Index<ListKind> for ListBank {
    type Output = List;
    fn index(&self, kind: ListKind) -> &Self::Output {
        &self.0[kind.index()]
    }
}
impl IndexMut<ListKind> for ListBank {
    fn index_mut(&mut self, kind: ListKind) -> &mut Self::Output {
        &mut self.0[kind.index()]
    }
}
pub(super) fn shift_only(mods: u8) -> Option<bool> {
    (mods & !SHIFT == 0).then_some(mods & SHIFT != 0)
}
fn choice(key: &'static str, label: &'static str, action: Action) -> Choice {
    Choice { key, label, action }
}
/// The tab holding the Files list (and its Submodules sibling).
pub(super) fn files_tab() -> usize {
    TABS.iter()
        .position(|lists| lists.contains(&ListKind::Files))
        .unwrap_or(0)
}
#[derive(Default)]
pub(super) struct Panel {
    dir: PathBuf,
    count: usize,
    width: i32,
    state: Option<Arc<Snapshot>>,
    reading: Option<Task<Snapshot>>,
    loading: Option<Task<Preview>>,
    writing: Option<Task<String>>,
    /// The action `writing` runs, for a follow-up question when it fails.
    running: Option<Action>,
    lists: ListBank,
    tab: usize,
    /// Which of `TABS[tab]` each box shows.
    sub: [usize; TABS.len()],
    preview: Preview,
    lines: Vec<String>,
    /// Cached `(adds, dels, hunks)` for `[unstaged, staged]` preview patches,
    /// refreshed only when the preview/lines change.
    diff_stats: [(usize, usize, usize); 2],
    /// Cached `(line index, hunk number, hunk total)` for every `@@` header in
    /// `lines`, refreshed with `lines`.
    hunks: Vec<(usize, usize, usize)>,
    scroll: usize,
    stage: Option<Stage>,
    prompt: Option<Prompt>,
    log: String,
    /// The last `LOG_MAX` command results, oldest first.
    results: VecDeque<Entry>,
    /// The preview pane shows the command log.
    show_log: bool,
    /// Escape asked the running write to stop.
    cancelling: bool,
    /// A write failed: say how to go on if it left an operation stopped.
    stopped: bool,
    help: bool,
    pub(super) focus: bool,
    geometry: draw::Geometry,
    history: commits::History,
}
/// The panel's key-hint row content for its current state.
pub(super) struct GitHints<'a> {
    /// (keycap, label, right side).
    pub keys: Vec<(String, &'static str, bool)>,
    /// The note shown before the keys: the stage word or the prompt title.
    pub note: Option<&'a str>,
    /// The label of the bound Close hint while the prompt is open.
    pub close: Option<&'static str>,
}

/// The panel's normal list hints: key, label, right side.
const LIST_HINTS: &[(&str, &str, bool)] = &[
    ("Tab", "LISTS", false),
    ("/", "FILTER", false),
    ("x", "MENU", false),
    ("L", "LOG", false),
    ("?", "KEYS", true),
    ("q", "CLOSE", true),
];
/// The stage view's hints: key, label, right side.
const STAGE_HINTS: &[(&str, &str, bool)] = &[
    ("Space", "APPLY", false),
    ("a", "HUNK", false),
    ("v", "RANGE", false),
    ("Tab", "SIDE", false),
    ("Esc", "BACK", false),
];

/// One visible diff/log line: spaces for tabs, controls replaced and a
/// readable-length cap.
pub(super) fn preview_line(s: &str) -> String {
    clean_limited(&s.replace('\t', "    "), 4096)
}

impl Panel {
    /// Checked-out branch and how far it is ahead/behind its upstream.
    pub(super) fn branch_state(&self) -> Option<(String, usize, usize)> {
        let state = self.state.as_ref()?;
        let branch = state.refs.branch.as_ref()?;
        Some((
            branch.to_string_lossy().into_owned(),
            state.refs.ahead,
            state.refs.behind,
        ))
    }
    fn new(dir: PathBuf, count: usize, width: i32, graph: bool) -> Self {
        Self {
            reading: Some(refresh_graph(&dir, count, graph)),
            dir,
            count,
            width,
            tab: files_tab(),
            focus: true,
            history: commits::History::new(graph),
            ..Default::default()
        }
    }
    fn reindex(&mut self) {
        if let Some(state) = &self.state {
            for (kind, rows) in state.lists.iter() {
                let list = &mut self.lists[kind];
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
    /// The list a box shows.
    fn list_of(&self, tab: usize) -> ListKind {
        TABS[tab][self.sub[tab]]
    }
    fn list(&self) -> ListKind {
        self.list_of(self.tab)
    }
    fn row(&self) -> Option<&fiveed_git::Row> {
        let kind = self.list();
        let list = &self.lists[kind];
        self.state.as_ref()?.lists[kind].get(*list.rows.get(list.cursor)?)
    }
    /// The panel's key-hint row content for its current state.
    pub(super) fn footer_hints(&self) -> GitHints<'_> {
        if let Some(title) = self.prompt_title() {
            return GitHints {
                keys: vec![],
                note: Some(title),
                close: Some("CLOSE"),
            };
        }
        let (table, note) = match &self.stage {
            Some(s) if s.staged => (STAGE_HINTS, Some("UNSTAGE")),
            Some(_) => (STAGE_HINTS, Some("STAGE")),
            None => (LIST_HINTS, None),
        };
        GitHints {
            keys: table
                .iter()
                .map(|&(key, label, right)| (chrome::keycap(key, 0), label, right))
                .collect(),
            note,
            close: None,
        }
    }
    /// The title line of the open prompt, as the panel draws it.
    fn prompt_title(&self) -> Option<&str> {
        Some(self.prompt.as_ref()?.title())
    }
    /// Whether `path` (absolute) is a file with unresolved conflicts.
    fn is_conflicted(&self, path: &Path) -> bool {
        self.state.as_ref().is_some_and(|s| {
            s.lists[ListKind::Files].iter().any(|r| {
                matches!(&r.item, Item::File(c) if c.conflicted() && self.dir.join(&c.path) == path)
            })
        })
    }
    fn item(&self) -> Option<&Item> {
        Some(&self.row()?.item)
    }
    fn select(&mut self) {
        self.history.drill = None;
        self.help = false;
        self.stage = None;
        self.scroll = 0;
        self.preview = Preview::default();
        self.lines.clear();
        self.refresh_diff_cache();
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
            self.lines
                .extend(String::from_utf8_lossy(data).lines().map(preview_line))
        }
        self.refresh_diff_cache();
    }
    /// Recompute the per-preview diff statistics and hunk numbering once, when
    /// the preview or displayed lines change, so drawing stays O(visible lines).
    fn refresh_diff_cache(&mut self) {
        self.diff_stats = [
            draw::patch_stats(self.preview.patch(false)),
            draw::patch_stats(self.preview.patch(true)),
        ];
        self.hunks = draw::hunk_positions(&self.lines);
    }
    /// One-based `(number, total)` for the hunk header on `lines[index]`.
    fn hunk_at(&self, index: usize) -> Option<(usize, usize)> {
        self.hunks
            .binary_search_by_key(&index, |&(at, _, _)| at)
            .ok()
            .map(|i| {
                let (_, number, total) = self.hunks[i];
                (number, total)
            })
    }
    fn reload(&mut self) {
        self.loading = None;
        self.stage = None;
        self.reading = Some(refresh_graph(&self.dir, self.count, self.history.graph));
    }
    fn apply(&mut self, action: Action) {
        if let Some(state) = &self.state {
            self.running = Some(action.clone());
            self.writing = Some(state.execute(action));
            self.cancelling = false;
            self.loading = None;
        }
    }
    /// Add a result to the command log, dropping the oldest past `LOG_MAX`.
    fn record(&mut self, ok: bool, text: String) {
        if self.results.len() >= LOG_MAX {
            self.results.pop_front();
        }
        let text = clean_lines(&text, 16384);
        self.results.push_back(Entry { ok, text });
    }
    /// Stop the running write if it is a network command (Escape, Ctrl+G).
    fn cancel(&mut self) {
        let Some(task) = &self.writing else { return };
        if self.cancelling {
            return;
        }
        if task.cancel() {
            self.cancelling = true;
        } else {
            let command = task.running().map_or("This command".into(), |r| r.command);
            self.log = format!("{command} changes the repository and cannot be cancelled");
        }
    }
    fn poll(&mut self) -> bool {
        if let Some(result) = self.writing.as_ref().and_then(Task::poll) {
            let command = self.writing.take().and_then(|t| t.running());
            self.cancelling = false;
            match result {
                Ok(log) => {
                    self.record(true, log.clone());
                    self.log = log;
                    self.prompt = None;
                }
                Err(e) => {
                    let cancelled = fiveed_git::is_cancelled(&e);
                    let e = e.to_string();
                    let text = match command {
                        Some(r) => format!("{}: {e}", r.command),
                        None => e.clone(),
                    };
                    self.stopped = true;
                    self.log = if cancelled {
                        text.clone()
                    } else {
                        format!("git failed: {e}")
                    };
                    self.record(false, text);
                    if let Some(action) = self.running.take() {
                        self.failed(action)
                    }
                }
            }
            self.running = None;
            self.reload();
            return true;
        }
        if let Some(result) = self.reading.as_ref().and_then(Task::poll) {
            self.reading = None;
            match result {
                Ok(state) => {
                    if std::mem::take(&mut self.stopped)
                        && let Some(op) = state.in_progress
                    {
                        self.log = format!(
                            "The {} stopped. Fix the conflicts in the files, stage them, then press m",
                            op.name()
                        )
                    }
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
        self.poll_history()
    }
    fn answer(&mut self, key: &str, mods: u8, text: Option<&str>, clip: &[u8]) -> Option<PathBuf> {
        let mut q = self.prompt.take().unwrap();
        if key == "Escape" {
            return None;
        }
        if let Question::Menu(items) = &q.kind {
            let pressed = menu::pressed(key, mods, text);
            if let Some(&(name, _)) = items.iter().find(|(name, _)| *name == pressed) {
                let (key, mods, text) = menu::replay(name);
                return self.input(&key, mods, text.as_deref(), clip);
            }
            if !matches!(pressed.as_str(), "x" | "q") {
                self.prompt = Some(q)
            }
            return None;
        }
        if matches!(q.kind, Question::Confirm(..)) {
            if key == "Y" && mods & !SHIFT == 0 {
                self.apply(q.submit().unwrap())
            }
            return None;
        }
        if let Question::Choice(_, choices) = q.kind {
            let pressed = text.unwrap_or(key);
            if let Some(c) = choices.into_iter().find(|c| c.key == pressed)
                && !self.follow_up(&c.action)
            {
                self.apply(c.action)
            }
            return None;
        }
        if key == "Return" && (!q.multiline || mods & CONTROL != 0) {
            if let Some(action) = q.submit() {
                self.apply(action);
                self.prompt = Some(q);
            } else {
                let kind = self.list();
                let list = &mut self.lists[kind];
                list.filter = q.text;
                list.cursor = 0;
                self.reindex()
            }
            return None;
        }
        let field = if q.multiline {
            &mut q.description
        } else {
            &mut q.text
        };
        match key {
            "Tab" if matches!(q.kind, Question::Commit | Question::Message(..)) => {
                q.multiline = !q.multiline
            }
            "Backspace" => {
                field.pop();
            }
            "Return" => {
                if field.len() < MAX_PROMPT_FIELD {
                    field.push('\n')
                }
            }
            "V" if mods == CONTROL => {
                let paste = String::from_utf8_lossy(clip);
                let paste = if q.multiline {
                    paste.as_ref()
                } else {
                    paste.lines().next().unwrap_or("")
                };
                append_prompt_field(field, paste);
            }
            _ if mods & !SHIFT == 0 => append_prompt_field(field, text.unwrap_or("")),
            _ => (),
        }
        self.prompt = Some(q);
        None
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
        let label = self.row().map_or("", |r| r.label.as_str());
        self.ask(Question::Confirm(format!("{verb} {label}?"), a))
    }
    fn choose(&mut self, title: impl Into<String>, choices: Vec<Choice>) {
        self.ask(Question::Choice(title.into(), choices))
    }
    fn move_by(&mut self, delta: isize) {
        let kind = self.list();
        let list = &mut self.lists[kind];
        list.cursor = list
            .cursor
            .saturating_add_signed(delta)
            .min(list.rows.len().saturating_sub(1));
        self.select()
    }

    fn input(&mut self, key: &str, mods: u8, text: Option<&str>, clip: &[u8]) -> Option<PathBuf> {
        if self.writing.is_some()
            && ((key == "Escape" && mods == 0) || (key == "G" && mods == CONTROL))
        {
            self.cancel();
            return None;
        }
        if self.writing.is_some() || self.reading.is_some() {
            return None;
        }
        if self.prompt.is_some() {
            return self.answer(key, mods, text, clip);
        }
        if self.stage.is_some() {
            self.stage_key(key);
            return None;
        }
        let shift = mods & SHIFT != 0;
        if key == "R" && mods == CONTROL {
            self.reload();
            return None;
        }
        // Any other key leaves the command log; L toggles it.
        let log = std::mem::take(&mut self.show_log);
        let item = self.item().cloned();
        let handled = match self.list() {
            ListKind::Files | ListKind::Submodules => self.files_key(key, mods, item),
            ListKind::Branches | ListKind::Remotes | ListKind::Tags | ListKind::Worktrees => {
                self.branches_key(key, mods, item)
            }
            ListKind::Commits => self.commits_key(key, mods, item),
            ListKind::Stash => self.stash_key(key, mods, item),
            ListKind::Status => Key::Unhandled,
        };
        match handled {
            Key::Done => return None,
            Key::Open(path) => return Some(path),
            Key::Unhandled => (),
        }
        let subs = TABS[self.tab].len();
        match key {
            _ if mods & !SHIFT != 0 => (),
            "?" => self.help = !self.help,
            "L" if shift => {
                self.help = false;
                self.show_log = !log
            }
            "X" if !shift => self.ask(Question::Menu(menu::items(self.list()))),
            "M" if !shift => match self.state.as_ref().and_then(|s| s.in_progress) {
                Some(op) => {
                    let mut choices = vec![
                        choice("c", "continue", Action::Op(OpAction::Continue)),
                        choice("a", "abort", Action::Op(OpAction::Abort)),
                    ];
                    if op.skips() {
                        choices.push(choice("s", "skip", Action::Op(OpAction::Skip)))
                    }
                    self.choose(format!("A {} is in progress.", op.name()), choices)
                }
                None => self.log = "No merge, rebase, cherry-pick or revert is in progress".into(),
            },
            "Escape" if self.help => self.help = false,
            "Escape" => {
                let kind = self.list();
                self.lists[kind].filter.clear();
                self.reindex()
            }
            "ForwardSlash" => self.ask(Question::Filter),
            "J" | "Down" => self.move_by(1),
            "K" | "Up" => self.move_by(-1),
            "Home" | "<" => self.move_by(isize::MIN),
            "End" | ">" => self.move_by(isize::MAX),
            "PageDown" => self.scroll = (self.scroll + 15).min(self.lines.len().saturating_sub(1)),
            "PageUp" => self.scroll = self.scroll.saturating_sub(15),
            "LeftBracket" | "RightBracket" if subs > 1 => {
                let back = key == "LeftBracket";
                let sub = &mut self.sub[self.tab];
                *sub = (*sub + if back { subs - 1 } else { 1 }) % subs;
                self.select()
            }
            "Tab" | "H" | "L" | "Left" | "Right" | "LeftBracket" | "RightBracket" => {
                let prev = matches!(key, "H" | "Left" | "LeftBracket") || (key == "Tab" && shift);
                self.tab = (self.tab + if prev { TABS.len() - 1 } else { 1 }) % TABS.len();
                self.select()
            }
            key if key.len() == 1 && matches!(key.as_bytes()[0], b'1'..=b'9') => {
                let tab = (key.as_bytes()[0] - b'1') as usize;
                if tab < TABS.len() {
                    self.tab = tab;
                    self.select()
                } else {
                    self.log = "Press ? for supported keys".into()
                }
            }
            "R" if shift => self.reload(),
            "Z" if !shift => self.ask_undo(),
            "F" if !shift => self.apply(Action::Fetch),
            "P" if shift => self.push(),
            "Minus" => self.superproject(),
            "P" => self.apply(Action::Pull),
            _ => self.log = "Press ? for supported keys".into(),
        }
        None
    }
}
/// Offset of the first line starting with `<<<<<<<` (a conflict marker).
pub(super) fn first_conflict(text: &[u8]) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive(|&b| b == b'\n') {
        if line.starts_with(b"<<<<<<<") {
            return Some(at);
        }
        at += line.len()
    }
    None
}
impl Editor {
    /// Put the cursor of the active pane on the first conflict marker.
    fn show_first_conflict(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let Some(file) = self
            .files
            .iter()
            .find(|f| f.doc.path() == Some(path.as_path()))
            .map(|f| f.id)
        else {
            return;
        };
        let text = self.files[file]
            .doc
            .buffer
            .slice(0..self.files[file].doc.buffer.len());
        if let Some(at) = first_conflict(&text) {
            self.files[file].views[self.active].cursor = at;
            self.panes[self.active].scrolled = false;
        }
    }
    pub fn poll_git(&mut self) -> bool {
        let Some(g) = self.git.as_mut() else {
            return false;
        };
        let writing = g.writing.is_some();
        let changed = g.poll();
        // Report a command that finished while the panel was closed; the
        // panel keeps it in its status line and log for when it comes back.
        if writing && g.writing.is_none() && !g.focus {
            self.session.message = format!("Git: {}", g.log.lines().next().unwrap_or(""))
        }
        changed
    }
    pub fn git_busy(&self) -> bool {
        self.git.as_ref().is_some_and(|g| {
            g.reading.is_some() || g.writing.is_some() || g.loading.is_some() || g.history.busy()
        })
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
            cfg.flag("git_panel_graph", true),
        ));
    }
    pub(super) fn git_shortcut(&mut self, key: &str, mods: u8) -> bool {
        if key != "Comma" || mods != CONTROL {
            return false;
        }
        let Some(g) = &mut self.git else { return false };
        g.focus = !g.focus;
        if g.focus && g.writing.is_none() && g.prompt.is_none() {
            g.reload()
        }
        true
    }
    /// Keys owned by the focused Git panel. `false` means the key cleared
    /// focus and falls through to the next owner.
    pub(super) fn git_key(&mut self, key: &str, mods: u8, text: Option<&str>) -> bool {
        if self.git_shortcut(key, mods) {
            return true;
        }
        let Some(g) = &mut self.git else { return false };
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
            let conflicted = g.is_conflicted(&path);
            if let Err(e) = self.open(&path, Some(self.active)) {
                self.session.message = e.to_string()
            } else if conflicted {
                self.show_first_conflict(&path)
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

#[cfg(test)]
pub(crate) mod test_support {
    use super::{Action, Panel, Question, Stage};

    pub(crate) fn confirm_prompt(panel: &mut Panel, title: &str) {
        panel.ask(Question::Confirm(title.to_owned(), Action::Fetch))
    }

    pub(crate) fn stage(panel: &mut Panel, staged: bool) {
        panel.stage = Some(Stage {
            staged,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_conflict_marker_at_line_start() {
        let text = b"a\n  <<<<<<< indented\nb\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> t\n";
        assert_eq!(first_conflict(text), Some(23));
        assert_eq!(first_conflict(b"<<<<<<< HEAD\n"), Some(0));
        assert_eq!(first_conflict(b"plain\n"), None);
    }

    #[test]
    fn prompt_fields_are_capped_on_character_boundaries() {
        let mut field = String::new();
        append_prompt_field(&mut field, &"a".repeat(MAX_PROMPT_FIELD + 500));
        assert_eq!(field.len(), MAX_PROMPT_FIELD);
        append_prompt_field(&mut field, "more");
        assert_eq!(field.len(), MAX_PROMPT_FIELD);
        let mut field = "x".repeat(MAX_PROMPT_FIELD - 1);
        append_prompt_field(&mut field, "é");
        assert_eq!(field.len(), MAX_PROMPT_FIELD - 1);
        append_prompt_field(&mut field, "ab");
        assert_eq!(field.len(), MAX_PROMPT_FIELD);
        assert!(std::str::from_utf8(field.as_bytes()).is_ok());
        let mut field = String::new();
        append_prompt_field(&mut field, &"é".repeat(MAX_PROMPT_FIELD));
        assert!(field.len() <= MAX_PROMPT_FIELD);
        assert!(std::str::from_utf8(field.as_bytes()).is_ok());
    }

    #[test]
    fn diff_stats_and_hunks_are_cached_when_lines_update() {
        let mut panel = Panel {
            preview: Preview {
                work: b"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-a\n+b\n".to_vec(),
                staged: b"@@ -1 +1,2 @@\n c\n+d\n".to_vec(),
            },
            ..Default::default()
        };
        panel.update_lines();
        assert_eq!(panel.diff_stats[0], (1, 1, 1));
        assert_eq!(panel.diff_stats[1], (1, 0, 1));
        assert_eq!(panel.hunk_at(0), None);
        let first_hunk = panel
            .lines
            .iter()
            .position(|line| line.starts_with("@@"))
            .unwrap();
        assert_eq!(panel.hunk_at(first_hunk), Some((1, 2)));
        let second_hunk = panel
            .lines
            .iter()
            .rposition(|line| line.starts_with("@@"))
            .unwrap();
        assert_eq!(panel.hunk_at(second_hunk), Some((2, 2)));
        assert_eq!(panel.hunk_at(panel.lines.len() + 5), None);
        // Stage view shows one side only but keeps both cached sides.
        panel.stage = Stage::new(&panel.preview, true);
        panel.update_lines();
        assert_eq!(panel.diff_stats[1], (1, 0, 1));
        assert_eq!(
            panel.hunk_at(first_hunk_position(&panel.lines)),
            Some((1, 1))
        );
    }

    fn first_hunk_position(lines: &[String]) -> usize {
        lines
            .iter()
            .position(|line| line.starts_with("@@"))
            .unwrap()
    }
}
