//! Remote branches, tags, worktrees and submodules, plus merge, rebase and
//! the push variants.
//!
//! Every name passed to Git here comes from the repository (or, for a new
//! worktree, from the user). Names go through `clean_ref`, which refuses a
//! leading '-', and sit after `--` or `--end-of-options` where the command
//! honours it; paths always follow `--`.
use super::{Item, ListKind, Preview, Repository, Row, Snapshot, clean_ref, label, text};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Error},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub enum RefAction {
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

    let heads = repo.read(args![
        "for-each-ref",
        "--sort=-HEAD",
        "--format=%(HEAD)%00%(refname:strip=2)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(upstream:remotename)%00%(objectname:short)%00%(contents:subject)",
        "refs/heads"
    ])?;
    let mut branches = vec![];
    for f in records(&heads) {
        let name = field(&f, 1);
        if name.is_empty() {
            continue;
        }
        let head = field(&f, 0) == b"*";
        let upstream = text(field(&f, 2));
        let tracking = text(field(&f, 3));
        if head {
            info.branch = Some(OsStr::from_bytes(name).to_owned());
            if !upstream.is_empty() {
                info.upstream = Some(upstream.clone());
                let remote = field(&f, 4);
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
        s += &format!("  {}  {}", text(field(&f, 5)), text(field(&f, 6)));
        branches.push(Row {
            label: label(s),
            item: Item::Branch(OsStr::from_bytes(name).to_owned()),
            current: head,
        });
    }
    state.lists[ListKind::Branches] = branches;

    if let Some(branch) = &info.branch
        && !state.unborn
        && let Some(row) = state.lists[ListKind::Status].first_mut()
    {
        let name = branch.to_string_lossy();
        row.label = label(match &info.upstream {
            None => format!("{name}  (no upstream)"),
            Some(up) if info.gone => format!("{name} -> {up}  (gone)"),
            Some(up) if info.ahead + info.behind > 0 => format!(
                "{name} -> {up}  (ahead {}, behind {})",
                info.ahead, info.behind
            ),
            Some(up) => format!("{name} -> {up}"),
        });
    }

    let remote = repo.read(args![
        "for-each-ref",
        "--sort=-committerdate",
        "--format=%(refname:strip=2)%00%(symref)%00%(objectname:short)%00%(committerdate:relative)%00%(contents:subject)",
        "refs/remotes"
    ])?;
    for f in records(&remote) {
        let name = field(&f, 0);
        // `origin/HEAD` is a pointer to another remote branch.
        if name.is_empty() || !field(&f, 1).is_empty() || !name.contains(&b'/') {
            continue;
        }
        state.lists[ListKind::Remotes].push(Row {
            label: label(format!(
                "{}  {}  {}  {}",
                text(name),
                text(field(&f, 2)),
                text(field(&f, 3)),
                text(field(&f, 4))
            )),
            item: Item::Remote(OsStr::from_bytes(name).to_owned()),
            current: false,
        });
    }

    let tags = repo.read(args![
        "for-each-ref",
        "--sort=-creatordate",
        "--format=%(refname:strip=2)%00%(objectname:short)%00%(creatordate:relative)%00%(contents:subject)",
        "refs/tags"
    ])?;
    for f in records(&tags) {
        let name = field(&f, 0);
        if name.is_empty() {
            continue;
        }
        state.lists[ListKind::Tags].push(Row {
            label: label(format!(
                "{}  {}  {}  {}",
                text(name),
                text(field(&f, 1)),
                text(field(&f, 2)),
                text(field(&f, 3))
            )),
            item: Item::Tag(OsStr::from_bytes(name).to_owned()),
            current: false,
        });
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
    if let Ok(path) = repo.read(args!["rev-parse", "--show-superproject-working-tree"]) {
        let path = path.strip_suffix(b"\n").unwrap_or(&path);
        if !path.is_empty() {
            info.superproject = Some(PathBuf::from(OsStr::from_bytes(path)))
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
                label: label(s),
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
            c.1 = text(&h[..h.len().min(7)])
        } else if let Some(b) = f.strip_prefix(b"branch ") {
            c.2 = text(b.strip_prefix(b"refs/heads/").unwrap_or(b))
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
        label: label(s),
        item: Item::Submodule(PathBuf::from(OsStr::from_bytes(path))),
        current: false,
    };
    (Some(row), state == b'-')
}

impl RefAction {
    pub(crate) fn run(self, repo: &Repository, state: &Snapshot) -> io::Result<String> {
        let args = match self {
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
            repo.read(args![
                "log",
                "--no-show-signature",
                "--oneline",
                "-50",
                "--end-of-options",
                target,
                "--"
            ])?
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
    Ok(Preview {
        work,
        staged: vec![],
    })
}
