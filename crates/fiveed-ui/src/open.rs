//! The open lister behind Ctrl+O and its relatives (`InteractiveOpen`, `InteractiveOpenOrNew`,
//! `InteractiveNew`, `OpenInOther`). The text field holds a path. Everything up to its last slash
//! is the listed directory, which is also the editor's working directory; the rest filters the
//! entries. Typing a slash enters the directory the filter names, Return and Tab activate the
//! selected entry and Backspace over a slash goes up one level, as the C++ file lister does.
use super::*;
use fiveed_config::CONTROL;
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    path::{Component, PathBuf},
};

/// One entry of the listed directory.
struct Entry {
    /// The name used to open the entry, including any control characters.
    raw: String,
    /// The name as shown: directories end in a slash, controls are replaced.
    label: String,
    lower: String,
    dir: bool,
}

impl Entry {
    fn new(name: String, dir: bool) -> Self {
        let shown = clean_limited(&name, 1024);
        let label = if dir { format!("{shown}/") } else { shown };
        Self {
            raw: name,
            lower: label.to_lowercase(),
            label,
            dir,
        }
    }
    fn name(&self) -> &str {
        &self.raw
    }
}

/// The state of an open query: the command mode, the field, the listed
/// directory and what it holds, plus the folder a typed slash offered to create.
pub(super) struct Open {
    cmd: Command,
    input: String,
    selected: usize,
    dir: PathBuf,
    entries: Vec<Entry>,
    create: Option<String>,
}

impl Open {
    pub(super) fn start(cmd: Command, directory: &Path) -> Self {
        let dir = normalize(directory);
        let input = slashed(&dir);
        let entries = list(&dir);
        Self {
            cmd,
            input,
            selected: 0,
            dir,
            entries,
            create: None,
        }
    }
    pub(super) fn is_lister(&self) -> bool {
        self.create.is_none()
    }
    pub(super) fn text(&self) -> &str {
        &self.input
    }
    pub(super) fn cmd(&self) -> Command {
        self.cmd
    }
    pub(super) fn selected(&self) -> usize {
        self.selected
    }
    pub(super) fn folder_query(&self) -> Option<&str> {
        self.create.as_deref()
    }
    pub(super) fn total(&self) -> usize {
        self.entries.len()
    }
    pub(super) fn filter_key(&self) -> &str {
        split(&self.input).1
    }
    pub(super) fn title(&self) -> &'static str {
        if command::open_mode(self.cmd) == Some(command::OpenMode::New) {
            "New"
        } else {
            "Open"
        }
    }
    /// The lister entries that match, with the loaded buffers marked.
    pub(super) fn choices(&self, editor: &Editor) -> Vec<Choice> {
        let loaded = editor
            .files
            .iter()
            .filter_map(|f| {
                let path = f.doc.path().filter(|p| p.parent() == Some(&*self.dir))?;
                Some((path.file_name()?, f.doc.buffer.is_dirty()))
            })
            .collect::<HashMap<&OsStr, bool>>();
        let key = split(&self.input).1;
        filter(&self.entries, key)
            .into_iter()
            .map(|i| {
                let e = &self.entries[i];
                let status = match loaded.get(OsStr::new(e.name())) {
                    Some(true) if !e.dir => "LOADED *",
                    Some(false) if !e.dir => "LOADED",
                    _ => "",
                };
                Choice {
                    text: e.label.clone(),
                    status: status.into(),
                    action: ChoiceAction::OpenEntry(i),
                    ..Choice::default()
                }
            })
            .collect()
    }
}

/// Bounds for one directory listing; far beyond any normal folder.
const MAX_LIST_ENTRIES: usize = 50_000;
/// Bound on the open lister's path field (bytes); ordinary paths are far shorter.
const MAX_OPEN_INPUT: usize = 8192;

/// Append `text` to `input` with control characters dropped and the total
/// length kept within `MAX_OPEN_INPUT` bytes (on a character boundary).
fn append_open_input(input: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_control() {
            continue;
        }
        if input.len() + c.len_utf8() > MAX_OPEN_INPUT {
            break;
        }
        input.push(c);
    }
}

/// The entries of `dir` without `.` and `..`: folders first, then files, each with the visible
/// names before the hidden ones. A link counts as what it points to. An unreadable directory is
/// empty.
fn list(dir: &Path) -> Vec<Entry> {
    list_limited(dir, MAX_LIST_ENTRIES)
}

