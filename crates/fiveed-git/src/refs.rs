//! Remote branches, tags, worktrees and submodules, plus merge, rebase and
//! the push variants.
//!
//! Every name passed to Git here comes from the repository (or, for a new
//! worktree, from the user). Names go through `clean_ref`, which refuses a
//! leading '-', and sit after `--` or `--end-of-options` where the command
//! honours it; paths always follow `--`.
use super::{
    Item, LOG_ONELINE, ListKind, Preview, Repository, Row, Snapshot, clean_ref, label, text,
};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Error},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub enum RefAction {
    /// `git branch -d` for a merged local branch.
    Delete(OsString),
    /// Switch to a local branch (`git switch --`).
    Switch(OsString),
    /// Create a branch at a base and switch to it (`git switch -c`).
    CreateBranch(String, OsString),
    /// Rename a local branch (`git branch -m`).
    Rename(OsString, String),
    /// `git fetch --all --prune`.
    Fetch,
    Pull,
    Push,
    /// `git branch -D`, after `-d` refused an unmerged branch.
    ForceDelete(OsString),
    /// Check out a local branch for a remote branch (`origin/name`): the
    /// local branch of that name if there is one, else a new tracking one.
    CheckoutRemote(OsString),
    /// Delete a remote branch (`origin/name`) on its remote.
    DeleteRemote(OsString),
    /// Check out a tag; the head is detached.
    CheckoutTag(OsString),
    DeleteTag(OsString),
    /// Merge a branch or remote branch into the current branch.
    Merge(OsString),
    /// Rebase the current branch onto a branch or remote branch.
    Rebase(OsString),
    /// Push the current branch to a remote and make it the upstream.
    PushNew(OsString, OsString),
    /// `git push --force-with-lease`.
    ForcePush,
    /// A new worktree at the path (relative to the repository root); Git
    /// names its new branch after the folder.
    AddWorktree(String),
    /// Remove a worktree; `true` also discards its uncommitted changes.
    RemoveWorktree(PathBuf, bool),
    /// `git submodule update --init` for one submodule.
    UpdateSubmodule(PathBuf),
}

/// Extra state read with each refresh.
#[derive(Clone, Debug, Default)]
pub struct Info {
    /// The checked out branch; `None` when the head is detached.
    pub branch: Option<OsString>,
    /// The upstream of the checked out branch, like `origin/main`.
    pub upstream: Option<String>,
    /// The remote of that upstream.
    pub upstream_remote: Option<OsString>,
    pub ahead: usize,
    pub behind: usize,
    /// The upstream branch was deleted on the remote.
    pub gone: bool,
    /// The names of the remotes, as `git remote` lists them.
    pub remotes: Vec<OsString>,
    /// The working tree of the repository this one is a submodule of.
    pub superproject: Option<PathBuf>,
    /// Submodules that are not initialized (no checkout yet).
    pub uninitialized: Vec<PathBuf>,
}
impl Info {
    /// Where a branch without an upstream is pushed: the upstream's remote,
    /// else the first remote.
    pub fn push_remote(&self) -> Option<&OsStr> {
        self.upstream_remote
            .as_deref()
            .or(self.remotes.first().map(OsString::as_os_str))
    }
    /// Split `origin/feature` into remote and branch, choosing the longest
    /// remote name that matches (remote names may hold '/').
    pub fn split_remote<'a>(&self, name: &'a OsStr) -> Option<(&'a OsStr, &'a OsStr)> {
        let bytes = name.as_bytes();
        self.remotes
            .iter()
            .map(|r| r.as_bytes())
            .filter(|r| bytes.len() > r.len() + 1 && bytes.starts_with(r) && bytes[r.len()] == b'/')
            .max_by_key(|r| r.len())
            .map(|r| {
                (
                    OsStr::from_bytes(&bytes[..r.len()]),
                    OsStr::from_bytes(&bytes[r.len() + 1..]),
                )
            })
    }
}

fn records(bytes: &[u8]) -> impl Iterator<Item = Vec<&[u8]>> {
    bytes
        .split(|&c| c == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| l.split(|&c| c == 0).collect())
}
fn field<'a>(f: &[&'a [u8]], i: usize) -> &'a [u8] {
    f.get(i).copied().unwrap_or_default()
}
/// A unix timestamp field; missing or malformed dates sort last.
fn unix(f: &[u8]) -> i64 {
    std::str::from_utf8(f)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}
/// "ahead 2, behind 1" into (2, 1).
fn track(t: &str) -> (usize, usize) {
    let mut ab = (0, 0);
    for part in t.split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") {
            ab.0 = n.parse().unwrap_or(0)
        } else if let Some(n) = part.strip_prefix("behind ") {
            ab.1 = n.parse().unwrap_or(0)
        }
    }
    ab
}

