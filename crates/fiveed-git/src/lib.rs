#![forbid(unsafe_code)]
use process::Runner;
pub use process::Running;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Error},
    ops::{Index, IndexMut},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

macro_rules! args {($($v:expr),+ $(,)?)=>{vec![$(OsString::from($v)),+]}}
pub mod history;
mod lines;
pub mod ops;
mod process;
pub mod refs;
pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
/// Replace control characters in untrusted repository text (file names,
/// commit subjects, refs) before it is shown in the editor UI. Tabs and
/// newlines in labels keep their visible `\t` / `\n` escapes.
pub(crate) fn clean(s: &str) -> String {
    if !s.chars().any(char::is_control) {
        return s.to_owned();
    }
    s.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}
pub(crate) fn label(s: String) -> String {
    let escaped = s.replace('\n', "\\n").replace('\t', "\\t");
    truncate(&clean(&escaped), 4096)
}
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}
pub(crate) fn clean_ref(reference: &OsStr) -> io::Result<&OsStr> {
    let bytes = reference.as_bytes();
    if bytes.is_empty() || bytes.starts_with(b"-") || bytes.contains(&0) {
        Err(Error::other("Invalid Git reference"))
    } else {
        Ok(reference)
    }
}

/// One side (index or worktree) of a tracked file's status, from the
/// `git status --porcelain` columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Unchanged,
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Unmerged,
    Other(u8),
}
impl Stage {
    fn from_byte(byte: u8) -> Self {
        match byte {
            b' ' => Stage::Unchanged,
            b'M' => Stage::Modified,
            b'A' => Stage::Added,
            b'D' => Stage::Deleted,
            b'R' => Stage::Renamed,
            b'C' => Stage::Copied,
            b'U' => Stage::Unmerged,
            other => Stage::Other(other),
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Stage::Unchanged => b' ',
            Stage::Modified => b'M',
            Stage::Added => b'A',
            Stage::Deleted => b'D',
            Stage::Renamed => b'R',
            Stage::Copied => b'C',
            Stage::Unmerged => b'U',
            Stage::Other(byte) => byte,
        }
    }
}

