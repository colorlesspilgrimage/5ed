//! A Linux pseudo-terminal with a bounded input queue and scrollback.
#![forbid(unsafe_code)]
use fiveed_config::{ALT, CONTROL, Config, SHIFT, Value};
use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::{Pid, Signal, kill_process_group},
    pty::{self, OpenptFlags},
    termios::{Winsize, tcsetwinsize},
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    time::{Duration, Instant},
};
pub use vt100::{Color, Screen};
mod watch;
pub use watch::{DirWatch, is_text_file};

#[derive(Debug)]
pub struct Agent {
    pub name: String,
    program: String,
    args: Vec<String>,
    cwd: PathBuf,
    env: Vec<(String, String)>,
}

impl Agent {
    pub fn configured(settings: &Config) -> Vec<Self> {
        let Some(Value::List(defs)) = settings.get("agents") else {
            return vec![];
        };
        defs.iter()
            .filter_map(|(name, value)| {
                let Value::List(fields) = value else {
                    return None;
                };
                let field = |key: &str| {
                    fields
                        .iter()
                        .find(|(k, _)| k.as_deref() == Some(key))
                        .map(|(_, v)| v)
                };
                let name = name.as_ref()?.clone();
                let program = field("command")?.string()?.to_owned();
                if program.is_empty() {
                    return None;
                }
                let cwd = field("cwd").and_then(Value::string).unwrap_or("").into();
                let args = match field("args") {
                    Some(Value::List(args)) => args
                        .iter()
                        .map(|(_, v)| v.string().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()?,
                    None => vec![],
                    _ => return None,
                };
                let env = match field("env") {
                    Some(Value::List(vars)) => vars
                        .iter()
                        .map(|(name, val)| Some((name.clone()?, val.string()?.to_owned())))
                        .collect::<Option<Vec<_>>>()?,
                    None => vec![],
                    _ => return None,
                };
                Some(Self {
                    name,
                    program,
                    args,
                    cwd,
                    env,
                })
            })
            .collect()
    }
    pub fn spawn(&self, base: &Path, rows: u16, cols: u16) -> io::Result<Terminal> {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let master = pty::openpt(flags)?;
        pty::grantpt(&master)?;
        pty::unlockpt(&master)?;
        let slave = pty::ioctl_tiocgptpeer(&master, flags)?;
        fcntl_setfl(&master, OFlags::NONBLOCK)?;
        let (rows, cols) = dimensions(rows, cols);
        tcsetwinsize(&master, winsize(rows, cols))?;
        let cwd = base.join(&self.cwd).canonicalize()?;
        let mut command = if Path::new("/.flatpak-info").exists()
            && std::env::var_os("FIVEED_HOST_COMMANDS").as_deref() != Some("0".as_ref())
        {
            let mut host = Command::new("flatpak-spawn");
            host.args(["--host", "--watch-bus", "--", "setsid"]);
            host
        } else {
            Command::new("setsid")
        };
        let child = command
            .args(["--ctty", "--"])
            .arg(&self.program)
            .args(&self.args)
            .current_dir(&cwd)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .stdin(slave.try_clone()?)
            .stdout(slave.try_clone()?)
            .stderr(slave)
            .spawn()?;
        Ok(Terminal {
            child,
            master: master.into(),
            parser: vt100::Parser::new(rows, cols, 5000),
            pending: VecDeque::new(),
            status: None,
            last_activity: None,
            name: self.name.clone(),
            cwd,
        })
    }
}

fn dimensions(rows: u16, cols: u16) -> (u16, u16) {
    (rows.clamp(2, 512), cols.clamp(2, 1024))
}
fn winsize(rows: u16, cols: u16) -> Winsize {
    Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

pub struct Terminal {
    child: Child,
    master: File,
    parser: vt100::Parser,
    pending: VecDeque<u8>,
    pub status: Option<ExitStatus>,
    pub last_activity: Option<Instant>,
    pub name: String,
    pub cwd: PathBuf,
}
impl Terminal {
    pub fn screen(&self) -> &Screen {
        self.parser.screen()
    }
    pub fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let (rows, cols) = dimensions(rows, cols);
        if self.screen().size() != (rows, cols) {
            tcsetwinsize(&self.master, winsize(rows, cols))?;
            self.parser.screen_mut().set_size(rows, cols)
        }
        Ok(())
    }
    pub fn scroll(&mut self, lines: isize) {
        let offset = self.screen().scrollback().saturating_add_signed(lines);
        self.parser.screen_mut().set_scrollback(offset)
    }
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.status.is_some() {
            return Err(io::Error::other("Terminal has exited"));
        }
        if self.pending.len() + bytes.len() > 1024 * 1024 {
            return Err(io::Error::other("Terminal input queue full"));
        }
        self.parser.screen_mut().set_scrollback(0);
        self.pending.extend(bytes);
        self.flush()
    }
    fn flush(&mut self) -> io::Result<()> {
        while !self.pending.is_empty() {
            match self.master.write(self.pending.as_slices().0) {
                Ok(0) => break,
                Ok(n) => {
                    self.pending.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    pub fn paste(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.screen().bracketed_paste() {
            let mut data = b"\x1b[200~".to_vec();
            data.extend(bytes.iter().copied().filter(|&b| b != 27));
            data.extend_from_slice(b"\x1b[201~");
            self.send(&data)
        } else {
            self.send(bytes)
        }
    }
    pub fn input(&mut self, key: &str, mods: u8, text: Option<&str>) -> io::Result<()> {
        let data = encode(key, mods, text, self.screen().application_cursor());
        if data.is_empty() {
            Ok(())
        } else {
            self.send(&data)
        }
    }
    pub fn poll(&mut self) -> io::Result<bool> {
        self.poll_for(Duration::from_millis(12))
    }

    /// Limit work by time and bytes. Linux PTY reads can be much shorter
    /// than the requested size, even when the child has plenty to write.
    pub fn poll_for(&mut self, budget: Duration) -> io::Result<bool> {
        if self.status.is_some() {
            return Ok(false);
        }
        let mut bytes = [0u8; 8192];
        let mut count = 0;
        let start = Instant::now();
        while count < 1024 * 1024 && (count == 0 || start.elapsed() < budget) {
            let request = bytes.len().min(1024 * 1024 - count);
            match self.master.read(&mut bytes[..request]) {
                Ok(0) => break,
                Ok(n) => {
                    self.parser.process(&bytes[..n]);
                    count += n;
                }
                // Linux returns EIO once all slave descriptors have closed.
                Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => break,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        // Drain any final output before reaping the child.
        if count == 0 {
            self.status = self.child.try_wait()?;
        } else {
            self.last_activity = Some(Instant::now());
        }
        if self.status.is_none() {
            self.flush()?
        }
        Ok(count != 0 || self.status.is_some())
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        if self.status.is_some() {
            return;
        }
        if let Some(pid) = Pid::from_raw(self.child.id() as i32) {
            let _ = kill_process_group(pid, Signal::HUP);
            for _ in 0..20 {
                if let Ok(Some(_)) = self.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10))
            }
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn encode(key: &str, mods: u8, text: Option<&str>, application: bool) -> Vec<u8> {
    let selector = 1
        + u8::from(mods & SHIFT != 0)
        + 2 * u8::from(mods & ALT != 0)
        + 4 * u8::from(mods & CONTROL != 0);
    let suffix = match key {
        "Up" => "A",
        "Down" => "B",
        "Right" => "C",
        "Left" => "D",
        "Home" => "H",
        "End" => "F",
        "F1" => "P",
        "F2" => "Q",
        "F3" => "R",
        "F4" => "S",
        _ => "",
    };
    if !suffix.is_empty() {
        let prefix = if selector > 1 {
            format!("\x1b[1;{selector}")
        } else if application || key.starts_with('F') {
            "\x1bO".into()
        } else {
            "\x1b[".into()
        };
        return format!("{prefix}{suffix}").into_bytes();
    }
    let code = match key {
        "Insert" => 2,
        "Delete" => 3,
        "PageUp" => 5,
        "PageDown" => 6,
        "F5" => 15,
        "F6" => 17,
        "F7" => 18,
        "F8" => 19,
        "F9" => 20,
        "F10" => 21,
        "F11" => 23,
        "F12" => 24,
        "F13" => 25,
        "F14" => 26,
        "F15" => 28,
        "F16" => 29,
        "F17" => 31,
        "F18" => 32,
        "F19" => 33,
        "F20" => 34,
        _ => 0,
    };
    if code != 0 {
        let param = if selector > 1 {
            format!(";{selector}")
        } else {
            String::new()
        };
        return format!("\x1b[{code}{param}~").into_bytes();
    }
    let mut out = vec![];
    if mods & ALT != 0 {
        out.push(27)
    }
    match key {
        "Return" => out.push(b'\r'),
        "Escape" => out.push(27),
        "Backspace" => out.push(127),
        "Tab" if mods & SHIFT != 0 => out.extend_from_slice(b"\x1b[Z"),
        "Tab" => out.push(b'\t'),
        "Space" if mods & CONTROL != 0 => out.push(0),
        _ if mods & CONTROL != 0 && key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase() => {
            out.push(key.as_bytes()[0] & 31)
        }
        _ => {
            if let Some(text) = text {
                out.extend_from_slice(text.as_bytes())
            }
        }
    }
    out
}

#[test]
fn terminal_keys() {
    assert_eq!(encode("C", CONTROL, None, false), [3]);
    assert_eq!(encode("Left", 0, None, true), b"\x1bOD");
    assert_eq!(encode("F6", ALT, None, false), b"\x1b[17;3~");
    assert_eq!(encode("Down", SHIFT | CONTROL, None, false), b"\x1b[1;6B");
}

#[test]
fn interactive_session_has_tty_size_env_and_color() {
    let conf=Config::parse(r#"agents={.shell={.command="/bin/sh",.args={"-c","test -t 0 && test -t 1 && stty size && echo $TERM:$HELLO && read response && printf '\\033[31m%s' \"$response\""},.env={.HELLO="ok"}}};"#).unwrap();
    let agents = Agent::configured(&conf);
    let dir = tempfile::tempdir().unwrap();
    let mut term = agents[0].spawn(dir.path(), 24, 80).unwrap();
    term.input("A", 0, Some("works")).unwrap();
    term.input("Return", 0, None).unwrap();
    let start = Instant::now();
    while term.status.is_none() {
        term.poll().unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(3))
    }
    let content = term.screen().contents();
    assert!(term.status.unwrap().success(), "{content}");
    assert!(content.contains("24 80"), "{content}");
    assert!(content.contains("xterm-256color:ok"), "{content}");
    assert!(content.ends_with("works"), "{content}");
    let row = term.screen().cursor_position().0;
    assert_eq!(term.screen().cell(row, 0).unwrap().fgcolor(), Color::Idx(1));
}

#[test]
fn dropping_live_session_reaps_it() {
    let c=Config::parse(r#"agents={.wait={.command="/bin/sh",.args={"-c","trap '' HUP; echo ready; exec sleep 30"}}};"#).unwrap();
    let mut t = Agent::configured(&c)[0]
        .spawn(Path::new("."), 5, 40)
        .unwrap();
    let pid = t.child.id();
    for _ in 0..100 {
        t.poll().unwrap();
        if t.screen().contents().contains("ready") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10))
    }
    assert!(t.screen().contents().contains("ready"));
    t.resize(12, 24).unwrap();
    assert_eq!(t.screen().size(), (12, 24));
    drop(t);
    assert!(!PathBuf::from(format!("/proc/{pid}")).exists())
}

#[test]
fn a_large_burst_reaches_the_final_line_before_exit() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"0123456789abcdef\n".repeat(70_000);
    bytes.extend_from_slice(b"last line");
    std::fs::write(dir.path().join("burst"), bytes).unwrap();
    let c = Config::parse(r#"agents={.cat={.command="cat",.args={"burst"}}};"#).unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 8, 40).unwrap();
    let start = Instant::now();
    let mut chunks = 0;
    while term.status.is_none() {
        if term.poll_for(Duration::from_millis(5)).unwrap() && term.status.is_none() {
            chunks += 1;
        } else {
            std::thread::sleep(Duration::from_millis(1))
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    assert!(term.status.unwrap().success());
    assert!(chunks >= 2);
    assert!(term.screen().contents().ends_with("last line"));
}