/// Called at the end of each refresh to add rows and fill `Info`.
pub(crate) fn read(repo: &Repository, state: &mut Snapshot) -> io::Result<()> {
    let mut info = Info::default();
    let remotes = repo.read(args!["remote"])?;
    info.remotes = remotes
        .split(|&c| c == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| OsStr::from_bytes(l).to_owned())
        .collect();

    let refs = repo.read(args![
        "for-each-ref",
        "--format=%(refname)%00%(HEAD)%00%(refname:strip=2)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(upstream:remotename)%00%(objectname:short)%00%(contents:subject)%00%(symref)%00%(committerdate:relative)%00%(creatordate:relative)%00%(committerdate:unix)%00%(creatordate:unix)",
        "refs/heads",
        "refs/remotes",
        "refs/tags"
    ])?;
    let mut branches: Vec<(bool, Vec<u8>, Row)> = vec![];
    let mut remotes: Vec<(i64, Vec<u8>, Row)> = vec![];
    let mut tags: Vec<(i64, Vec<u8>, Row)> = vec![];
    for f in records(&refs) {
        let full = field(&f, 0);
        let name = field(&f, 2);
        if name.is_empty() {
            continue;
        }
        if full.starts_with(b"refs/heads/") {
            let head = field(&f, 1) == b"*";
            let upstream = text(field(&f, 3));
            let tracking = text(field(&f, 4));
            if head {
                info.branch = Some(OsStr::from_bytes(name).to_owned());
                if !upstream.is_empty() {
                    info.upstream = Some(upstream.to_string());
                    let remote = field(&f, 5);
                    info.upstream_remote =
                        (!remote.is_empty()).then(|| OsStr::from_bytes(remote).to_owned());
                }
                info.gone = tracking == "gone";
                (info.ahead, info.behind) = track(&tracking);
            }
            let mut s = format!("{} {}", if head { '*' } else { ' ' }, text(name));
            if !upstream.is_empty() {
                s += &format!("  -> {upstream}");
                if !tracking.is_empty() {
                    s += &format!(" [{tracking}]");
                }
            }
            s += &format!("  {}  {}", text(field(&f, 6)), text(field(&f, 7)));
            let row = Row {
                label: label(&s),
                item: Item::Branch(OsStr::from_bytes(name).to_owned()),
                current: head,
            };
            branches.push((!head, full.to_vec(), row));
        } else if full.starts_with(b"refs/remotes/") {
            // `origin/HEAD` is a pointer to another remote branch.
            if !field(&f, 8).is_empty() || !name.contains(&b'/') {
                continue;
            }
            let row = Row {
                label: label(&format!(
                    "{}  {}  {}  {}",
                    text(name),
                    text(field(&f, 6)),
                    text(field(&f, 9)),
                    text(field(&f, 7))
                )),
                item: Item::Remote(OsStr::from_bytes(name).to_owned()),
                current: false,
            };
            remotes.push((unix(field(&f, 11)), full.to_vec(), row));
        } else if full.starts_with(b"refs/tags/") {
            let row = Row {
                label: label(&format!(
                    "{}  {}  {}  {}",
                    text(name),
                    text(field(&f, 6)),
                    text(field(&f, 10)),
                    text(field(&f, 7))
                )),
                item: Item::Tag(OsStr::from_bytes(name).to_owned()),
                current: false,
            };
            tags.push((unix(field(&f, 12)), full.to_vec(), row));
        }
    }
    branches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    state.lists[ListKind::Branches] = branches.into_iter().map(|(_, _, row)| row).collect();
    remotes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    state.lists[ListKind::Remotes] = remotes.into_iter().map(|(_, _, row)| row).collect();
    tags.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    state.lists[ListKind::Tags] = tags.into_iter().map(|(_, _, row)| row).collect();

    if let Some(branch) = &info.branch
        && !state.unborn
        && let Some(row) = state.lists[ListKind::Status].first_mut()
    {
        let name = branch.to_string_lossy();
        let summary = match &info.upstream {
            None => format!("{name}  (no upstream)"),
            Some(up) if info.gone => format!("{name} -> {up}  (gone)"),
            Some(up) if info.ahead + info.behind > 0 => format!(
                "{name} -> {up}  (ahead {}, behind {})",
                info.ahead, info.behind
            ),
            Some(up) => format!("{name} -> {up}"),
        };
        row.label = label(&summary);
    }

    // Worktrees, submodules and the superproject are optional extras: a
    // failure here leaves their list empty instead of failing the refresh.
    if let Ok(list) = repo.read(args!["worktree", "list", "--porcelain", "-z"]) {
        state.lists[ListKind::Worktrees] = worktrees(&list, &state.root);
    }
    if repo.root.join(".gitmodules").exists()
        && let Ok(status) = repo.read(args!["submodule", "status"])
    {
        for line in status.split(|&c| c == b'\n').filter(|l| l.len() > 2) {
            let (row, uninitialized) = submodule(line);
            if let Some(row) = row {
                if uninitialized && let Item::Submodule(p) = &row.item {
                    info.uninitialized.push(p.clone())
                }
                state.lists[ListKind::Submodules].push(row)
            }
        }
    }
    state.refs = info;
    Ok(())
}

