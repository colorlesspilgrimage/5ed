use super::{discover, trusted};
use rustix::{
    fs::{OFlags, fcntl_setfl},
    pipe::{PipeFlags, pipe_with},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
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
                let root = path.parent().unwrap().to_owned();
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
    pub fn spawn(&self) -> io::Result<Job> {
        if let Some(path) = &self.source {
            trusted(path)?
        }
        let mut cmd = if Path::new("/.flatpak-info").exists()
            && std::env::var_os("FIVEED_HOST_COMMANDS").as_deref() != Some("0".as_ref())
        {
            let mut cmd = Command::new("flatpak-spawn");
            cmd.args(["--host", "--watch-bus", "--"]).arg(&self.program);
            cmd
        } else {
            Command::new(&self.program)
        };
        let (read, write) = pipe_with(PipeFlags::CLOEXEC)?;
        fcntl_setfl(&read, OFlags::NONBLOCK)?;
        let child = cmd
            .current_dir(&self.root)
            .args(&self.args)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(write.try_clone()?)
            .stderr(write)
            .spawn()?;
        Ok(Job {
            child: Some(child),
            reader: read.into(),
        })
    }
}

pub struct Job {
    child: Option<Child>,
    reader: File,
}
impl Job {
    /// Drain at most 256 KiB per frame, preserving stdout/stderr order.
    /// Never wait for EOF from a grandchild that inherited the output pipe.
    pub fn poll(&mut self, out: &mut Vec<u8>) -> io::Result<Option<ExitStatus>> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| io::Error::other("finished job"))?;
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
        if let Some(status) = child.try_wait()? {
            self.child = None;
            // A final write may have raced with the non-blocking read.
            for _ in 0..64 {
                match self.reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e),
                }
            }
            return Ok(Some(status));
        }
        Ok(None)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Some(pid) = Pid::from_raw(child.id() as i32) {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