/// The status of one file in `git status --porcelain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// `??`: a file Git does not track yet.
    Untracked,
    /// `!!`: ignored (not normally listed).
    Ignored,
    /// Index and worktree state of a tracked path.
    Tracked { index: Stage, worktree: Stage },
}
impl Status {
    pub fn from_porcelain(index: u8, worktree: u8) -> Self {
        if index == b'?' && worktree == b'?' {
            Status::Untracked
        } else if index == b'!' && worktree == b'!' {
            Status::Ignored
        } else {
            Status::Tracked {
                index: Stage::from_byte(index),
                worktree: Stage::from_byte(worktree),
            }
        }
    }
    pub fn staged(self) -> bool {
        matches!(self, Status::Tracked { index, .. } if index != Stage::Unchanged)
    }
    pub fn fully_staged(self) -> bool {
        matches!(self, Status::Tracked { index, worktree }
            if index != Stage::Unchanged && worktree == Stage::Unchanged)
    }
    /// Unmerged: both sides changed it (U in either column, AA or DD).
    pub fn conflicted(self) -> bool {
        match self {
            Status::Tracked { index, worktree } => {
                index == Stage::Unmerged
                    || worktree == Stage::Unmerged
                    || (index == Stage::Added && worktree == Stage::Added)
                    || (index == Stage::Deleted && worktree == Stage::Deleted)
            }
            _ => false,
        }
    }
    pub fn index(self) -> Stage {
        match self {
            Status::Tracked { index, .. } => index,
            _ => Stage::Unchanged,
        }
    }
    pub fn worktree(self) -> Stage {
        match self {
            Status::Tracked { worktree, .. } => worktree,
            _ => Stage::Unchanged,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub status: Status,
    pub path: PathBuf,
    pub original: Option<PathBuf>,
}
impl Change {
    pub fn staged(&self) -> bool {
        self.status.staged()
    }
    pub fn fully_staged(&self) -> bool {
        self.status.fully_staged()
    }
    /// Unmerged: both sides changed it (U in either column, AA or DD).
    pub fn conflicted(&self) -> bool {
        self.status.conflicted()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Head,
    Operation(ops::Op),
    File(Change),
    Branch(OsString),
    Commit(String),
    Stash(String),
    Submodule(PathBuf),
    Remote(OsString),
    Tag(OsString),
    Worktree(PathBuf),
}

/// A list of the Git panel. A panel box (tab) shows one of the lists in
/// `TABS[tab]` at a time; `[` and `]` switch between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListKind {
    Status,
    Files,
    Branches,
    Commits,
    Stash,
    Submodules,
    Remotes,
    Tags,
    Worktrees,
}
impl ListKind {
    pub const ALL: [Self; 9] = [
        Self::Status,
        Self::Files,
        Self::Branches,
        Self::Commits,
        Self::Stash,
        Self::Submodules,
        Self::Remotes,
        Self::Tags,
        Self::Worktrees,
    ];
    pub const COUNT: usize = Self::ALL.len();
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn title(self) -> &'static str {
        match self {
            Self::Status => "Status",
            Self::Files => "Files",
            Self::Branches => "Branches",
            Self::Commits => "Commits",
            Self::Stash => "Stash",
            Self::Submodules => "Submodules",
            Self::Remotes => "Remotes",
            Self::Tags => "Tags",
            Self::Worktrees => "Worktrees",
        }
    }
}
pub const TABS: &[&[ListKind]] = &[
    &[ListKind::Status],
    &[ListKind::Files, ListKind::Submodules],
    &[
        ListKind::Branches,
        ListKind::Remotes,
        ListKind::Tags,
        ListKind::Worktrees,
    ],
    &[ListKind::Commits],
    &[ListKind::Stash],
];
#[derive(Clone, Debug, Default)]
pub struct Lists([Vec<Row>; ListKind::COUNT]);
impl Index<ListKind> for Lists {
    type Output = Vec<Row>;
    fn index(&self, kind: ListKind) -> &Self::Output {
        &self.0[kind.index()]
    }
}
impl IndexMut<ListKind> for Lists {
    fn index_mut(&mut self, kind: ListKind) -> &mut Self::Output {
        &mut self.0[kind.index()]
    }
}
impl Lists {
    pub fn iter(&self) -> impl Iterator<Item = (ListKind, &Vec<Row>)> {
        ListKind::ALL.into_iter().zip(&self.0)
    }
}
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub item: Item,
    /// A branch or worktree row that is the repository's checked-out one.
    pub current: bool,
}
pub struct Snapshot {
    pub root: PathBuf,
    pub lists: Lists,
    pub unborn: bool,
    stash_ids: Vec<(String, String)>,
    pub refs: refs::Info,
    pub history: history::Info,
    pub in_progress: Option<ops::Op>,
}
fn changes(status: &[u8]) -> io::Result<(String, Vec<Row>)> {
    let mut parts = status.split(|b| *b == 0);
    let head = parts
        .next()
        .and_then(|s| s.strip_prefix(b"## "))
        .ok_or_else(|| Error::other("Invalid git status header"))?;
    let mut files = vec![];
    while let Some(line) = parts.next() {
        if line.is_empty() {
            continue;
        }
        if line.len() < 4 || line[2] != b' ' {
            return Err(Error::other("Invalid git status record"));
        }
        let status = Status::from_porcelain(line[0], line[1]);
        let path = PathBuf::from(OsStr::from_bytes(&line[3..]));
        let original = if matches!(status.index(), Stage::Renamed | Stage::Copied) {
            let name = parts
                .next()
                .filter(|n| !n.is_empty())
                .ok_or_else(|| Error::other("Missing rename source"))?;
            Some(PathBuf::from(OsStr::from_bytes(name)))
        } else {
            None
        };
        let raw_label = if let Some(old) = &original {
            format!(
                "{}{} {} -> {}",
                status.index().code() as char,
                status.worktree().code() as char,
                old.display(),
                path.display()
            )
        } else {
            text(line)
        };
        let label = label(raw_label);
        files.push(Row {
            label,
            item: Item::File(Change {
                status,
                path,
                original,
            }),
            current: false,
        });
    }
    Ok((text(head), files))
}

