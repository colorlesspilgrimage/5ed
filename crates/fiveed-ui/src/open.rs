//! The open lister behind Ctrl+O and its relatives (`InteractiveOpen`, `InteractiveOpenOrNew`,
//! `InteractiveNew`, `OpenInOther`). The text field holds a path. Everything up to its last slash
//! is the listed directory, which is also the editor's working directory; the rest filters the
//! entries. Typing a slash enters the directory the filter names, Return and Tab activate the
//! selected entry and Backspace over a slash goes up one level, as the C++ file lister does.
use super::*;
use crate::menus::{Menu, Row};
use fiveed_config::CONTROL;
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    path::{Component, PathBuf},
};

/// One entry of the listed directory.
struct Entry {
    /// The name as shown: directories end in a slash.
    label: String,
    lower: String,
    dir: bool,
}

impl Entry {
    fn new(name: String, dir: bool) -> Self {
        let label = if dir { format!("{name}/") } else { name };
        Self {
            lower: label.to_lowercase(),
            label,
            dir,
        }
    }
    fn name(&self) -> &str {
        self.label.strip_suffix('/').unwrap_or(&self.label)
    }
}

/// The state of an open prompt: the listed directory and what it holds.
pub(super) struct Open {
    dir: PathBuf,
    entries: Vec<Entry>,
    /// The folder a typed slash offered to create, while the Y/N query is up.
    create: Option<String>,
}

impl Open {
    fn new(dir: PathBuf) -> Self {
        let entries = list(&dir);
        Self {
            dir,
            entries,
            create: None,
        }
    }
}

/// The entries of `dir` without `.` and `..`: folders first, then files, each with the visible
/// names before the hidden ones. A link counts as what it points to. An unreadable directory is
/// empty.
fn list(dir: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut entries = read
        .filter_map(Result::ok)
        .map(|e| {
            let dir = fs::metadata(e.path()).is_ok_and(|m| m.is_dir());
            Entry::new(e.file_name().to_string_lossy().into_owned(), dir)
        })
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| {
        let key = |e: &Entry| (!e.dir, e.name().starts_with('.'));
        (key(a), a.name()).cmp(&(key(b), b.name()))
    });
    entries
}

/// The entries that match `key`, as `lister_get_filtered` ranks them. Spaces and underscores in
/// the key are wildcards: its pieces must occur in order, ignoring case. The entry named exactly
/// like the key comes first, then those that continue the key with an extension, then the rest.
fn filter<'a>(entries: &'a [Entry], key: &str) -> Vec<&'a Entry> {
    let wild = key.replace(['_', ' '], "*").to_lowercase();
    let pieces = wild
        .split('*')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    let literal = key.to_lowercase();
    let plain = !wild.is_empty() && !wild.contains('*');
    let (mut exact, mut extension, mut rest) = (None, vec![], vec![]);
    for e in entries {
        let mut at = 0;
        let hit = pieces.iter().all(|piece| {
            e.lower[at..].find(piece).is_some_and(|i| {
                at += i + piece.len();
                true
            })
        });
        if !hit {
            continue;
        }
        if exact.is_none() && e.lower == literal {
            exact = Some(e)
        } else if plain
            && e.lower.starts_with(&wild)
            && e.lower.as_bytes().get(wild.len()) == Some(&b'.')
        {
            extension.push(e)
        } else {
            rest.push(e)
        }
    }
    exact.into_iter().chain(extension).chain(rest).collect()
}

/// The field's directory part, up to and including its last slash, and the filter after it.
fn split(input: &str) -> (&str, &str) {
    input.split_at(input.rfind('/').map_or(0, |i| i + 1))
}

/// `path` with `.` and `..` resolved by name, never above the root.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The text of a directory in the field: its path and a slash.
fn slashed(dir: &Path) -> String {
    let text = dir.to_string_lossy();
    if text.ends_with('/') {
        text.into_owned()
    } else {
        format!("{text}/")
    }
}

