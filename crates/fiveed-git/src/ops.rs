//! Merge, rebase, cherry-pick and revert in progress (continue, abort, skip),
//! conflicts, discarding and ignoring files.
use super::{Change, Item, ListKind, Repository, Row, Snapshot, Stage, Status};
use rustix::fs::{Mode, OFlags, open, openat};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Error, Write},
    os::unix::{ffi::OsStrExt, fs::FileExt},
    path::{Path, PathBuf},
};

/// An operation that stopped half way, usually on a conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}
impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Op::Merge => "merge",
            Op::Rebase => "rebase",
            Op::CherryPick => "cherry-pick",
            Op::Revert => "revert",
        }
    }
    /// Whether `--skip` exists for it (not for merge and revert, as in C++).
    pub fn skips(self) -> bool {
        matches!(self, Op::Rebase | Op::CherryPick)
    }
}

#[derive(Clone, Debug)]
pub enum OpAction {
    Continue,
    Abort,
    Skip,
    /// Throw away the changes of a file; a new file is deleted.
    Discard(Change),
    /// Append a new file to the top-level .gitignore.
    Ignore(Change),
}

/// Marker files in the Git directory, in the order the C++ panel checks them.
const MARKS: [(&str, Op); 5] = [
    ("rebase-merge", Op::Rebase),
    ("rebase-apply", Op::Rebase),
    ("MERGE_HEAD", Op::Merge),
    ("CHERRY_PICK_HEAD", Op::CherryPick),
    ("REVERT_HEAD", Op::Revert),
];

/// Find the operation in progress and the superproject working tree in one
/// `rev-parse` call. `--git-path` resolves the markers in the right Git
/// directory, also in a linked worktree.
fn detect_with_super(repo: &Repository) -> io::Result<(Option<Op>, Option<PathBuf>)> {
    let mut args = args!["rev-parse"];
    for (mark, _) in MARKS {
        args.extend(args!["--git-path", mark]);
    }
    args.push("--show-superproject-working-tree".into());
    let out = repo.read(args)?;
    let lines: Vec<&[u8]> = out.split(|&b| b == b'\n').collect();
    let mut found = None;
    for ((_, op), line) in MARKS.iter().zip(lines.iter()) {
        let path = Path::new(OsStr::from_bytes(line));
        if !line.is_empty() && repo.root.join(path).symlink_metadata().is_ok() {
            found = Some(*op);
            break;
        }
    }
    let superproject = lines
        .get(MARKS.len())
        .copied()
        .filter(|line| !line.is_empty())
        .map(|line| PathBuf::from(OsStr::from_bytes(line)));
    Ok((found, superproject))
}

fn detect(repo: &Repository) -> io::Result<Option<Op>> {
    Ok(detect_with_super(repo)?.0)
}

/// Called at the end of each refresh to add rows and record the operation.
pub(crate) fn read(repo: &Repository, state: &mut Snapshot) -> io::Result<()> {
    let (in_progress, superproject) = detect_with_super(repo)?;
    state.in_progress = in_progress;
    state.refs.superproject = superproject;
    if let Some(op) = state.in_progress {
        let skip = if op.skips() { ", skip" } else { "" };
        state.lists[ListKind::Status].push(Row {
            label: format!("IN PROGRESS: {}   m  continue, abort{skip}", op.name()),
            item: Item::Operation(op),
            current: false,
        });
    }
    Ok(())
}

fn path(c: &Change) -> OsString {
    c.path.clone().into_os_string()
}