/// Rows from `git worktree list --porcelain -z`.
fn worktrees(bytes: &[u8], root: &Path) -> Vec<Row> {
    let mut rows = vec![];
    let mut current: Option<(PathBuf, String, String, &str)> = None;
    let mut finish = |c: Option<(PathBuf, String, String, &str)>| {
        if let Some((path, hash, head, mark)) = c {
            let current = path == root;
            let star = if current { '*' } else { ' ' };
            let mut s = format!("{star} {}  {head}  {hash}", path.display());
            if !mark.is_empty() {
                s += &format!("  {mark}")
            }
            rows.push(Row {
                label: label(&s),
                item: Item::Worktree(path),
                current,
            })
        }
    };
    for f in bytes.split(|&c| c == 0) {
        if let Some(path) = f.strip_prefix(b"worktree ") {
            finish(current.take());
            current = Some((
                PathBuf::from(OsStr::from_bytes(path)),
                String::new(),
                String::new(),
                "",
            ));
            continue;
        }
        let Some(c) = &mut current else { continue };
        if let Some(h) = f.strip_prefix(b"HEAD ") {
            c.1 = text(&h[..h.len().min(7)]).into_owned()
        } else if let Some(b) = f.strip_prefix(b"branch ") {
            c.2 = text(b.strip_prefix(b"refs/heads/").unwrap_or(b)).into_owned()
        } else if f == b"detached" {
            c.2 = "(detached)".into()
        } else if f == b"bare" {
            c.2 = "(bare)".into()
        } else if f.starts_with(b"locked") {
            c.3 = "locked"
        } else if f.starts_with(b"prunable") {
            c.3 = "missing"
        }
    }
    finish(current);
    rows
}

/// A row from one line of `git submodule status`, and whether the submodule
/// is not initialized.
fn submodule(line: &[u8]) -> (Option<Row>, bool) {
    let state = line[0];
    let rest = &line[1..];
    let Some(space) = rest.iter().position(|&c| c == b' ') else {
        return (None, false);
    };
    let hash = &rest[..space.min(7)];
    let mut path = &rest[space + 1..];
    let mut described: &[u8] = b"";
    if path.ends_with(b")")
        && let Some(open) = path.windows(2).rposition(|w| w == b" (")
    {
        described = &path[open + 2..path.len() - 1];
        path = &path[..open];
    }
    let mark = match state {
        b'-' => "  not initialized",
        b'+' => "  modified",
        b'U' => "  conflict",
        _ => "",
    };
    let s = format!("{} {} {}{mark}", text(path), text(hash), text(described));
    let row = Row {
        label: label(&s),
        item: Item::Submodule(PathBuf::from(OsStr::from_bytes(path))),
        current: false,
    };
    (Some(row), state == b'-')
}

