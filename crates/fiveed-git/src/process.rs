//! Bounded, cancellable Git CLI transport. No shell expansion or editor prompts.
//!
//! Reads stop as soon as their task is cancelled. Writes run to the end,
//! except network writes (fetch, pull, push): those get SIGTERM on their
//! process group, so Git can remove its lock files, and SIGKILL after a grace
//! period. A local write is never interrupted half way.
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{OFlags, fcntl_setfl},
    io::Errno,
    process::{Pid, Signal, kill_process_group},
};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io::{self, Read, Seek, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        net::UnixStream,
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

type FilterOverrides = Arc<Vec<(OsString, OsString)>>;

pub(crate) struct Runner {
    pub cancel: Arc<AtomicBool>,
    /// The write running now (or last), for the panel's footer and log.
    pub running: Arc<Mutex<Option<Running>>>,
    /// Wakes `exec` from `poll` when a task is cancelled.
    wake: Option<Arc<UnixStream>>,
    /// Filter overrides discovered for each repository root this runner used.
    filters: Mutex<HashMap<PathBuf, FilterOverrides>>,
}
/// A write command a task runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// "git fetch", "git commit", ...
    pub command: String,
    /// Escape may stop it (network commands only).
    pub cancellable: bool,
}
pub(crate) const CANCELLED: &str = "Cancelled";
/// Network writes, which may hang on a remote and are safe to stop.
pub(crate) fn cancellable(name: &str) -> bool {
    matches!(name, "fetch" | "pull" | "push")
}
pub(crate) struct Output {
    pub bytes: Vec<u8>,
    pub status: i32,
    pub error: String,
}
struct Guard(Child, bool);
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.1 {
            if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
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
                if bytes.len() + n > limit {
                    return Err(io::Error::other("Git output exceeds limit"));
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
/// The `flatpak-spawn --env=NAME=VALUE` argument for one variable.
pub(crate) fn flatpak_env(name: &OsStr, value: &OsStr) -> OsString {
    let mut arg = OsString::from("--env=");
    arg.push(name);
    arg.push("=");
    arg.push(value);
    arg
}

fn git_command(
    dir: &Path,
    vars: &[(OsString, OsString)],
    flatpak: bool,
    args: &[OsString],
) -> Command {
    let mut cmd = if flatpak {
        // The host command does not inherit this process's environment,
        // so every variable travels as an `--env=` argument.
        let mut c = Command::new("flatpak-spawn");
        c.args(["--host", "--watch-bus"]);
        c.args(vars.iter().map(|(k, v)| flatpak_env(k, v)));
        c.args(["--", "git"]);
        c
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
                filters: Mutex::new(HashMap::new()),
            },
            signal,
        )
    }

    /// Config environment overrides for every filter driver configured in
    /// the repository's local or per-worktree config (including the files
    /// they include). Read-only commands must not run repository-configured
    /// clean/smudge/process commands: a hostile `.gitattributes` plus
    /// `.git/config` otherwise executes them during `status` or `diff`,
    /// merely by opening the panel. Explicit writes keep the repository's
    /// filters (documented residual).
    fn filter_vars(
        &self,
        dir: &Path,
        flatpak: bool,
        vars: &[(OsString, OsString)],
    ) -> io::Result<FilterOverrides> {
        if let Ok(cache) = self.filters.lock()
            && let Some(found) = cache.get(dir)
        {
            return Ok(found.clone());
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
        let cmd = git_command(dir, vars, flatpak, &query);
        let out = self.exec(cmd, None, Duration::from_secs(5), 1 << 20, true, false)?;
        let names = if out.status == 0 {
            filter_names(&out.bytes)
        } else {
            // Exit 1 means no matching keys; other failures (for example not
            // a repository or a config Git itself cannot parse) leave the
            // main command to fail without running any filter either.
            vec![]
        };
        let overrides = Arc::new(filter_env(&names));
        if let Ok(mut cache) = self.filters.lock() {
            cache.insert(dir.to_owned(), overrides.clone());
        }
        Ok(overrides)
    }

    fn exec(
        &self,
        mut cmd: Command,
        input: Option<&[u8]>,
        timeout: Duration,
        limit: usize,
        stoppable: bool,
        write: bool,
    ) -> io::Result<Output> {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(data) = input {
            let mut file = tempfile::tempfile()?;
            file.write_all(data)?;
            file.rewind()?;
            cmd.stdin(file);
        } else {
            cmd.stdin(Stdio::null());
        }
        let mut child = Guard(cmd.spawn()?, false);
        let mut stdout = child.0.stdout.take().unwrap();
        let mut stderr = child.0.stderr.take().unwrap();
        fcntl_setfl(&stdout, OFlags::NONBLOCK)?;
        fcntl_setfl(&stderr, OFlags::NONBLOCK)?;
        let mut bytes = vec![];
        let mut error = vec![];
        let mut buf = [0; 16384];
        let deadline = Instant::now() + timeout;
        let mut grace: Option<Instant> = None;
        let mut out_open = true;
        let mut err_open = true;
        let mut wake_open = self.wake.is_some();
        loop {
            out_open &= drain(&mut stdout, &mut bytes, limit, &mut buf)?;
            err_open &= drain(&mut stderr, &mut error, 1 << 20, &mut buf)?;
            if let Some(status) = child.0.try_wait()? {
                child.1 = true;
                if grace.is_some() {
                    return Err(io::Error::other(CANCELLED));
                }
                let _ = drain(&mut stdout, &mut bytes, limit, &mut buf)?;
                let _ = drain(&mut stderr, &mut error, 1 << 20, &mut buf)?;
                return Ok(Output {
                    bytes,
                    status: status.code().unwrap_or(-1),
                    error: String::from_utf8_lossy(&error).trim().to_owned(),
                });
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "Git timed out"));
            }
            if stoppable && self.cancel.load(Ordering::Acquire) {
                if !write {
                    return Err(io::Error::other(CANCELLED));
                }
                match grace {
                    None => {
                        if let Some(pid) = Pid::from_raw(child.0.id() as i32) {
                            let _ = kill_process_group(pid, Signal::TERM);
                        }
                        grace = Some(now + Duration::from_secs(3));
                    }
                    // The guard kills what is left.
                    Some(t) if now >= t => return Err(io::Error::other(CANCELLED)),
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
            if wake_open && let Some(wake) = &self.wake {
                fds.push(PollFd::new(&**wake, PollFlags::IN));
            }
            if fds.is_empty() {
                thread::sleep(wait);
            } else {
                match poll(&mut fds, Some(&ts)) {
                    Ok(_) => (),
                    Err(Errno::INTR) => (),
                    Err(e) => return Err(e.into()),
                }
            }
            if wake_open && let Some(wake) = &self.wake {
                wake_open = drain_wake(wake);
            }
        }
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
            return Err(io::Error::other(CANCELLED));
        }
        let name = args[0].to_str().unwrap_or_default();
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
        let flatpak = Path::new("/.flatpak-info").exists()
            && std::env::var_os("FIVEED_HOST_COMMANDS").as_deref() != Some("0".as_ref());
        if !write {
            let overrides = self.filter_vars(dir, flatpak, &vars)?;
            vars.extend(overrides.iter().cloned());
        }
        let cmd = git_command(dir, &vars, flatpak, args);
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
    use super::{Runner, flatpak_env};
    use std::{
        ffi::{OsStr, OsString},
        fs,
        path::{Path, PathBuf},
        process::Command,
        sync::{Arc, Mutex, atomic::AtomicBool},
    };

    #[test]
    fn flatpak_env_is_one_argument() {
        let arg = flatpak_env(OsStr::new("GIT_EDITOR"), OsStr::new("a b=c\n--host"));
        assert_eq!(arg, OsStr::new("--env=GIT_EDITOR=a b=c\n--host"));
    }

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
}
