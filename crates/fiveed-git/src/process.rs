//! Bounded, cancellable Git CLI transport. No shell expansion or editor prompts.
//!
//! Reads stop as soon as their task is cancelled. Writes run to the end,
//! except network writes (fetch, pull, push): those get SIGTERM on their
//! process group, so Git can remove its lock files, and SIGKILL after a grace
//! period. A local write is never interrupted half way.
use fiveed_proc::{Group, host};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{OFlags, fcntl_setfl},
    io::Errno,
    process::Signal,
};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read, Seek, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
        net::UnixStream,
        process::CommandExt,
    },
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

type FilterOverrides = Arc<Vec<(OsString, OsString)>>;

/// Typed failure causes from the Git process runner. These are embedded in the
/// returned `io::Error` so callers can match the cause without comparing
/// human-readable messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitError {
    /// The user cancelled the running command.
    Cancelled,
    /// The command exceeded its time limit.
    TimedOut,
    /// The command exceeded its stdout or stderr byte limit.
    OutputLimit,
}
impl GitError {
    fn into_io(self) -> io::Error {
        match self {
            Self::TimedOut => io::Error::new(io::ErrorKind::TimedOut, self),
            Self::Cancelled | Self::OutputLimit => io::Error::other(self),
        }
    }
    /// Recover the typed Git failure cause from an `io::Error`, if it has one.
    pub fn from_io(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref::<Self>().copied()
    }
}
impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "Cancelled",
            Self::TimedOut => "Git timed out",
            Self::OutputLimit => "Git output exceeds limit",
        })
    }
}
impl std::error::Error for GitError {}

/// Whether `error` came from cancelling a Git command.
pub fn is_cancelled(error: &io::Error) -> bool {
    GitError::from_io(error) == Some(GitError::Cancelled)
}

pub(crate) struct Runner {
    pub cancel: Arc<AtomicBool>,
    /// The write running now (or last), for the panel's footer and log.
    pub running: Arc<Mutex<Option<Running>>>,
    /// Wakes `exec` from `poll` when a task is cancelled.
    wake: Option<Arc<UnixStream>>,
}

/// A file's identity at the time filter overrides were discovered. Any
/// rewrite of the repository config, worktree config or `.gitmodules`
/// invalidates the shared cache; ctime and inode catch same-size rewrites.
#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    len: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    ino: u64,
}

struct CachedFilters {
    overrides: FilterOverrides,
    paths: Vec<PathBuf>,
    stamps: Vec<(PathBuf, Option<Stamp>)>,
}

/// Filter overrides shared by every task, keyed by repository root and
/// revalidated against the config files' metadata on each lookup.
fn filter_cache() -> &'static Mutex<HashMap<PathBuf, CachedFilters>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedFilters>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some(Stamp {
        len: meta.len(),
        mtime: (meta.mtime(), meta.mtime_nsec()),
        ctime: (meta.ctime(), meta.ctime_nsec()),
        ino: meta.ino(),
    })
}

fn file_stamps(paths: &[PathBuf]) -> Vec<(PathBuf, Option<Stamp>)> {
    paths
        .iter()
        .map(|path| (path.clone(), stamp(path)))
        .collect()
}

/// Config files Git consults for repository and per-worktree filters, plus
/// `.gitmodules` for the submodule list. Handles a linked worktree whose
/// `.git` is a `gitdir:` file and its `commondir`.
fn filter_config_paths(dir: &Path) -> Vec<PathBuf> {
    let mut paths = vec![dir.join(".gitmodules")];
    let dotgit = dir.join(".git");
    let gitdir = if dotgit.is_dir() {
        Some(dotgit)
    } else {
        fs::read_to_string(&dotgit).ok().and_then(|s| {
            let raw = s.trim().strip_prefix("gitdir:")?.trim();
            let p = PathBuf::from(raw);
            Some(if p.is_absolute() { p } else { dir.join(p) })
        })
    };
    if let Some(gitdir) = gitdir {
        paths.push(gitdir.join("config"));
        paths.push(gitdir.join("config.worktree"));
        if let Ok(common) = fs::read_to_string(gitdir.join("commondir")) {
            let common = PathBuf::from(common.trim());
            let common = if common.is_absolute() {
                common
            } else {
                gitdir.join(common)
            };
            paths.push(common.join("config"));
        }
    }
    paths.sort();
    paths.dedup();
    paths
}
/// A write command a task runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// "git fetch", "git commit", ...
    pub command: String,
    /// Escape may stop it (network commands only).
    pub cancellable: bool,
}
/// Network writes, which may hang on a remote and are safe to stop.
pub(crate) fn cancellable(name: &str) -> bool {
    matches!(name, "fetch" | "pull" | "push")
}
/// Captured output and exit status of a bounded Git command.
#[derive(Debug)]
pub struct Output {
    pub bytes: Vec<u8>,
    pub status: i32,
    pub error: String,
}
/// How long a killed process group gets to exit after SIGTERM before SIGKILL.
const TERM_GRACE: Duration = Duration::from_millis(100);