fn list_limited(dir: &Path, limit: usize) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut entries = read
        .filter_map(Result::ok)
        .take(limit)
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

/// The indices of the entries that match `key`, as `lister_get_filtered` ranks them. Spaces and
/// underscores in the key are wildcards: its pieces must occur in order, ignoring case. The entry
/// named exactly like the key comes first, then those that continue the key with an extension,
/// then the rest.
fn filter(entries: &[Entry], key: &str) -> Vec<usize> {
    let wild = key.replace(['_', ' '], "*").to_lowercase();
    let pieces = wild
        .split('*')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    let literal = key.to_lowercase();
    let plain = !wild.is_empty() && !wild.contains('*');
    let (mut exact, mut extension, mut rest) = (None, vec![], vec![]);
    for (i, e) in entries.iter().enumerate() {
        let mut at = 0;
        let hit = pieces.iter().all(|piece| {
            e.lower[at..].find(piece).is_some_and(|found| {
                at += found + piece.len();
                true
            })
        });
        if !hit {
            continue;
        }
        if exact.is_none() && e.lower == literal {
            exact = Some(i)
        } else if plain
            && e.lower.starts_with(&wild)
            && e.lower.as_bytes().get(wild.len()) == Some(&b'.')
        {
            extension.push(i)
        } else {
            rest.push(i)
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

impl Editor {
    /// The directory the field lists.
    fn listed(&self, input: &str) -> PathBuf {
        normalize(&self.build.directory.join(split(input).0))
    }

    /// A key for an open query. Returns whether the query stays open.
    pub(super) fn open_key(
        &mut self,
        o: &mut Open,
        key: &str,
        mods: u8,
        text: Option<&str>,
    ) -> io::Result<bool> {
        // The folder query: Y creates the folder and goes in, anything else goes back.
        if let Some(name) = o.create.take() {
            if key == "Y" && mods & !SHIFT == 0 {
                let path = self.listed(&o.input).join(name);
                match fs::create_dir(&path) {
                    Ok(()) => self.enter(o, path),
                    Err(e) => self.session.message = e.to_string(),
                }
            }
            return Ok(true);
        }
        match key {
            "Escape" => return Ok(false),
            "Down" | "Up" => {
                let count = o.choices(self).len();
                o.selected = if key == "Up" {
                    o.selected.saturating_sub(1)
                } else {
                    (o.selected + 1).min(count.saturating_sub(1))
                }
            }
            "Backspace" => {
                let whole = self
                    .build
                    .settings
                    .flag("lister_whole_word_backspace_when_modified", true);
                self.open_backspace(o, (mods & CONTROL != 0) == whole)
            }
            "V" if mods == CONTROL => {
                let clip = String::from_utf8_lossy(self.clipboard.top()).into_owned();
                self.open_paste(o, &clip)
            }
            _ => {
                if let Some(text) = text {
                    self.open_type(o, text)
                }
            }
        }
        Ok(true)
    }

    /// Resolve Return/Tab for an open query. Returns whether the query stays open.
    pub(super) fn open_enter(&mut self, o: &mut Open) -> io::Result<bool> {
        match self.open_activate(o)? {
            Some(dir) => {
                self.enter(o, dir);
                Ok(true)
            }
            None => {
                if self.session.notepad {
                    self.snap_mark()
                }
                Ok(false)
            }
        }
    }

    /// Opens what Return selects, or, when it is a folder or `..`, returns it to be entered.
    fn open_activate(&mut self, o: &Open) -> io::Result<Option<PathBuf>> {
        let key = split(&o.input).1;
        let mode = command::open_mode(o.cmd);
        // New takes the typed name, unless a folder is selected.
        let chosen = o
            .choices(self)
            .into_iter()
            .nth(o.selected)
            .and_then(|choice| match choice.action {
                ChoiceAction::OpenEntry(i) => {
                    let e = &o.entries[i];
                    Some((e.name().to_owned(), e.dir))
                }
                _ => None,
            })
            .filter(|(_, dir)| *dir || mode != Some(command::OpenMode::New));
        if let Some((name, true)) = &chosen {
            return Ok(Some(o.dir.join(name)));
        }
        if chosen.is_none() && matches!(key, "." | "..") {
            return Ok(Some(o.dir.join(key)));
        }
        let name = chosen.map_or(key.to_owned(), |(name, _)| name);
        if name.is_empty() {
            return Ok(None);
        }
        let path = o.dir.join(name);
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
    fn enter(&mut self, o: &mut Open, path: PathBuf) {
        let dir = normalize(&path);
        o.input = slashed(&dir);
        o.selected = 0;
        o.entries = list(&dir);
        o.dir = dir.clone();
        self.build.directory = dir;
    }

    /// Lists the field's directory, if it changed.
    fn open_sync(&self, o: &mut Open) {
        let dir = self.listed(&o.input);
        if o.dir != dir {
            o.dir = dir.clone();
            o.entries = list(&dir);
            o.create = None;
        }
    }

    /// Removes a character. A slash makes the parent the listed directory and, for a whole-word
    /// Backspace, takes the folder's name out of the field too.
    fn open_backspace(&mut self, o: &mut Open, whole: bool) {
        if o.input != "/" && o.input.pop() == Some('/') {
            let parent = split(&o.input).0.to_owned();
            self.build.directory = self.listed(&parent);
            if whole {
                o.input = parent
            }
        }
        o.selected = 0;
        self.open_sync(o)
    }

    /// Text from the clipboard. A path from the root replaces the field; the rest follows it.
    fn open_paste(&mut self, o: &mut Open, text: &str) {
        let text = text.lines().next().unwrap_or_default();
        if text.starts_with('/') {
            o.input.clear()
        }
        append_open_input(&mut o.input, text);
        if text.starts_with('/') {
            let dir = self.listed(&o.input);
            if dir.is_dir() {
                self.build.directory = dir
            }
        }
        o.selected = 0;
        self.open_sync(o)
    }

    /// Typed text. A slash enters the folder the filter names, offers to create it if there is
    /// none, and does nothing after a slash. Text that starts at the root is a whole path.
    fn open_type(&mut self, o: &mut Open, text: &str) {
        if text.len() > 1 && text.starts_with('/') {
            return self.open_paste(o, text);
        }
        for c in text.chars() {
            if c != '/' {
                if !c.is_control() && o.input.len() + c.len_utf8() <= MAX_OPEN_INPUT {
                    o.input.push(c)
                }
                continue;
            }
            let key = split(&o.input).1.to_owned();
            if key.is_empty() {
                continue;
            }
            let path = self.listed(&o.input).join(&key);
            if path.is_dir() {
                self.enter(o, path)
            } else {
                o.create = Some(key);
                break;
            }
        }
        o.selected = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lister_labels_sanitize_control_characters_but_keep_the_real_name() {
        let entry = Entry::new("evil\x1b[31m\nname".into(), false);
        assert_eq!(entry.name(), "evil\x1b[31m\nname");
        assert_eq!(entry.label, "evil\u{fffd}[31m\u{fffd}name");
        assert!(!entry.label.chars().any(char::is_control));
        let dir = Entry::new("dir\x07".into(), true);
        assert_eq!(dir.name(), "dir\x07");
        assert_eq!(dir.label, "dir\u{fffd}/");
    }

    #[test]
    fn directory_listing_is_bounded() {
        let root = tempfile::tempdir().unwrap();
        for i in 0..12 {
            std::fs::write(root.path().join(format!("f{i}.txt")), "x").unwrap();
        }
        assert_eq!(list_limited(root.path(), 5).len(), 5);
        assert_eq!(list_limited(root.path(), MAX_LIST_ENTRIES).len(), 12);
    }

    #[test]
    fn pasted_paths_are_capped_and_strip_controls() {
        let mut input = String::from("/work/");
        append_open_input(&mut input, "src/\x1b[31m\u{9b}main\x07.rs");
        assert_eq!(input, "/work/src/[31mmain.rs");
        let mut input = String::new();
        append_open_input(&mut input, &format!("/{}", "é".repeat(10_000)));
        assert!(input.len() <= MAX_OPEN_INPUT, "{}", input.len());
        assert!(input.len() >= MAX_OPEN_INPUT - 2);
        assert!(std::str::from_utf8(input.as_bytes()).is_ok());
        let mut o = Open::start(InteractiveOpen, Path::new("/work"));
        let editor_input = o.input.clone();
        assert_eq!(editor_input, "/work/");
        o.input.clear();
        append_open_input(&mut o.input, "plain.txt");
        assert_eq!(o.input, "plain.txt");
    }
}
