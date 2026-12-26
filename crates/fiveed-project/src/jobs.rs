use super::{discover, trusted};
use rustix::{
    fs::{OFlags, fcntl_setfl},
    pipe::{PipeFlags, pipe_with},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Build {
    pub root: PathBuf,
    pub out: String,
    pub footer: bool,
    pub save: bool,
    pub follow: bool,
    program: OsString,
    args: Vec<OsString>,
    source: Option<PathBuf>,
}
impl Build {
    pub fn discover(dir: &Path, save: bool) -> io::Result<Self> {
        for file in ["build.sh", "Makefile"] {
            if let Some(path) = discover(dir, file)? {
                let Some(root) = path.parent().map(Path::to_owned) else {
                    continue;
                };
                let (program, args) = if file == "Makefile" {
                    ("make".into(), vec!["-f".into(), "Makefile".into()])
                } else {
                    (path.as_os_str().to_owned(), vec![])
                };
                return Ok(Self {
                    root,
                    save,
                    follow: false,
                    footer: true,
                    out: "*compilation*".into(),
                    program,
                    args,
                    source: Some(path),
                });
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Could not find build.sh or Makefile",
        ))
    }
    pub fn shell(root: &Path, script: &str, out: &str) -> Self {
        Self {
            root: root.into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            out: out.to_owned(),
            footer: false,
            save: false,
            follow: false,
            source: None,
        }
    }
    /// The program and arguments to execute, wrapped for the host when the
    /// editor runs inside a Flatpak sandbox. The sandbox working directory
    /// does not exist on the host, so it is passed explicitly.
    pub fn argv(&self, host: bool) -> Vec<OsString> {
        let mut argv = vec![];
        if host {
            let mut dir = OsString::from("--directory=");
            dir.push(&self.root);
            argv.extend([
                "flatpak-spawn".into(),
                "--host".into(),
                "--watch-bus".into(),
            ]);
            argv.push(dir);
            argv.push("--".into());
        }
        argv.push(self.program.clone());
        argv.extend(self.args.iter().cloned());
        argv
    }
    pub fn spawn(&self) -> io::Result<Job> {
        if let Some(path) = &self.source {
            trusted(path)?
        }
        if !self.root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Missing command directory {}", self.root.display()),
            ));
        }
        let host = host_mode(
            std::env::var_os("FIVEED_HOST_COMMANDS").as_deref(),
            std::env::var_os("FLATPAK_ID").is_some(),
            Path::new("/.flatpak-info").exists(),
        );
        let argv = self.argv(host);
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        if !host {
            cmd.current_dir(&self.root);
        }
        let (read, write) = pipe_with(PipeFlags::CLOEXEC)?;
        fcntl_setfl(&read, OFlags::NONBLOCK)?;
        let child = cmd
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(write.try_clone()?)
            .stderr(write)
            .spawn()
            .map_err(|e| {
                let name = Path::new(&argv[0]).display();
                let why = match e.kind() {
                    io::ErrorKind::NotFound => "not found".to_owned(),
                    io::ErrorKind::PermissionDenied => "permission denied".to_owned(),
                    _ => e.to_string(),
                };
                io::Error::new(e.kind(), format!("Cannot run {name}: {why}"))
            })?;
        Ok(Job {
            child: Some(child),
            reader: read.into(),
            kill_at: None,
            killed: false,
        })
    }
}

/// Host execution is opt-in only inside Flatpak: both the Flatpak marker
/// (`flatpak_id`/`flatpak_info`) and an explicit `FIVEED_HOST_COMMANDS=1` are
/// required. Without the opt-in, or with any other value, it stays off.
pub fn host_mode(flag: Option<&OsStr>, flatpak_id: bool, flatpak_info: bool) -> bool {
    (flatpak_id || flatpak_info) && flag == Some(OsStr::new("1"))
}

/// Time a stopped command has to exit after SIGTERM before SIGKILL.
pub const STOP_GRACE: Duration = Duration::from_secs(2);
/// How long dropping a job (editor exit) waits after SIGTERM.
const EXIT_GRACE: Duration = Duration::from_millis(500);

pub struct Job {
    child: Option<Child>,
    reader: File,
    kill_at: Option<Instant>,
    killed: bool,
}
impl Job {
    fn signal(&self, signal: Signal) {
        if let Some(pid) = self
            .child
            .as_ref()
            .and_then(|c| Pid::from_raw(c.id() as i32))
        {
            let _ = kill_process_group(pid, signal);
        }
    }
    /// Ask the command's process group to end. Flatpak-spawn forwards SIGTERM
    /// to the host command; `poll` escalates to SIGKILL after `STOP_GRACE`.
    pub fn stop(&mut self) {
        if self.child.is_some() && self.kill_at.is_none() {
            self.signal(Signal::CONT);
            self.signal(Signal::TERM);
            self.kill_at = Some(Instant::now() + STOP_GRACE);
        }
    }
    pub fn stopping(&self) -> bool {
        self.kill_at.is_some()
    }
    pub fn finished(&self) -> bool {
        self.child.is_none()
    }
    fn kill(&mut self) {
        if !self.killed {
            self.killed = true;
            self.signal(Signal::KILL);
            if let Some(child) = &mut self.child {
                let _ = child.kill();
            }
        }
    }
    /// Drain at most 256 KiB per frame, preserving stdout/stderr order.
    /// Never wait for EOF from a grandchild that inherited the output pipe.
    pub fn poll(&mut self, out: &mut Vec<u8>) -> io::Result<Option<ExitStatus>> {
        if self.child.is_none() {
            return Err(io::Error::other("finished job"));
        }
        let mut buf = [0u8; 16384];
        for _ in 0..16 {
            match self.reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let Some(child) = self.child.as_mut() else {
            return Err(io::Error::other("finished job"));
        };
        let status = child.try_wait()?;
        if let Some(status) = status {
            if self.stopping() {
                // The leader exited: clear stragglers it left in its group
                // while its pid still names the group.
                self.kill();
            }
            self.child = None;
            // A final write may have raced with the non-blocking read.
            for _ in 0..64 {
                match self.reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e),
                }
            }
            return Ok(Some(status));
        }
        if self.kill_at.is_some_and(|t| Instant::now() >= t) {
            self.kill();
        }
        Ok(None)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if self.child.is_none() {
            return;
        }
        self.stop();
        let deadline = Instant::now() + EXIT_GRACE;
        while Instant::now() < deadline {
            if let Some(Ok(Some(_))) = self.child.as_mut().map(Child::try_wait) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.kill();
        if let Some(mut child) = self.child.take() {
            let _ = child.wait();
        }
    }
}