impl Prompt {
    /// Whether the prompt is drawn as a lister rather than a query bar.
    pub(super) fn lister(&self) -> bool {
        command::lister(self.cmd).is_some() && self.open.as_ref().is_none_or(|o| o.create.is_none())
    }
    /// The folder the prompt asks to create, when it does.
    pub(super) fn folder_query(&self) -> Option<&str> {
        self.open.as_ref()?.create.as_deref()
    }
}

impl Editor {
    /// The field text and listing a new prompt starts with: the working directory for the open
    /// commands, nothing for the others.
    pub(super) fn open_start(&self, cmd: Command) -> (String, Option<Open>) {
        if command::open_mode(cmd).is_none() {
            return (String::new(), None);
        }
        let dir = normalize(&self.build.directory);
        (slashed(&dir), Some(Open::new(dir)))
    }

    /// The directory the field lists.
    fn listed(&self, input: &str) -> PathBuf {
        normalize(&self.build.directory.join(split(input).0))
    }

    /// The lister for an open prompt: the entries that match, with the loaded buffers marked.
    pub(super) fn open_menu(&self, q: &Prompt) -> Menu {
        let title = if command::open_mode(q.cmd) == Some(command::OpenMode::New) {
            "New"
        } else {
            "Open"
        };
        let mut menu = Menu {
            title,
            rows: vec![],
            total: None,
            help: false,
            swatches: false,
            filter: None,
        };
        let Some(open) = &q.open else { return menu };
        let loaded = self
            .files
            .iter()
            .filter_map(|f| {
                let path = f.doc.path().filter(|p| p.parent() == Some(&*open.dir))?;
                Some((path.file_name()?, f.doc.buffer.is_dirty()))
            })
            .collect::<HashMap<&OsStr, bool>>();
        let key = split(&q.input).1;
        menu.rows = filter(&open.entries, key)
            .into_iter()
            .map(|e| {
                let status = match loaded.get(OsStr::new(e.name())) {
                    Some(true) if !e.dir => "LOADED *",
                    Some(false) if !e.dir => "LOADED",
                    _ => "",
                };
                Row {
                    text: e.label.clone(),
                    status: status.into(),
                    ..Row::default()
                }
            })
            .collect();
        menu.total = Some(open.entries.len());
        menu.filter = Some(key.into());
        menu
    }

    /// A key for an open prompt. The prompt goes back to the editor unless the key ended it.
    pub(super) fn open_input(&mut self, mut q: Prompt, key: &str, mods: u8, text: Option<&str>) {
        // The folder query: Y creates the folder and goes in, anything else goes back.
        if let Some(name) = q.open.as_mut().and_then(|o| o.create.take()) {
            if key == "Y" && mods & !SHIFT == 0 {
                let path = self.listed(&q.input).join(name);
                match fs::create_dir(&path) {
                    Ok(()) => self.enter(&mut q, path),
                    Err(e) => self.message = e.to_string(),
                }
            }
            self.prompt = Some(q);
            return;
        }
        match key {
            "Escape" => return,
            "Return" | "Tab" => match self.open_activate(&q) {
                Ok(Some(dir)) => self.enter(&mut q, dir),
                Ok(None) => {
                    if self.notepad {
                        self.snap_mark()
                    }
                    return;
                }
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            },
            "Down" | "Up" => {
                let count = q
                    .open
                    .as_ref()
                    .map_or(0, |o| filter(&o.entries, split(&q.input).1).len());
                q.selected = if key == "Up" {
                    q.selected.saturating_sub(1)
                } else {
                    (q.selected + 1).min(count.saturating_sub(1))
                }
            }
            "Backspace" => {
                let whole = self
                    .build
                    .settings
                    .flag("lister_whole_word_backspace_when_modified", true);
                self.open_backspace(&mut q, (mods & CONTROL != 0) == whole)
            }
            "V" if mods == CONTROL => {
                let clip = String::from_utf8_lossy(self.clipboard.top()).into_owned();
                self.open_paste(&mut q, &clip)
            }
            _ => {
                if let Some(text) = text {
                    self.open_type(&mut q, text)
                }
            }
        }
        self.prompt = Some(q);
    }

