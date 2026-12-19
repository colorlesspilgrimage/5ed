//! History editing: reword, drop, squash, fixup, edit, reorder, reset,
//! cherry-pick, checkout of a commit and reflog undo.
//!
//! Interactive rebases never run an editor. The todo list is generated here
//! from `git rev-list` and handed to git through the environment: the
//! sequence editor is the fixed shell text `printf '%s' "$FIVEED_GIT_TODO" >`,
//! which git runs as `sh -c '<editor> "$@"' <editor> <todo file>`. The todo
//! (and, for reword, the message) is expanded from a variable inside double
//! quotes, so neither its content nor any path is ever parsed by the shell.
//! Every commit named on a command line is a full hexadecimal object name
//! (checked by `hash`), so it can never be read as an option; `git reset`,
//! `revert` and `cherry-pick` do not honour `--end-of-options` on git 2.43.
use super::{
    Change, Item, Preview, Repository, Row, Snapshot, Task, clean, clean_ref, label, text, truncate,
};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Error},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
};

/// What an interactive rebase does to the selected commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Drop,
    /// Into the commit before it; the messages are combined.
    Squash,
    /// Into the commit before it; its message is dropped.
    Fixup,
    /// Stop the rebase at the commit.
    Edit,
    /// Replace the message.
    Reword(String),
    /// Swap with the next newer commit.
    Newer,
    /// Swap with the next older commit.
    Older,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    Soft,
    Mixed,
    Hard,
}
#[derive(Clone, Debug)]
pub enum Edit {
    /// Check out the commit; the head is detached.
    Checkout(String),
    Rebase(String, Step),
    /// Commit the staged changes as `fixup!` of the commit.
    FixupStaged(String),
    Reset(String, Reset),
    /// Revert, with `-m 1` for a merge.
    Revert(String),
    /// Apply these commits, in order, on the current branch.
    CherryPick(Vec<String>),
    /// Undo the last reflog entry, which must still have this subject.
    Undo(String),
}

/// A commit of the Commits list.
#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub parents: usize,
    /// `git log %D`: "HEAD -> main, tag: v1".
    pub refs: String,
    pub subject: String,
}

/// Extra state read with each refresh.
#[derive(Clone, Debug, Default)]
pub struct Info {
    /// The same order as `lists[ListKind::Commits]`: `commits[i]` is that list's row `i`.
    pub commits: Vec<Commit>,
    /// Subject of the last entry of the HEAD reflog.
    pub reflog: Option<String>,
}
impl Info {
    pub fn find(&self, hash: &str) -> Option<usize> {
        self.commits.iter().position(|c| c.hash == hash)
    }
}

/// How `Edit::Undo` undoes a reflog entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undo {
    /// Check out the branch or commit the entry moved away from.
    Checkout(String),
    /// Move back, keeping the changes of the undone commit staged.
    Soft,
    /// `git reset --keep HEAD@{1}`.
    Keep,
}
pub fn undo_plan(subject: &str) -> Undo {
    if let Some(rest) = subject.strip_prefix("checkout: moving from ") {
        let from = rest.split_once(" to ").map_or(rest, |(f, _)| f);
        Undo::Checkout(from.into())
    } else if subject.starts_with("commit") {
        Undo::Soft
    } else {
        Undo::Keep
    }
}

/// A full or abbreviated object name: hexadecimal only, so never an option.
pub(crate) fn hash(h: &str) -> io::Result<&str> {
    if (4..=64).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(h)
    } else {
        Err(Error::other("Invalid commit name"))
    }
}

/// Read the commit list (`git log`, with graph lanes if `graph`) into `rows`.
pub(crate) fn log(
    repo: &Repository,
    count: usize,
    graph: bool,
    rows: &mut Vec<Row>,
) -> io::Result<Info> {
    let mut args: Vec<OsString> = vec![
        "log".into(),
        "--no-show-signature".into(),
        format!("-{}", count.clamp(1, 5000)).into(),
    ];
    if graph {
        args.push("--graph".into())
    }
    args.extend([
        "--format=%x1f%H%x1f%h%x1f%D%x1f%P%x1f%s".into(),
        "HEAD".into(),
        "--".into(),
    ]);
    let bytes = repo.read(args)?;
    let mut info = Info::default();
    for line in text(&bytes).lines() {
        // Lines of the graph alone (no 0x1f) carry no commit; skipping them
        // keeps rows and `info.commits` aligned.
        let Some((lanes, rest)) = line.split_once('\x1f') else {
            continue;
        };
        let mut f = rest.splitn(5, '\x1f');
        let (Some(full), Some(short), Some(refs), Some(parents), Some(subject)) =
            (f.next(), f.next(), f.next(), f.next(), f.next())
        else {
            continue;
        };
        if full.is_empty() {
            continue;
        }
        let decorated = if refs.is_empty() {
            String::new()
        } else {
            format!("({refs}) ")
        };
        rows.push(Row {
            label: label(format!("{lanes}{short} {decorated}{subject}")),
            item: Item::Commit(full.into()),
            current: false,
        });
        info.commits.push(Commit {
            hash: full.into(),
            short: short.into(),
            parents: parents.split_whitespace().count(),
            refs: truncate(&clean(refs), 4096),
            subject: truncate(&clean(subject), 4096),
        });
    }
    Ok(info)
}

