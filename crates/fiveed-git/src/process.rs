//! Bounded, cancellable Git CLI transport. No shell expansion or editor prompts.
//!
//! Reads stop as soon as their task is cancelled. Writes run to the end,
//! except network writes (fetch, pull, push): those get SIGTERM on their
//! process group, so Git can remove its lock files, and SIGKILL after a grace
//! period. A local write is never interrupted half way.
use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) struct Runner {
    pub cancel: Arc<AtomicBool>,
    /// The write running now (or last), for the panel's footer and log.
    pub running: Arc<Mutex<Option<Running>>>,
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

fn drain(stream: &mut impl Read, bytes: &mut Vec<u8>, limit: usize) -> io::Result<()> {
    let mut buf = [0; 16384];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                if bytes.len() + n > limit {
                    return Err(io::Error::other("Git output exceeds limit"));
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}
impl Runner {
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
        let mut cmd = if Path::new("/.flatpak-info").exists()
            && std::env::var_os("FIVEED_HOST_COMMANDS").as_deref() != Some("0".as_ref())
        {
            let mut c = Command::new("flatpak-spawn");
            c.args(["--host", "--watch-bus", "--", "git"]);
            c
        } else {
            Command::new("git")
        };
        cmd.current_dir(dir)
            .process_group(0)
            .args([
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "color.ui=false",
            ])
            .args(args)
            .env("LC_ALL", "C")
            .env("GIT_EDITOR", "true")
            .env("GIT_SEQUENCE_EDITOR", "true")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .env("GIT_PAGER", "cat")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !write {
            cmd.env("GIT_OPTIONAL_LOCKS", "0");
        }
        cmd.envs(env.iter().copied());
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
        let deadline = Instant::now() + Duration::from_secs(timeout);
        let mut grace: Option<Instant> = None;
        loop {
            drain(&mut stdout, &mut bytes, limit)?;
            drain(&mut stderr, &mut error, 1 << 20)?;
            if let Some(status) = child.0.try_wait()? {
                child.1 = true;
                if grace.is_some() {
                    return Err(io::Error::other(CANCELLED));
                }
                drain(&mut stdout, &mut bytes, limit)?;
                drain(&mut stderr, &mut error, 1 << 20)?;
                return Ok(Output {
                    bytes,
                    status: status.code().unwrap_or(-1),
                    error: String::from_utf8_lossy(&error).trim().to_owned(),
                });
            }
            if Instant::now() >= deadline {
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
                        grace = Some(Instant::now() + Duration::from_secs(3));
                    }
                    // The guard kills what is left.
                    Some(t) if Instant::now() >= t => return Err(io::Error::other(CANCELLED)),
                    Some(_) => (),
                }
            }
            thread::sleep(Duration::from_millis(4));
        }
    }
}