    /// Opens what Return selects, or, when it is a folder or `..`, returns it to be entered.
    fn open_activate(&mut self, q: &Prompt) -> io::Result<Option<PathBuf>> {
        let Some(open) = &q.open else {
            return Ok(None);
        };
        let key = split(&q.input).1;
        let mode = command::open_mode(q.cmd);
        // New takes the typed name, unless a folder is selected.
        let chosen = filter(&open.entries, key)
            .get(q.selected)
            .filter(|e| e.dir || mode != Some(command::OpenMode::New))
            .map(|e| (e.name().to_owned(), e.dir));
        if let Some((name, true)) = &chosen {
            return Ok(Some(open.dir.join(name)));
        }
        if chosen.is_none() && matches!(key, "." | "..") {
            return Ok(Some(open.dir.join(key)));
        }
        let name = chosen.map_or(key.to_owned(), |(name, _)| name);
        if name.is_empty() {
            return Ok(None);
        }
        let path = open.dir.join(name);
        if mode == Some(command::OpenMode::Open) && !path.is_file() {
            return Err(io::Error::other("File does not exist"));
        }
        if mode == Some(command::OpenMode::New) && path.try_exists()? {
            return Err(io::Error::other("File already exists"));
        }
        let pane = if mode == Some(command::OpenMode::Other) {
            self.other()?
        } else {
            self.active
        };
        self.open(&path, Some(pane))?;
        Ok(None)
    }

    /// Lists `path` as the new directory: the field, the selection and the working directory.
    fn enter(&mut self, q: &mut Prompt, path: PathBuf) {
        let dir = normalize(&path);
        q.input = slashed(&dir);
        q.selected = 0;
        q.open = Some(Open::new(dir.clone()));
        self.build.directory = dir;
    }

    /// Lists the field's directory, if it changed.
    fn open_sync(&self, q: &mut Prompt) {
        let dir = self.listed(&q.input);
        if q.open.as_ref().is_some_and(|o| o.dir != dir) {
            q.open = Some(Open::new(dir))
        }
    }

    /// Removes a character. A slash makes the parent the listed directory and, for a whole-word
    /// Backspace, takes the folder's name out of the field too.
    fn open_backspace(&mut self, q: &mut Prompt, whole: bool) {
        if q.input != "/" && q.input.pop() == Some('/') {
            let parent = split(&q.input).0.to_owned();
            self.build.directory = self.listed(&parent);
            if whole {
                q.input = parent
            }
        }
        q.selected = 0;
        self.open_sync(q)
    }

    /// Text from the clipboard. A path from the root replaces the field; the rest follows it.
    fn open_paste(&mut self, q: &mut Prompt, text: &str) {
        let text = text.lines().next().unwrap_or_default();
        if text.starts_with('/') {
            q.input.clear()
        }
        q.input.extend(text.chars().filter(|c| !c.is_control()));
        if text.starts_with('/') {
            let dir = self.listed(&q.input);
            if dir.is_dir() {
                self.build.directory = dir
            }
        }
        q.selected = 0;
        self.open_sync(q)
    }

    /// Typed text. A slash enters the folder the filter names, offers to create it if there is
    /// none, and does nothing after a slash. Text that starts at the root is a whole path.
    fn open_type(&mut self, q: &mut Prompt, text: &str) {
        if text.len() > 1 && text.starts_with('/') {
            return self.open_paste(q, text);
        }
        for c in text.chars() {
            if c != '/' {
                if !c.is_control() {
                    q.input.push(c)
                }
                continue;
            }
            let key = split(&q.input).1.to_owned();
            if key.is_empty() {
                continue;
            }
            let path = self.listed(&q.input).join(&key);
            if path.is_dir() {
                self.enter(q, path)
            } else {
                if let Some(open) = &mut q.open {
                    open.create = Some(key)
                }
                break;
            }
        }
        q.selected = 0;
    }
}
