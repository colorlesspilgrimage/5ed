#![forbid(unsafe_code)]
use process::Runner;
pub use process::Running;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Error},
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
pub(crate) fn clean_ref(reference: &OsStr) -> io::Result<&OsStr> {
    let bytes = reference.as_bytes();
    if bytes.is_empty() || bytes.starts_with(b"-") || bytes.contains(&0) {
        Err(Error::other("Invalid Git reference"))
    } else {
        Ok(reference)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub status: [u8; 2],
    pub path: PathBuf,
    pub original: Option<PathBuf>,
}
impl Change {
    pub fn staged(&self) -> bool {
        self.status[0] != b' ' && self.status[0] != b'?'
    }
    pub fn fully_staged(&self) -> bool {
        self.staged() && self.status[1] == b' '
    }
    /// Unmerged: both sides changed it (U in either column, AA or DD).
    pub fn conflicted(&self) -> bool {
        self.status.contains(&b'U') || matches!(&self.status, b"AA" | b"DD")
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Head,
    File(Change),
    Branch(OsString),
    Commit(String),
    Stash(String),
    Submodule(PathBuf),
    Remote(OsString),
    Tag(OsString),
    Worktree(PathBuf),
}

/// List indices in `Snapshot::lists`. A panel box (tab) shows one of the
/// lists in `TABS[tab]` at a time; `[` and `]` switch between them.
pub const STATUS: usize = 0;
pub const FILES: usize = 1;
pub const BRANCHES: usize = 2;
pub const COMMITS: usize = 3;
pub const STASH: usize = 4;
pub const SUBMODULES: usize = 5;
pub const REMOTES: usize = 6;
pub const TAGS: usize = 7;
pub const WORKTREES: usize = 8;
pub const LISTS: usize = 9;
pub const TABS: [&[usize]; 5] = [
    &[STATUS],
    &[FILES, SUBMODULES],
    &[BRANCHES, REMOTES, TAGS, WORKTREES],
    &[COMMITS],
    &[STASH],
];
pub const LIST_TITLES: [&str; LISTS] = [
    "Status",
    "Files",
    "Branches",
    "Commits",
    "Stash",
    "Submodules",
    "Remotes",
    "Tags",
    "Worktrees",
];
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub item: Item,
}
pub struct Snapshot {
    pub root: PathBuf,
    pub lists: [Vec<Row>; LISTS],
    pub unborn: bool,
    stash_ids: Vec<(String, String)>,
    pub refs: refs::Info,
    pub history: history::Info,
    pub op: ops::Info,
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
        let status = [line[0], line[1]];
        let path = PathBuf::from(OsStr::from_bytes(&line[3..]));
        let original = if matches!(status[0], b'R' | b'C') {
            let name = parts
                .next()
                .filter(|n| !n.is_empty())
                .ok_or_else(|| Error::other("Missing rename source"))?;
            Some(PathBuf::from(OsStr::from_bytes(name)))
        } else {
            None
        };
        let label = if let Some(old) = &original {
            format!(
                "{}{} {} -> {}",
                status[0] as char,
                status[1] as char,
                old.display(),
                path.display()
            )
        } else {
            text(line)
        };
        let label = label.replace('\n', "\\n").replace('\t', "\\t");
        files.push(Row {
            label,
            item: Item::File(Change {
                status,
                path,
                original,
            }),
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
    fn snapshot(&self, count: usize) -> io::Result<Snapshot> {
        let status = self.read(args![
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--untracked-files=all"
        ])?;
        let (head, files) = changes(&status)?;
        let unborn =
            head.starts_with("No commits yet on ") || head.starts_with("Initial commit on ");
        let mut lists: [Vec<Row>; LISTS] = Default::default();
        lists[0].push(Row {
            label: head,
            item: Item::Head,
        });
        lists[1] = files;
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
            lists[2].push(Row {
                label: format!("{} {}", text(name), text(parts.next().unwrap_or_default())),
                item: Item::Branch(OsStr::from_bytes(branch).to_owned()),
            });
        }
        if !unborn {
            let log = self.read(args![
                "log",
                "--no-show-signature",
                format!("-{}", count.clamp(1, 5000)),
                "--format=%H%x00%h %s",
                "HEAD",
                "--"
            ])?;
            for line in text(&log).lines() {
                if let Some((hash, label)) = line.split_once('\0') {
                    lists[3].push(Row {
                        label: label.into(),
                        item: Item::Commit(hash.into()),
                    })
                }
            }
        }
        let stash = self.read(args!["stash", "list", "--format=%gd%x00%H%x00%gs"])?;
        let mut stash_ids = vec![];
        for line in text(&stash).lines() {
            if let Some((key, rest)) = line.split_once('\0')
                && let Some((hash, label)) = rest.split_once('\0')
            {
                stash_ids.push((key.into(), hash.into()));
                lists[4].push(Row {
                    label: format!("{key} {label}"),
                    item: Item::Stash(key.into()),
                })
            }
        }
        let mut snapshot = Snapshot {
            root: self.root.clone(),
            lists,
            unborn,
            stash_ids,
            refs: Default::default(),
            history: Default::default(),
            op: Default::default(),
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
        if c.status == *b"??" {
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
            Item::Head => self.read(args!["status", "--short", "--branch"])?,
            Item::File(c) => {
                return Ok(Preview {
                    work: self.diff(c, false)?,
                    staged: self.diff(c, true)?,
                });
            }
            Item::Branch(name) => {
                self.read(args!["log", "--oneline", "-50", clean_ref(name)?, "--"])?
            }
            Item::Commit(hash) => self.read(args![
                "show",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                clean_ref(hash.as_ref())?,
                "--"
            ])?,
            Item::Stash(name) => self.read(args![
                "stash",
                "show",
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
                    && c.status[0] == b'R'
                    && let Some(original) = c.original
                {
                    cmd.push(original.into_os_string())
                }
                cmd.push(c.path.into_os_string());
                cmd
            }
            Action::All => {
                if state.lists[1].is_empty() {
                    return Ok("No changes".into());
                }
                if state.lists[1]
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
            Action::Revert(hash) => args!["revert", "--no-edit", clean_ref(hash.as_ref())?],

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
    Task::start(dir.to_owned(), move |repo| {
        repo.discover()?;
        repo.snapshot(count)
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