impl RefAction {
    pub(crate) fn run(self, repo: &Repository, state: &Snapshot) -> io::Result<String> {
        let args = match self {
            RefAction::Delete(b) => args!["branch", "-d", "--", clean_ref(&b)?],
            RefAction::Switch(b) => args!["switch", "--", clean_ref(&b)?],
            RefAction::CreateBranch(name, base) => {
                args!["switch", "-c", clean_ref(name.as_ref())?, clean_ref(&base)?]
            }
            RefAction::Rename(old, new) => args![
                "branch",
                "-m",
                "--",
                clean_ref(&old)?,
                clean_ref(new.as_ref())?
            ],
            RefAction::Fetch => args!["fetch", "--all", "--prune"],
            RefAction::Pull => args!["pull"],
            RefAction::Push => args!["push"],
            RefAction::ForceDelete(b) => args!["branch", "-D", "--", clean_ref(&b)?],
            RefAction::CheckoutRemote(name) => {
                clean_ref(&name)?;
                let (_, short) = state
                    .refs
                    .split_remote(&name)
                    .ok_or_else(|| Error::other("Not a remote branch"))?;
                let local = state.lists[ListKind::Branches]
                    .iter()
                    .any(|r| matches!(&r.item, Item::Branch(b) if b == short));
                if local {
                    args!["switch", "--", clean_ref(short)?]
                } else {
                    args!["switch", "--track", "--", &name]
                }
            }
            RefAction::DeleteRemote(name) => {
                let (remote, branch) = state
                    .refs
                    .split_remote(&name)
                    .ok_or_else(|| Error::other("Not a remote branch"))?;
                let mut target = OsString::from("refs/heads/");
                target.push(clean_ref(branch)?);
                args!["push", "--delete", "--", clean_ref(remote)?, target]
            }
            RefAction::CheckoutTag(tag) => {
                let mut target = OsString::from("refs/tags/");
                target.push(clean_ref(&tag)?);
                args!["checkout", "--detach", target, "--"]
            }
            RefAction::DeleteTag(tag) => args!["tag", "-d", "--", clean_ref(&tag)?],
            RefAction::Merge(name) => {
                args!["merge", "--no-edit", "--end-of-options", clean_ref(&name)?]
            }
            RefAction::Rebase(name) => args!["rebase", "--end-of-options", clean_ref(&name)?],
            RefAction::PushNew(remote, branch) => {
                // Prefix the source so a branch named `+foo` cannot be
                // read as a force-push refspec.
                let mut source = OsString::from("refs/heads/");
                source.push(clean_ref(&branch)?);
                args!["push", "--set-upstream", "--", clean_ref(&remote)?, source]
            }
            RefAction::ForcePush => args!["push", "--force-with-lease"],
            RefAction::AddWorktree(path) => {
                let path = path.trim();
                if path.is_empty() || path.trim_end_matches('/') == ".." {
                    return Err(Error::other("Type the folder of the new worktree"));
                }
                // Git names the new branch after the folder and passes it on
                // to `git branch`, so neither may look like an option.
                let folder = Path::new(path).file_name().unwrap_or_default();
                if path.starts_with('-') || folder.as_bytes().starts_with(b"-") {
                    return Err(Error::other(
                        "5ed does not pass git a name that starts with '-'",
                    ));
                }
                args!["worktree", "add", "--", path]
            }
            RefAction::RemoveWorktree(path, force) => {
                if path == state.root {
                    return Err(Error::other(
                        "The panel is in that worktree. Switch to another one first",
                    ));
                }
                if !state.lists[ListKind::Worktrees]
                    .iter()
                    .any(|r| matches!(&r.item, Item::Worktree(p) if *p == path))
                {
                    return Err(Error::other(
                        "Worktree changed. Refresh and select it again.",
                    ));
                }
                let mut args = args!["worktree", "remove"];
                if force {
                    args.push("--force".into())
                }
                args.extend(args!["--", path]);
                args
            }
            RefAction::UpdateSubmodule(path) => {
                args!["submodule", "update", "--init", "--", path]
            }
        };
        repo.write(args, None)
    }
}

/// `git status --short --branch` run in another working tree, under a
/// heading; an error becomes text instead of failing the preview.
fn status_at(repo: &Repository, dir: &Path, heading: String) -> Vec<u8> {
    let mut out = heading.into_bytes();
    out.extend_from_slice(b"\n\n");
    let args: [OsString; 3] = ["status".into(), "--short".into(), "--branch".into()];
    match repo.runner.run(dir, &args, None, false) {
        Ok(r) if r.status == 0 => out.extend_from_slice(&r.bytes),
        Ok(r) => out.extend_from_slice(format!("git: {}\n", r.error).as_bytes()),
        Err(e) => out.extend_from_slice(format!("git: {e}\n").as_bytes()),
    }
    out
}

/// Text for the preview pane of a remote branch, tag, worktree or submodule.
pub(crate) fn preview(repo: &Repository, item: &Item) -> io::Result<Preview> {
    let work = match item {
        Item::Remote(name) | Item::Tag(name) => {
            let mut target = OsString::from(if matches!(item, Item::Tag(_)) {
                "refs/tags/"
            } else {
                "refs/remotes/"
            });
            target.push(clean_ref(name)?);
            let mut cmd = args!["log"];
            cmd.extend(LOG_ONELINE.map(OsString::from));
            cmd.push("--end-of-options".into());
            cmd.push(target);
            cmd.push("--".into());
            repo.read(cmd)?
        }
        Item::Worktree(path) => status_at(repo, path, format!("Worktree {}", path.display())),
        Item::Submodule(path) => {
            let dir = repo.root.join(path);
            if !dir.join(".git").exists() {
                format!(
                    "{}\nNot initialized. Press u to fetch and check out its commit.\n",
                    path.display()
                )
                .into_bytes()
            } else {
                status_at(repo, &dir, format!("Submodule {}", path.display()))
            }
        }
        _ => vec![],
    };
    Ok(Preview::from_work(work))
}