impl OpAction {
    pub(crate) fn run(self, repo: &Repository, state: &Snapshot) -> io::Result<String> {
        match self {
            OpAction::Continue | OpAction::Abort | OpAction::Skip => {
                // Read it again: the snapshot may be older than the repository.
                let Some(op) = detect(repo)? else {
                    return Err(Error::other(
                        "No merge, rebase, cherry-pick or revert is in progress",
                    ));
                };
                let flag = match self {
                    OpAction::Continue => "--continue",
                    OpAction::Abort => "--abort",
                    _ if op.skips() => "--skip",
                    _ => return Err(Error::other(format!("A {} cannot be skipped", op.name()))),
                };
                // GIT_EDITOR=true (set by the runner) keeps the prepared
                // message: continue never waits for an editor.
                repo.write(args![op.name(), flag], None)
            }
            OpAction::Discard(c) => discard(repo, state, &c),
            OpAction::Ignore(c) => ignore(&repo.root, &c),
        }
    }
}

/// Port of `git_op_discard`. Paths always follow `--`, and the runner adds
/// `--literal-pathspecs`.
fn discard(repo: &Repository, state: &Snapshot, c: &Change) -> io::Result<String> {
    if c.status == Status::Untracked {
        return repo.write(args!["clean", "-f", "-q", "--", path(c)], None);
    }
    if state.unborn {
        return repo.write(args!["rm", "-f", "-q", "--", path(c)], None);
    }
    if c.conflicted() {
        return repo.write(args!["checkout", "HEAD", "--", path(c)], None);
    }
    let restore = |p: OsString| {
        repo.write(
            args![
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--",
                p
            ],
            None,
        )
    };
    let index = c.status.index();
    if matches!(index, Stage::Added | Stage::Copied)
        || (index == Stage::Renamed && c.original.is_some())
    {
        let log = repo.write(args!["rm", "-f", "-q", "--", path(c)], None)?;
        return match &c.original {
            Some(original) => restore(original.clone().into_os_string()),
            None => Ok(log),
        };
    }
    restore(path(c))
}

/// One .gitignore line that matches exactly this path from the top: the glob
/// characters and a trailing space are escaped, as `git_op_ignore` does.
pub fn ignore_line(path: &Path) -> Vec<u8> {
    let bytes = path.as_os_str().as_bytes();
    let mut line = vec![b'/'];
    for (i, &c) in bytes.iter().enumerate() {
        if matches!(c, b'*' | b'?' | b'[' | b'\\' | b'#' | b'!')
            || (c == b' ' && i + 1 == bytes.len())
        {
            line.push(b'\\');
        }
        line.push(c);
    }
    line.push(b'\n');
    line
}

/// Port of `git_op_ignore`: append to `<root>/.gitignore`, never through a
/// symbolic link or into anything but a regular file.
fn ignore(root: &Path, c: &Change) -> io::Result<String> {
    let shown = c.path.display();
    if c.status != Status::Untracked {
        return Err(Error::other(format!(
            "{shown} is tracked. Remove it from git first."
        )));
    }
    if c.path
        .as_os_str()
        .as_bytes()
        .iter()
        .any(|&b| b == b'\n' || b == b'\r')
    {
        return Err(Error::other(
            "cannot put a filename with a line break in .gitignore",
        ));
    }
    let dir = open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Error::other("cannot open the repository directory"))?;
    let file = openat(
        &dir,
        ".gitignore",
        OFlags::RDWR
            | OFlags::APPEND
            | OFlags::CREATE
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o666),
    )
    .map(File::from)
    .ok()
    .filter(|f| f.metadata().is_ok_and(|m| m.is_file()))
    .ok_or_else(|| Error::other("cannot open .gitignore as a regular file"))?;
    let size = file.metadata()?.len();
    let mut last = [b'\n'];
    if size > 0 {
        file.read_exact_at(&mut last, size - 1)
            .map_err(|_| Error::other("cannot read the end of .gitignore"))?;
    }
    let mut line = if last[0] == b'\n' {
        vec![]
    } else {
        vec![b'\n']
    };
    line.extend(ignore_line(&c.path));
    (&file)
        .write_all(&line)
        .and_then(|_| file.sync_data())
        .map_err(|_| Error::other("cannot append to .gitignore"))?;
    Ok(format!("append {shown} to .gitignore"))
}