/// Owns a child in its own process group and guarantees that the whole group
/// is terminated and the child reaped if the runner returns early.
struct Guard {
    child: Child,
    group: Group,
    finished: bool,
}
impl Guard {
    fn new(child: Child) -> Self {
        let group = Group::new(&child);
        Self {
            child,
            group,
            finished: false,
        }
    }
    fn kill_group(&self) {
        self.group.signal(Signal::KILL);
    }
    /// SIGTERM the group, wait up to `grace` for the leader, then SIGKILL the
    /// whole group and reap the leader.
    fn terminate(&mut self, grace: Duration) {
        if self.finished {
            return;
        }
        self.group.terminate(&mut self.child, Signal::TERM, grace);
        self.finished = true;
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.finished {
            self.terminate(TERM_GRACE);
        }
    }
}

/// Read what is available now without blocking. Returns whether the stream
/// is still open (not at end of file).
fn drain(
    stream: &mut impl Read,
    bytes: &mut Vec<u8>,
    limit: usize,
    buf: &mut [u8],
) -> io::Result<bool> {
    loop {
        match stream.read(buf) {
            Ok(0) => return Ok(false),
            Ok(n) => {
                if n > limit.saturating_sub(bytes.len()) {
                    return Err(GitError::OutputLimit.into_io());
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}
/// Drain the cancellation wake socket; returns whether it is still open.
fn drain_wake(wake: &UnixStream) -> bool {
    let mut buf = [0; 64];
    let mut stream = wake;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return false,
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
}
fn git_command(
    dir: &Path,
    vars: &[(OsString, OsString)],
    host: bool,
    args: &[OsString],
) -> Command {
    let mut cmd = if host {
        // The host command does not inherit this process's environment,
        // so every variable travels as an `--env=` argument.
        let options: Vec<OsString> = vars.iter().map(|(k, v)| host::env_arg(k, v)).collect();
        host::host_command(OsStr::new("git"), &options)
    } else {
        let mut c = Command::new("git");
        c.envs(vars.iter().map(|(k, v)| (k, v)));
        c
    };
    cmd.current_dir(dir)
        .process_group(0)
        .args([
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "color.ui=false",
            "-c",
            "log.showSignature=false",
        ])
        .args(args);
    cmd
}

/// Overrides that neutralize one repository-configured filter driver.
const FILTER_KEYS: [(&str, &str); 4] = [
    ("process", ""),
    ("clean", "cat"),
    ("smudge", "cat"),
    ("required", "false"),
];

/// Environment configuration entries (`GIT_CONFIG_COUNT` and friends)
/// rather than `-c KEY=VALUE`, which cannot carry a filter name containing
/// `=` (git splits `-c` at the first `=`).
fn filter_env(names: &[OsString]) -> Vec<(OsString, OsString)> {
    let count = names.len() * FILTER_KEYS.len();
    if count == 0 {
        return vec![];
    }
    let mut out = Vec::with_capacity(1 + count * 2);
    out.push(("GIT_CONFIG_COUNT".into(), OsString::from(count.to_string())));
    let mut index = 0;
    for name in names {
        for (key, value) in FILTER_KEYS {
            let mut full = Vec::with_capacity(7 + name.len() + key.len());
            full.extend_from_slice(b"filter.");
            full.extend_from_slice(name.as_bytes());
            full.push(b'.');
            full.extend_from_slice(key.as_bytes());
            out.push((
                OsString::from(format!("GIT_CONFIG_KEY_{index}")),
                OsString::from_vec(full),
            ));
            out.push((
                OsString::from(format!("GIT_CONFIG_VALUE_{index}")),
                OsString::from(value),
            ));
            index += 1;
        }
    }
    out
}

/// Names from `git config --show-scope --null --name-only --get-regexp`,
/// keeping only repository-local and per-worktree entries (including the
/// files they include); user/system filters stay in force.
fn filter_names(output: &[u8]) -> Vec<OsString> {
    let mut fields = output.split(|&b| b == 0);
    let mut names: Vec<OsString> = Vec::new();
    while let Some(scope) = fields.next() {
        let Some(key) = fields.next() else {
            break;
        };
        if scope != b"local" && scope != b"worktree" {
            continue;
        }
        let Some(rest) = key.strip_prefix(b"filter.") else {
            continue;
        };
        let Some(dot) = rest.iter().rposition(|&b| b == b'.') else {
            continue;
        };
        let name = &rest[..dot];
        if !name.is_empty() && !names.iter().any(|n| n.as_bytes() == name) {
            names.push(OsString::from_vec(name.to_vec()));
        }
    }
    names
}

struct Exec<'a> {
    input: Option<&'a [u8]>,
    timeout: Duration,
    limit: usize,
    stoppable: bool,
    write: bool,
    cancel: Option<&'a AtomicBool>,
    wake: Option<&'a UnixStream>,
}

/// Run an explicit command with bounded stdout/stderr and a timeout. The
/// command runs in its own process group; on timeout, output overflow, read
/// failure or drop, SIGTERM/SIGKILL the whole group and reap the child. Pipes
/// are non-blocking and drained by the poll loop, so no reader thread can leak.
pub fn run_bounded(cmd: Command, timeout: Duration, limit: usize) -> io::Result<Output> {
    run_exec(
        cmd,
        Exec {
            input: None,
            timeout,
            limit,
            stoppable: false,
            write: false,
            cancel: None,
            wake: None,
        },
    )
}

fn run_exec(mut cmd: Command, opts: Exec<'_>) -> io::Result<Output> {
    cmd.process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(data) = opts.input {
        let mut file = tempfile::tempfile()?;
        file.write_all(data)?;
        file.rewind()?;
        cmd.stdin(file);
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut guard = Guard::new(cmd.spawn()?);
    let mut stdout = guard
        .child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing command stdout pipe"))?;
    let mut stderr = guard
        .child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("Missing command stderr pipe"))?;
    // The standard library opens Command pipe ends with close-on-exec, so
    // children do not inherit the parent's read handles.
    fcntl_setfl(&stdout, OFlags::NONBLOCK)?;
    fcntl_setfl(&stderr, OFlags::NONBLOCK)?;
    let mut bytes = vec![];
    let mut error = vec![];
    let mut buf = [0; 16384];
    let deadline = Instant::now() + opts.timeout;
    let mut grace: Option<Instant> = None;
    let mut out_open = true;
    let mut err_open = true;
    let mut wake_open = opts.wake.is_some();
    loop {
        match drain(&mut stdout, &mut bytes, opts.limit, &mut buf) {
            Ok(open) => out_open &= open,
            Err(e) => {
                guard.terminate(Duration::ZERO);
                return Err(e);
            }
        }
        match drain(&mut stderr, &mut error, 1 << 20, &mut buf) {
            Ok(open) => err_open &= open,
            Err(e) => {
                guard.terminate(Duration::ZERO);
                return Err(e);
            }
        }
        let status = match guard.child.try_wait() {
            Ok(status) => status,
            Err(e) => {
                guard.terminate(Duration::ZERO);
                return Err(e);
            }
        };
        if let Some(status) = status {
            let stopping = grace.is_some();
            if out_open {
                match drain(&mut stdout, &mut bytes, opts.limit, &mut buf) {
                    Ok(open) => out_open = open,
                    Err(e) => {
                        guard.kill_group();
                        guard.finished = true;
                        return Err(e);
                    }
                }
            }
            if err_open {
                match drain(&mut stderr, &mut error, 1 << 20, &mut buf) {
                    Ok(open) => err_open = open,
                    Err(e) => {
                        guard.kill_group();
                        guard.finished = true;
                        return Err(e);
                    }
                }
            }
            if stopping || out_open || err_open {
                // Cancellation was requested, or a grandchild inherited the
                // pipes and kept them open after the direct child exited. Do
                // not wait for EOF; kill the remaining group instead.
                guard.kill_group();
            }
            guard.finished = true;
            if stopping {
                return Err(GitError::Cancelled.into_io());
            }
            return Ok(Output {
                bytes,
                status: status.code().unwrap_or(-1),
                error: String::from_utf8_lossy(&error).trim().to_owned(),
            });
        }
        let now = Instant::now();
        if now >= deadline {
            guard.terminate(TERM_GRACE);
            return Err(GitError::TimedOut.into_io());
        }
        if opts.stoppable && opts.cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
            if !opts.write {
                guard.terminate(Duration::ZERO);
                return Err(GitError::Cancelled.into_io());
            }
            match grace {
                None => {
                    guard.group.signal(Signal::TERM);
                    grace = Some(now + Duration::from_secs(3));
                }
                // The guard kills what is left.
                Some(t) if now >= t => {
                    guard.terminate(Duration::ZERO);
                    return Err(GitError::Cancelled.into_io());
                }
                Some(_) => (),
            }
        }
        let mut until = deadline;
        if let Some(t) = grace
            && t < until
        {
            until = t;
        }
        // Wake immediately on output, EOF or cancellation; the short cap
        // still notices a child that exits while a grandchild holds its
        // pipes open.
        let wait = until
            .saturating_duration_since(now)
            .min(Duration::from_millis(20));
        let ts: Timespec = Timespec::try_from(wait).map_err(io::Error::other)?;
        let mut fds = Vec::with_capacity(3);
        if out_open {
            fds.push(PollFd::new(&stdout, PollFlags::IN));
        }
        if err_open {
            fds.push(PollFd::new(&stderr, PollFlags::IN));
        }
        if wake_open && let Some(wake) = opts.wake {
            fds.push(PollFd::new(wake, PollFlags::IN));
        }
        if fds.is_empty() {
            thread::sleep(wait);
        } else {
            match poll(&mut fds, Some(&ts)) {
                Ok(_) => (),
                Err(Errno::INTR) => (),
                Err(e) => {
                    guard.terminate(Duration::ZERO);
                    return Err(e.into());
                }
            }
        }
        if wake_open && let Some(wake) = opts.wake {
            wake_open = drain_wake(wake);
        }
    }
}

impl Runner {
    pub(crate) fn new(
        cancel: Arc<AtomicBool>,
        running: Arc<Mutex<Option<Running>>>,
    ) -> (Self, Option<UnixStream>) {
        let pair = UnixStream::pair().ok().map(|(read, write)| {
            let _ = read.set_nonblocking(true);
            let _ = write.set_nonblocking(true);
            (Arc::new(read), write)
        });
        let (wake, signal) = match pair {
            Some((read, write)) => (Some(read), Some(write)),
            None => (None, None),
        };
        (
            Self {
                cancel,
                running,
                wake,
            },
            signal,
        )
    }

    /// Config environment overrides for every filter driver configured in
    /// the repository's local or per-worktree config (including the files
    /// they include) and in initialized submodules' local or per-worktree
    /// configs. Read-only commands must not run repository-configured
    /// clean/smudge/process commands: a hostile `.gitattributes` plus
    /// `.git/config` otherwise executes them during `status` or `diff`,
    /// merely by opening the panel. Environment config entries are inherited
    /// by git processes git itself spawns inside submodules. Explicit writes
    /// keep the repository's filters (documented residual). The cache is
    /// shared across tasks and revalidated whenever any config file changes.
    fn filter_vars(
        &self,
        dir: &Path,
        host: bool,
        vars: &[(OsString, OsString)],
    ) -> io::Result<FilterOverrides> {
        let cached = filter_cache().lock().ok().and_then(|cache| {
            cache.get(dir).map(|entry| {
                (
                    entry.overrides.clone(),
                    entry.paths.clone(),
                    entry.stamps.clone(),
                )
            })
        });
        if let Some((overrides, paths, stamps)) = cached
            && file_stamps(&paths) == stamps
        {
            return Ok(overrides);
        }
        let query: Vec<OsString> = [
            "config",
            "--includes",
            "--show-scope",
            "--null",
            "--name-only",
            "--get-regexp",
            "^filter\\.",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let mut names = self.local_filter_names(dir, host, vars, &query)?;
        let mut paths = filter_config_paths(dir);
        for sub_dir in self.initialized_submodules(dir, host, vars) {
            if let Ok(sub_names) = self.local_filter_names(&sub_dir, host, vars, &query) {
                for name in sub_names {
                    if !names.iter().any(|n| n.as_bytes() == name.as_bytes()) {
                        names.push(name);
                    }
                }
            }
            paths.extend(filter_config_paths(&sub_dir));
        }
        paths.sort();
        paths.dedup();
        let overrides = Arc::new(filter_env(&names));
        let stamps = file_stamps(&paths);
        if let Ok(mut cache) = filter_cache().lock() {
            cache.insert(
                dir.to_owned(),
                CachedFilters {
                    overrides: overrides.clone(),
                    paths,
                    stamps,
                },
            );
        }
        Ok(overrides)
    }

    fn local_filter_names(
        &self,
        dir: &Path,
        host: bool,
        vars: &[(OsString, OsString)],
        query: &[OsString],
    ) -> io::Result<Vec<OsString>> {
        let cmd = git_command(dir, vars, host, query);
        let out = self.exec(cmd, None, Duration::from_secs(5), 1 << 20, true, false)?;
        // Exit 1 means no matching keys; other failures (for example not
        // a repository or a config Git itself cannot parse) leave the
        // main command to fail without running any filter either.
        Ok(if out.status == 0 {
            filter_names(&out.bytes)
        } else {
            vec![]
        })
    }

    /// Initialized submodule working directories listed in `.gitmodules`,
    /// without invoking git subcommands that could touch submodule filters.
    fn initialized_submodules(
        &self,
        dir: &Path,
        host: bool,
        vars: &[(OsString, OsString)],
    ) -> Vec<PathBuf> {
        const MAX_SUBMODULES: usize = 64;
        if !dir.join(".gitmodules").exists() {
            return vec![];
        }
        let query: Vec<OsString> = [
            "config",
            "--file",
            ".gitmodules",
            "--no-includes",
            "--null",
            "--get-regexp",
            "^submodule\\..*\\.path$",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let cmd = git_command(dir, vars, host, &query);
        let Ok(out) = self.exec(cmd, None, Duration::from_secs(5), 1 << 20, true, false) else {
            return vec![];
        };
        if out.status != 0 {
            return vec![];
        }
        let mut dirs = Vec::new();
        for record in out.bytes.split(|&b| b == 0) {
            if dirs.len() >= MAX_SUBMODULES {
                break;
            }
            let Some(nl) = record.iter().position(|&b| b == b'\n') else {
                continue;
            };
            let rel = Path::new(OsStr::from_bytes(&record[nl + 1..]));
            // `.gitmodules` is untrusted: never leave the repository root.
            if rel.as_os_str().is_empty()
                || !rel
                    .components()
                    .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            {
                continue;
            }
            let sub_dir = dir.join(rel);
            if sub_dir.is_dir() && sub_dir.join(".git").exists() {
                dirs.push(sub_dir);
            }
        }
        dirs
    }

    fn exec(
        &self,
        cmd: Command,
        input: Option<&[u8]>,
        timeout: Duration,
        limit: usize,
        stoppable: bool,
        write: bool,
    ) -> io::Result<Output> {
        run_exec(
            cmd,
            Exec {
                input,
                timeout,
                limit,
                stoppable,
                write,
                cancel: Some(&self.cancel),
                wake: self.wake.as_deref(),
            },
        )
    }

    pub fn run(
        &self,
        dir: &Path,
        args: &[OsString],
        input: Option<&[u8]>,
        write: bool,
    ) -> io::Result<Output> {
        self.run_with(dir, args, input, write, &[])
    }
    /// `run` with extra environment variables, set after the defaults so
    /// they can replace them (history editing sets the editors).
    pub fn run_with(
        &self,
        dir: &Path,
        args: &[OsString],
        input: Option<&[u8]>,
        write: bool,
        env: &[(&str, &OsStr)],
    ) -> io::Result<Output> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(GitError::Cancelled.into_io());
        }
        let Some(first) = args.first() else {
            return Err(io::Error::other("Missing Git command"));
        };
        let name = first.to_str().unwrap_or_default();
        let stoppable = !write || cancellable(name);
        if write && let Ok(mut running) = self.running.lock() {
            *running = Some(Running {
                command: format!("git {name}"),
                cancellable: cancellable(name),
            });
        }
        let timeout = match name {
            "push" | "pull" | "fetch" | "submodule" => 120,
            _ if write => 60,
            "status" => 10,
            _ => 5,
        };
        let limit = if matches!(name, "diff" | "show") {
            2 << 20
        } else {
            16 << 20
        };
        let mut vars: Vec<(OsString, OsString)> = [
            ("LC_ALL", "C"),
            ("GIT_EDITOR", "true"),
            ("GIT_SEQUENCE_EDITOR", "true"),
            ("GIT_MERGE_AUTOEDIT", "no"),
            ("GIT_PAGER", "cat"),
            ("GIT_TERMINAL_PROMPT", "0"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        if !write {
            vars.push(("GIT_OPTIONAL_LOCKS".into(), "0".into()));
        }
        vars.extend(env.iter().map(|(k, v)| ((*k).into(), (*v).to_owned())));
        let host = host::current_host_mode();
        if !write {
            let overrides = self.filter_vars(dir, host, &vars)?;
            vars.extend(overrides.iter().cloned());
        }
        let cmd = if write {
            git_command(dir, &vars, host, args)
        } else {
            // `-c` values are exported in GIT_CONFIG_PARAMETERS and inherited
            // by inner `git diff` processes spawned for submodule gitlinks;
            // `short` prevents those from running submodule external diff
            // drivers or textconv commands.
            let mut read_args = Vec::with_capacity(args.len() + 2);
            read_args.push(OsString::from("-c"));
            read_args.push(OsString::from("diff.submodule=short"));
            read_args.extend_from_slice(args);
            git_command(dir, &vars, host, &read_args)
        };
        self.exec(
            cmd,
            input,
            Duration::from_secs(timeout),
            limit,
            stoppable,
            write,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{GitError, Runner, is_cancelled, run_bounded};
    use std::{
        ffi::OsString,
        fs,
        path::{Path, PathBuf},
        process::Command,
        sync::{Arc, Mutex, atomic::AtomicBool},
        time::{Duration, Instant},
    };

    fn git(root: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn runner() -> Runner {
        Runner::new(Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None))).0
    }

    fn hostile_filters(root: &Path, marker: &Path) -> Vec<PathBuf> {
        fs::create_dir_all(marker).unwrap();
        fs::write(
            root.join(".gitattributes"),
            "*.txt filter=evil\n*.ptxt filter=proc\n",
        )
        .unwrap();
        fs::write(root.join("a.txt"), "one\n").unwrap();
        fs::write(root.join("b.ptxt"), "one\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "base"]);
        fs::write(root.join("a.txt"), "two\n").unwrap();
        git(root, &["stash", "push", "-q", "-m", "wip"]);
        fs::write(root.join("a.txt"), "three\n").unwrap();
        fs::write(root.join("b.ptxt"), "three\n").unwrap();
        let markers = vec![
            marker.join("clean"),
            marker.join("smudge"),
            marker.join("process"),
        ];
        git(
            root,
            &[
                "config",
                "filter.evil.clean",
                &format!("touch '{}'; cat", markers[0].display()),
            ],
        );
        git(
            root,
            &[
                "config",
                "filter.evil.smudge",
                &format!("touch '{}'; cat", markers[1].display()),
            ],
        );
        git(root, &["config", "filter.evil.required", "true"]);
        git(
            root,
            &[
                "config",
                "filter.proc.process",
                &format!("touch '{}'; cat", markers[2].display()),
            ],
        );
        git(root, &["config", "filter.proc.required", "true"]);
        markers
    }

    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        git(d.path(), &["init", "-q", "-b", "main"]);
        for (k, v) in [
            ("user.name", "Tests"),
            ("user.email", "tests@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git(d.path(), &["config", k, v]);
        }
        d
    }

    #[test]
    fn read_only_commands_neutralize_repository_filters() {
        let d = repo();
        let root = d.path();
        let markers = hostile_filters(root, &d.path().join("marker"));
        for m in &markers {
            assert!(!m.exists(), "{}", m.display());
        }
        let runner = runner();
        let cases: Vec<Vec<OsString>> = vec![
            vec![
                "status".into(),
                "--porcelain=v1".into(),
                "--branch".into(),
                "-z".into(),
                "--untracked-files=all".into(),
            ],
            vec![
                "diff".into(),
                "--no-ext-diff".into(),
                "--no-textconv".into(),
                "--no-color".into(),
                "--no-renames".into(),
                "--".into(),
                "a.txt".into(),
            ],
            vec![
                "diff".into(),
                "--no-ext-diff".into(),
                "--no-textconv".into(),
                "--no-color".into(),
                "--no-renames".into(),
                "--".into(),
                "b.ptxt".into(),
            ],
            vec![
                "log".into(),
                "--no-show-signature".into(),
                "--oneline".into(),
                "-5".into(),
            ],
            vec![
                "stash".into(),
                "show".into(),
                "--no-show-signature".into(),
                "--no-ext-diff".into(),
                "--no-textconv".into(),
                "-p".into(),
                "stash@{0}".into(),
            ],
        ];
        for args in cases {
            let out = runner.run(root, &args, None, false).unwrap();
            assert_eq!(out.status, 0, "{args:?} {}", out.error);
            assert!(!out.bytes.is_empty(), "{args:?}");
            for m in &markers {
                assert!(!m.exists(), "{args:?} ran {}", m.display());
            }
        }
        // Explicit writes still use the repository's filters (documented
        // residual); only read-only invocations are neutralized.
        let args: Vec<OsString> = vec!["add".into(), "--".into(), "a.txt".into()];
        let out = runner.run(root, &args, None, true).unwrap();
        assert_eq!(out.status, 0, "{}", out.error);
        assert!(markers[0].exists());
    }

    #[test]
    fn read_only_commands_neutralize_worktree_filters() {
        let d = repo();
        let root = d.path();
        fs::write(root.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
        fs::write(root.join("a.txt"), "one\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "base"]);
        git(root, &["config", "extensions.worktreeConfig", "true"]);
        let marker = root.join("worktree-marker");
        git(
            root,
            &[
                "config",
                "--worktree",
                "filter.evil.clean",
                &format!("touch '{}'; cat", marker.display()),
            ],
        );
        git(
            root,
            &["config", "--worktree", "filter.evil.required", "true"],
        );
        fs::write(root.join("a.txt"), "two\n").unwrap();
        let runner = runner();
        let args: Vec<OsString> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--no-textconv".into(),
            "--no-color".into(),
            "--".into(),
            "a.txt".into(),
        ];
        let out = runner.run(root, &args, None, false).unwrap();
        assert_eq!(out.status, 0, "{}", out.error);
        assert!(String::from_utf8_lossy(&out.bytes).contains("+two"));
        assert!(!marker.exists());
    }

    #[test]
    fn filter_cache_revalidates_when_config_changes() {
        let d = repo();
        let root = d.path();
        let runner = runner();
        let status: Vec<OsString> = vec!["status".into(), "--porcelain=v1".into()];
        let out = runner.run(root, &status, None, false).unwrap();
        assert_eq!(out.status, 0, "{}", out.error);
        fs::write(root.join(".gitattributes"), "*.txt filter=late\n").unwrap();
        fs::write(root.join("a.txt"), "one\n").unwrap();
        git(root, &["add", ".gitattributes", "a.txt"]);
        git(root, &["commit", "-q", "-m", "base"]);
        let marker = root.join("cache-marker");
        git(
            root,
            &[
                "config",
                "filter.late.clean",
                &format!("touch '{}'; cat", marker.display()),
            ],
        );
        git(root, &["config", "filter.late.required", "true"]);
        fs::write(root.join("a.txt"), "two\n").unwrap();
        let out = runner.run(root, &status, None, false).unwrap();
        assert_eq!(out.status, 0, "{}", out.error);
        assert!(!marker.exists(), "stale filter cache ran clean");
    }

    fn gone(pid: u32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => true,
            Ok(stat) => stat
                .rsplit(')')
                .next()
                .is_some_and(|rest| rest.trim_start().starts_with('Z')),
        }
    }

    fn wait_gone(pid: u32) -> bool {
        let start = Instant::now();
        while !gone(pid) {
            if start.elapsed() > Duration::from_millis(1500) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    #[test]
    fn git_errors_are_typed_with_stable_messages() {
        let cancelled = GitError::Cancelled.into_io();
        assert!(is_cancelled(&cancelled));
        assert_eq!(GitError::from_io(&cancelled), Some(GitError::Cancelled));
        assert_eq!(cancelled.to_string(), "Cancelled");

        let timeout = GitError::TimedOut.into_io();
        assert_eq!(GitError::from_io(&timeout), Some(GitError::TimedOut));
        assert_eq!(timeout.kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(timeout.to_string(), "Git timed out");
        assert!(!is_cancelled(&timeout));

        let limit = GitError::OutputLimit.into_io();
        assert_eq!(GitError::from_io(&limit), Some(GitError::OutputLimit));
        assert_eq!(limit.to_string(), "Git output exceeds limit");
        assert!(!is_cancelled(&limit));

        let other = std::io::Error::other("something else");
        assert_eq!(GitError::from_io(&other), None);
        assert!(!is_cancelled(&other));
    }

    #[test]
    fn cancelled_runner_returns_a_typed_cancellation() {
        let d = repo();
        let cancel = Arc::new(AtomicBool::new(true));
        let runner = Runner::new(cancel, Arc::new(Mutex::new(None))).0;
        let args: Vec<OsString> = vec!["status".into()];
        let err = runner.run(d.path(), &args, None, false).unwrap_err();
        assert!(is_cancelled(&err));
        assert_eq!(err.to_string(), "Cancelled");
    }

    #[test]
    fn empty_command_args_are_rejected_without_panicking() {
        let runner = runner();
        let args: Vec<OsString> = vec![];
        let err = runner.run(Path::new("."), &args, None, false).unwrap_err();
        assert!(err.to_string().contains("Missing Git command"));
    }

    #[test]
    fn bounded_runner_times_out_and_kills_the_whole_group() {
        let d = tempfile::tempdir().unwrap();
        let pid_file = d.path().join("grandchild.pid");
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            &format!("sleep 30 & echo $! > '{}'; wait", pid_file.display()),
        ]);
        let started = Instant::now();
        let err = run_bounded(cmd, Duration::from_millis(150), 1 << 20).unwrap_err();
        assert_eq!(GitError::from_io(&err), Some(GitError::TimedOut));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "timeout took {:?}",
            started.elapsed()
        );
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(wait_gone(pid), "grandchild {pid} survived the timeout");
    }

    #[test]
    fn bounded_runner_rejects_hostile_output_with_typed_limit() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "head -c 300000 /dev/zero | tr '\\0' x"]);
        let err = run_bounded(cmd, Duration::from_secs(5), 1024).unwrap_err();
        assert_eq!(GitError::from_io(&err), Some(GitError::OutputLimit));
        assert_eq!(err.to_string(), "Git output exceeds limit");

        let mut ok = Command::new("/bin/sh");
        ok.args(["-c", "printf hello"]);
        let out = run_bounded(ok, Duration::from_secs(5), 1024).unwrap();
        assert_eq!(out.status, 0);
        assert_eq!(out.bytes, b"hello");
    }
}