/// Called at the end of each refresh to add rows and fill `Info`.
pub(crate) fn read(repo: &Repository, state: &mut Snapshot) -> io::Result<()> {
    if !state.unborn {
        state.history.reflog = repo
            .read(args![
                "reflog",
                "--no-show-signature",
                "-n",
                "1",
                "--format=%gs"
            ])
            .ok()
            .map(|b| text(&b).trim().to_owned())
            .filter(|s| !s.is_empty());
    }
    Ok(())
}

impl Snapshot {
    /// The files a commit changes (against its first parent), as rows.
    pub fn commit_files(&self, commit: String) -> Task<Vec<Row>> {
        Task::start(self.root.clone(), move |repo| files(repo, &commit))
    }
    /// The diff of one file of a commit.
    pub fn commit_file_diff(&self, commit: String, path: PathBuf) -> Task<Preview> {
        Task::start(self.root.clone(), move |repo| {
            let work = repo.read(args![
                "show",
                "--no-show-signature",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--format=",
                "-m",
                "--first-parent",
                hash(&commit)?,
                "--",
                path
            ])?;
            Ok(Preview {
                work,
                staged: vec![],
            })
        })
    }
    /// The full message of a commit, for reword.
    pub fn commit_message(&self, commit: String) -> Task<String> {
        Task::start(self.root.clone(), move |repo| {
            let bytes = repo.read(args![
                "log",
                "--no-show-signature",
                "-n",
                "1",
                "--format=%B",
                hash(&commit)?,
                "--"
            ])?;
            Ok(text(&bytes).trim_end().to_owned())
        })
    }
}

fn files(repo: &Repository, commit: &str) -> io::Result<Vec<Row>> {
    let bytes = repo.read(args![
        "diff-tree",
        "-r",
        "-z",
        "--name-status",
        "--no-commit-id",
        "--root",
        "-m",
        "-M",
        "--first-parent",
        hash(commit)?
    ])?;
    let mut parts = bytes.split(|&b| b == 0);
    let mut rows = vec![];
    while let Some(status) = parts.next() {
        let Some(&x) = status.first() else { continue };
        let Some(first) = parts.next() else { break };
        let (path, original) = if matches!(x, b'R' | b'C') {
            let Some(second) = parts.next() else { break };
            (second, Some(PathBuf::from(OsStr::from_bytes(first))))
        } else {
            (first, None)
        };
        let path = PathBuf::from(OsStr::from_bytes(path));
        let text_label = match &original {
            Some(old) => format!("{}  {} -> {}", x as char, old.display(), path.display()),
            None => format!("{}  {}", x as char, path.display()),
        };
        let label = label(text_label);
        rows.push(Row {
            label,
            item: Item::File(Change {
                status: super::Status::from_porcelain(x, b' '),
                path,
                original,
            }),
            current: false,
        });
    }
    Ok(rows)
}

const SEQUENCE_EDITOR: &str = r#"printf '%s' "$FIVEED_GIT_TODO" >"#;
const MESSAGE_EDITOR: &str = r#"printf '%s\n' "$FIVEED_GIT_MESSAGE" >"#;

fn run(repo: &Repository, args: Vec<OsString>, env: &[(&str, &OsStr)]) -> io::Result<String> {
    let result = repo.runner.run_with(&repo.root, &args, None, true, env)?;
    if result.status != 0 {
        return Err(Error::other(if result.error.is_empty() {
            text(&result.bytes)
        } else {
            result.error
        }));
    }
    let out = text(&result.bytes);
    Ok(format!(
        "git {}  {}",
        args[0].to_string_lossy(),
        out.lines()
            .chain(result.error.lines())
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
    ))
}