#[derive(Clone, Debug)]
pub enum Action {
    Toggle(Change),
    All,
    Commit(String),
    Amend,
    Stash(String),
    Switch(OsString),
    CreateBranch(String, OsString),
    Rename(OsString, String),
    Delete(OsString),
    ApplyStash(String),
    DropStash(String),
    PopStash(String),
    Revert(String),

    Fetch,
    Pull,
    Push,
    Patch(Vec<u8>, bool),
    Refs(refs::RefAction),
    History(history::Edit),
    Op(ops::OpAction),
}
pub struct Repository {
    runner: Runner,
    root: PathBuf,
}
impl Repository {
    pub(crate) fn read(&self, args: Vec<OsString>) -> io::Result<Vec<u8>> {
        let result = self.runner.run(&self.root, &args, None, false)?;
        if result.status != 0 {
            return Err(Error::other(result.error));
        }
        Ok(result.bytes)
    }
    fn discover(&mut self) -> io::Result<()> {
        let mut path = self.read(args!["rev-parse", "--show-toplevel"])?;
        if path.last() == Some(&b'\n') {
            path.pop();
        }
        let root = PathBuf::from(OsString::from_vec(path));
        if !root.is_absolute() {
            return Err(Error::other("No working tree"));
        }
        self.root = root;
        Ok(())
    }
    fn snapshot(&self, count: usize, graph: bool) -> io::Result<Snapshot> {
        let status = self.read(args![
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--untracked-files=all"
        ])?;
        let (head, files) = changes(&status)?;
        let head = label(head);
        let unborn = self
            .read(args!["rev-parse", "--verify", "--quiet", "HEAD"])
            .is_err();
        let mut lists = Lists::default();
        lists[ListKind::Status].push(Row {
            label: head,
            item: Item::Head,
            current: false,
        });
        lists[ListKind::Files] = files;
        let refs = self.read(args![
            "for-each-ref",
            "--sort=-HEAD",
            "--format=%(HEAD) %(refname:strip=2)%00%(upstream:track)",
            "refs/heads"
        ])?;
        for line in refs.split(|&c| c == b'\n').filter(|s| !s.is_empty()) {
            let mut parts = line.split(|&c| c == 0);
            let name = parts.next().unwrap();
            let Some(branch) = name.get(2..) else {
                continue;
            };
            lists[ListKind::Branches].push(Row {
                label: label(format!(
                    "{} {}",
                    text(name),
                    text(parts.next().unwrap_or_default())
                )),
                item: Item::Branch(OsStr::from_bytes(branch).to_owned()),
                current: name.starts_with(b"*"),
            });
        }
        let history = if unborn {
            Default::default()
        } else {
            history::log(self, count, graph, &mut lists[ListKind::Commits])?
        };
        let stash = self.read(args!["stash", "list", "--format=%gd%x00%H%x00%gs"])?;
        let mut stash_ids = vec![];
        for line in text(&stash).lines() {
            if let Some((key, rest)) = line.split_once('\0')
                && let Some((hash, stash_label)) = rest.split_once('\0')
            {
                stash_ids.push((key.into(), hash.into()));
                lists[ListKind::Stash].push(Row {
                    label: label(format!("{key} {stash_label}")),
                    item: Item::Stash(key.into()),
                    current: false,
                })
            }
        }
        let mut snapshot = Snapshot {
            root: self.root.clone(),
            lists,
            unborn,
            stash_ids,
            refs: Default::default(),
            history,
            in_progress: None,
        };
        refs::read(self, &mut snapshot)?;
        history::read(self, &mut snapshot)?;
        ops::read(self, &mut snapshot)?;
        Ok(snapshot)
    }
    fn diff(&self, c: &Change, staged: bool) -> io::Result<Vec<u8>> {
        let mut args = args![
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/"
        ];
        if staged {
            args.push("--cached".into())
        }
        if c.status == Status::Untracked {
            if staged {
                return Ok(vec![]);
            }
            if !self.root.join(&c.path).symlink_metadata()?.is_file() {
                return Ok(vec![]);
            }
            args.extend(args!["--no-index", "--", "/dev/null", &c.path]);
            let out = self.runner.run(&self.root, &args, None, false)?;
            return if matches!(out.status, 0 | 1) {
                Ok(out.bytes)
            } else {
                Err(Error::other(out.error))
            };
        }
        args.extend(args!["--", &c.path]);
        self.read(args)
    }
    fn preview(&self, item: &Item) -> io::Result<Preview> {
        let bytes = match item {
            Item::Submodule(_) | Item::Remote(_) | Item::Tag(_) | Item::Worktree(_) => {
                return refs::preview(self, item);
            }
            Item::Head | Item::Operation(_) => self.read(args!["status", "--short", "--branch"])?,
            Item::File(c) => {
                return Ok(Preview {
                    work: self.diff(c, false)?,
                    staged: self.diff(c, true)?,
                });
            }
            Item::Branch(name) => self.read(args![
                "log",
                "--no-show-signature",
                "--oneline",
                "-50",
                clean_ref(name)?,
                "--"
            ])?,
            Item::Commit(hash) => self.read(args![
                "show",
                "--no-show-signature",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                clean_ref(hash.as_ref())?,
                "--"
            ])?,
            Item::Stash(name) => self.read(args![
                "stash",
                "show",
                "--no-show-signature",
                "--no-ext-diff",
                "--no-textconv",
                "-p",
                clean_ref(name.as_ref())?
            ])?,
        };
        Ok(Preview {
            work: bytes,
            staged: vec![],
        })
    }
    fn execute(&self, action: Action, state: &Snapshot) -> io::Result<String> {
        // Stash positions are mutable. Reject a selection that was displaced
        // by a concurrent stash operation since the last refresh.
        if let Action::ApplyStash(key) | Action::PopStash(key) | Action::DropStash(key) = &action {
            let id = self.read(args![
                "rev-parse",
                "--verify",
                "--end-of-options",
                clean_ref(key.as_ref())?
            ])?;
            if !state
                .stash_ids
                .iter()
                .any(|(k, hash)| k == key && hash == text(&id).trim())
            {
                return Err(Error::other("Stash changed. Refresh and select it again."));
            }
        }
        let mut input = None;
        let args = match action {
            Action::Refs(a) => return a.run(self, state),
            Action::History(a) => return a.run(self, state),
            Action::Op(a) => return a.run(self, state),
            Action::Toggle(c) => {
                let mut cmd = if c.fully_staged() {
                    if state.unborn {
                        args!["rm", "--cached", "--"]
                    } else {
                        args!["restore", "--staged", "--"]
                    }
                } else {
                    args!["add", "--"]
                };
                if c.fully_staged()
                    && c.status.index() == Stage::Renamed
                    && let Some(original) = c.original
                {
                    cmd.push(original.into_os_string())
                }
                cmd.push(c.path.into_os_string());
                cmd
            }
            Action::All => {
                if state.lists[ListKind::Files].is_empty() {
                    return Ok("No changes".into());
                }
                if state.lists[ListKind::Files]
                    .iter()
                    .all(|r| matches!(&r.item,Item::File(c) if c.fully_staged()))
                {
                    if state.unborn {
                        args!["rm", "--cached", "-r", "--", "."]
                    } else {
                        args!["restore", "--staged", "--", "."]
                    }
                } else {
                    args!["add", "-A", "--", "."]
                }
            }
            Action::Commit(message) => {
                if message.trim().is_empty() {
                    return Err(Error::other("Commit message is empty"));
                }
                input = Some(message.into_bytes());
                args!["commit", "-F", "-"]
            }
            Action::Amend => args!["commit", "--amend", "--no-edit"],
            Action::Stash(message) => args!["stash", "push", "--include-untracked", "-m", message],
            Action::Switch(branch) => args!["switch", "--", clean_ref(&branch)?],
            Action::CreateBranch(name, base) => {
                args!["switch", "-c", clean_ref(name.as_ref())?, clean_ref(&base)?]
            }
            Action::Rename(old, new) => args![
                "branch",
                "-m",
                "--",
                clean_ref(&old)?,
                clean_ref(new.as_ref())?
            ],
            Action::Delete(branch) => args!["branch", "-d", "--", clean_ref(&branch)?],
            Action::ApplyStash(key) => args!["stash", "apply", clean_ref(key.as_ref())?],
            Action::PopStash(key) => args!["stash", "pop", clean_ref(key.as_ref())?],
            Action::DropStash(key) => args!["stash", "drop", clean_ref(key.as_ref())?],
            Action::Revert(hash) => {
                args!["revert", "--no-edit", history::hash(hash.as_ref())?]
            }

            Action::Fetch => args!["fetch", "--all", "--prune"],
            Action::Pull => args!["pull"],
            Action::Push => args!["push"],
            Action::Patch(bytes, reverse) => {
                input = Some(bytes);
                let mut args = args!["apply", "--cached", "--recount", "--whitespace=nowarn"];
                if reverse {
                    args.push("--reverse".into())
                }
                args.push("-".into());
                args
            }
        };
        self.write(args, input.as_deref())
    }
    /// Run a command that may change the repository and summarize it for the log.
    pub(crate) fn write(&self, args: Vec<OsString>, input: Option<&[u8]>) -> io::Result<String> {
        let result = self.runner.run(&self.root, &args, input, true)?;
        if result.status != 0 {
            return Err(Error::other(result.error));
        }
        let line = text(&result.bytes);
        Ok(format!(
            "git {}  {}",
            args[0].to_string_lossy(),
            line.lines().next().unwrap_or(&result.error)
        ))
    }
}