fn rebase(repo: &Repository, state: &Snapshot, commit: &str, step: Step) -> io::Result<String> {
    let commit = hash(commit)?;
    let changed = || Error::other("The history changed. Refresh and try again");
    let head = text(&repo.read(args!["rev-parse", "--verify", "HEAD"])?);
    let commits = &state.history.commits;
    if commits.first().map(|c| c.hash.as_str()) != Some(head.trim()) {
        return Err(changed());
    }
    let index = state.history.find(commit).ok_or_else(changed)?;
    if step == Step::Newer && index == 0 {
        return Err(Error::other("That is the newest commit"));
    }
    if let Step::Reword(message) = &step {
        if message.trim().is_empty() {
            return Err(Error::other("The summary is empty"));
        }
        if message.contains('\0') {
            return Err(Error::other("The message contains a NUL byte"));
        }
    }
    // Walk from HEAD by first parents and refuse merges: a rebase would
    // flatten them.
    let walk = repo.read(args![
        "rev-list",
        "--parents",
        format!("-n{}", index + 2),
        "HEAD",
        "--"
    ])?;
    let walk = text(&walk);
    let walk: Vec<Vec<&str>> = walk
        .lines()
        .map(|l| l.split_whitespace().collect())
        .filter(|v: &Vec<&str>| !v.is_empty())
        .collect();
    let older = matches!(step, Step::Squash | Step::Fixup | Step::Older);
    let oldest = index + usize::from(older);
    if walk.len() <= index || walk[index][0] != commit {
        return Err(changed());
    }
    if older && walk[index].len() < 2 {
        return Err(Error::other("There is no older commit"));
    }
    if walk.len() <= oldest {
        return Err(changed());
    }
    for (i, row) in walk.iter().enumerate().take(oldest + 1) {
        if row.len() > 2 {
            return Err(Error::other(
                "There is a merge commit in the way: a rebase would flatten it. Use the shell for this",
            ));
        }
        if i < oldest && row.get(1) != walk.get(i + 1).map(|r| &r[0]) {
            return Err(changed());
        }
    }
    let mut todo: Vec<(&str, &str)> = walk[..=oldest]
        .iter()
        .rev()
        .map(|r| ("pick", r[0]))
        .collect();
    let at = oldest - index;
    match &step {
        Step::Drop => todo[at].0 = "drop",
        Step::Squash => todo[at].0 = "squash",
        Step::Fixup => todo[at].0 = "fixup",
        Step::Edit => todo[at].0 = "edit",
        Step::Reword(_) => todo[at].0 = "reword",
        Step::Newer => todo.swap(at, at + 1),
        Step::Older => todo.swap(at, at - 1),
    }
    let todo: String = todo.iter().map(|(v, h)| format!("{v} {h}\n")).collect();
    let mut args = args!["rebase", "-i", "--autostash", "--no-autosquash"];
    match walk[oldest].get(1) {
        Some(base) => args.push(hash(base)?.into()),
        None => args.push("--root".into()),
    }
    let message = match &step {
        Step::Reword(m) => m.clone(),
        _ => String::new(),
    };
    let mut env: Vec<(&str, &OsStr)> = vec![
        ("GIT_SEQUENCE_EDITOR", SEQUENCE_EDITOR.as_ref()),
        ("FIVEED_GIT_TODO", todo.as_ref()),
    ];
    if matches!(step, Step::Reword(_)) {
        env.push(("GIT_EDITOR", MESSAGE_EDITOR.as_ref()));
        env.push(("FIVEED_GIT_MESSAGE", message.as_ref()));
    }
    let log = run(repo, args, &env)?;
    if step == Step::Edit {
        return Ok(
            "The rebase stopped at the commit. Change it, then continue the rebase (m)".into(),
        );
    }
    Ok(log)
}

impl Edit {
    pub(crate) fn run(self, repo: &Repository, state: &Snapshot) -> io::Result<String> {
        let args = match self {
            Edit::Rebase(commit, step) => return rebase(repo, state, &commit, step),
            Edit::Checkout(c) => args!["switch", "--detach", "--", hash(&c)?],
            Edit::FixupStaged(c) => {
                args!["commit", "-q", format!("--fixup={}", hash(&c)?)]
            }
            Edit::Reset(c, mode) => args![
                "reset",
                match mode {
                    Reset::Soft => "--soft",
                    Reset::Mixed => "--mixed",
                    Reset::Hard => "--hard",
                },
                hash(&c)?,
                "--"
            ],
            Edit::Revert(c) => {
                let c = hash(&c)?;
                let parents = repo.read(args!["rev-list", "--parents", "-n1", c, "--"])?;
                let mut args = args!["revert", "--no-edit"];
                if text(&parents).split_whitespace().count() > 2 {
                    args.extend(args!["-m", "1"]);
                }
                args.push(c.into());
                args
            }
            Edit::CherryPick(commits) => {
                if commits.is_empty() {
                    return Err(Error::other("No commit is marked"));
                }
                let mut args = args!["cherry-pick"];
                for c in &commits {
                    args.push(hash(c)?.into())
                }
                args
            }
            Edit::Undo(expected) => {
                let now = repo.read(args![
                    "reflog",
                    "--no-show-signature",
                    "-n",
                    "1",
                    "--format=%gs"
                ])?;
                if text(&now).trim() != expected {
                    return Err(Error::other("The reflog changed. Refresh and try again"));
                }
                match undo_plan(&expected) {
                    Undo::Checkout(from) => {
                        args!["checkout", clean_ref(from.as_ref())?, "--"]
                    }
                    Undo::Soft => args!["reset", "--soft", "HEAD@{1}"],
                    Undo::Keep => args!["reset", "--keep", "HEAD@{1}"],
                }
            }
        };
        repo.write(args, None)
    }
}