#[derive(Default)]
pub struct Preview {
    pub work: Vec<u8>,
    pub staged: Vec<u8>,
}
impl Preview {
    pub fn patch(&self, staged: bool) -> &[u8] {
        if staged { &self.staged } else { &self.work }
    }
    pub fn hunks(&self, staged: bool) -> Vec<usize> {
        let bytes = self.patch(staged);
        let mut offset = 0;
        let mut hunks = vec![];
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            if line.starts_with(b"@@ ") {
                hunks.push(offset)
            }
            offset += line.len()
        }
        hunks
    }
    pub fn hunk(&self, staged: bool, index: usize) -> Option<Action> {
        let patch = self.patch(staged);
        let offsets = self.hunks(staged);
        let start = *offsets.get(index)?;
        let end = offsets.get(index + 1).copied().unwrap_or(patch.len());
        Some(Action::Patch(
            [&patch[..offsets[0]], &patch[start..end]].concat(),
            staged,
        ))
    }
}

pub struct Task<T> {
    rx: Receiver<io::Result<T>>,
    cancel: Arc<AtomicBool>,
    running: Arc<Mutex<Option<Running>>>,
}
impl<T: Send + 'static> Task<T> {
    fn start(
        root: PathBuf,
        f: impl FnOnce(&mut Repository) -> io::Result<T> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let running = Arc::new(Mutex::new(None));
        let runner = Runner {
            cancel: cancel.clone(),
            running: running.clone(),
        };
        std::thread::spawn(move || {
            let _ = tx.send(f(&mut Repository { root, runner }));
        });
        Self {
            rx,
            cancel,
            running,
        }
    }
    /// The write command running now, or the last one the task ran.
    pub fn running(&self) -> Option<Running> {
        self.running.lock().ok()?.clone()
    }
    /// Stop the task if what runs now may be stopped (a read or a network
    /// write); the result is then an error that says "Cancelled".
    pub fn cancel(&self) -> bool {
        let stoppable = self.running().is_none_or(|r| r.cancellable);
        if stoppable {
            self.cancel.store(true, Ordering::Release)
        }
        stoppable
    }
    pub fn poll(&self) -> Option<io::Result<T>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Error::other("Git task stopped"))),
        }
    }
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
pub fn refresh(dir: &Path, count: usize) -> Task<Snapshot> {
    refresh_graph(dir, count, false)
}
/// `refresh`, with `git log --graph` lanes in the commit labels if `graph`.
pub fn refresh_graph(dir: &Path, count: usize, graph: bool) -> Task<Snapshot> {
    Task::start(dir.to_owned(), move |repo| {
        repo.discover()?;
        repo.snapshot(count, graph)
    })
}
impl Snapshot {
    pub fn preview(&self, item: Item) -> Task<Preview> {
        Task::start(self.root.clone(), move |repo| repo.preview(&item))
    }
    pub fn execute(self: &Arc<Self>, action: Action) -> Task<String> {
        let state = self.clone();
        Task::start(self.root.clone(), move |repo| repo.execute(action, &state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_status_maps_to_typed_flags() {
        assert_eq!(Status::from_porcelain(b'?', b'?'), Status::Untracked);
        let added = Status::from_porcelain(b'A', b' ');
        assert!(added.staged() && added.fully_staged() && !added.conflicted());
        let mixed = Status::from_porcelain(b'M', b'M');
        assert!(mixed.staged() && !mixed.fully_staged());
        let unstaged = Status::from_porcelain(b' ', b'M');
        assert!(!unstaged.staged());
        assert!(Status::from_porcelain(b'U', b'U').conflicted());
        assert!(Status::from_porcelain(b'A', b'A').conflicted());
        assert!(Status::from_porcelain(b'D', b'D').conflicted());
        assert_eq!(added.index(), Stage::Added);
        assert_eq!(added.worktree(), Stage::Unchanged);
        assert_eq!(added.index().code(), b'A');
    }

    #[test]
    fn tabs_cover_every_list_once() {
        let listed: Vec<ListKind> = TABS.iter().flat_map(|tab| tab.iter()).copied().collect();
        for kind in ListKind::ALL {
            let count = listed.iter().filter(|&&k| k == kind).count();
            assert_eq!(count, 1, "{kind:?}");
            assert!(!kind.title().is_empty());
        }
        assert_eq!(listed.len(), ListKind::COUNT);
    }

    #[test]
    fn invalid_refs_are_refused() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        for bytes in [&b""[..], b"-x", b"--help", b"bad\0ref"] {
            assert!(clean_ref(OsStr::from_bytes(bytes)).is_err(), "{bytes:?}");
        }
        assert_eq!(
            clean_ref(OsStr::from_bytes(b"origin/main")).unwrap(),
            OsStr::from_bytes(b"origin/main")
        );
    }

    #[test]
    fn hostile_paths_and_subjects_have_controls_removed() {
        let raw = b"## main\0?? evil\x1b[31m\0?? \x07bell\0 M tab\there\0";
        let (head, rows) = changes(raw).unwrap();
        assert!(!head.chars().any(char::is_control));
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert!(!row.label.chars().any(char::is_control), "{:?}", row.label);
        }
        assert!(rows[0].label.contains('\u{fffd}'));
        assert!(rows[1].label.contains('\u{fffd}'));
        assert!(rows[2].label.contains("\\t"));
        assert_eq!(rows[0].label, "?? evil\u{fffd}[31m");
        // Labels escape newline and tab and replace other controls.
        assert_eq!(label("a\nb\tc\x1b".into()), "a\\nb\\tc\u{fffd}");
        assert_eq!(clean("ok"), "ok");
        let long = label("x".repeat(10_000));
        assert!(long.len() <= 4099 && long.ends_with('…'), "{}", long.len());
    }
}
