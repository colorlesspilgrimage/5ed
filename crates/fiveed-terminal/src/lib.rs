//! A Linux pseudo-terminal with a bounded input queue and scrollback.
#![forbid(unsafe_code)]
use fiveed_config::{Config, Value};
use fiveed_proc::{Group, host};
use rustix::{
    fs::{OFlags, fcntl_setfl},
    process::Signal,
    pty::{self, OpenptFlags},
    termios::{Winsize, tcsetwinsize},
};
use std::{
    collections::VecDeque,
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    time::{Duration, Instant},
};
mod cell;
mod emulator;
mod input;
mod parser;
mod screen;
pub use cell::{Cell, Color, line_text, word_range};
pub use emulator::Emulator;
pub use input::Mouse;
mod select;
use select::Selection;
pub use select::{DOUBLE_CLICK, Pos, selection_span};
mod watch;
pub use watch::DirWatch;

/// Longest configured agent name retained. Agent names come from untrusted
/// config keys and are shown in listers and pane labels, so cap them before
/// they enter the UI.
const MAX_AGENT_NAME: usize = 1024;

fn bounded_agent_name(mut name: String) -> String {
    if name.len() > MAX_AGENT_NAME {
        let mut end = MAX_AGENT_NAME;
        while end > 0 && !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
    }
    name
}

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
                let name = bounded_agent_name(name.as_ref()?.clone());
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
        let host = host::current_host_mode();
        let mut command = if host {
            let mut host = host::host_command(OsStr::new("setsid"), &[]);
            host.args(["--ctty", "--"]);
            host
        } else {
            let mut direct = Command::new("setsid");
            direct.args(["--ctty", "--"]);
            direct
        };
        let child = command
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
        let group = Group::new(&child);
        Ok(Terminal {
            child,
            group,
            master: master.into(),
            parser: Emulator::new(rows, cols, 5000),
            offset: 0,
            pending_size: None,
            pending: VecDeque::new(),
            status: None,
            last_activity: None,
            name: self.name.clone(),
            cwd,
            sel: Selection::default(),
            read_buf: vec![0u8; 65536].into_boxed_slice(),
        })
    }
}

fn dimensions(rows: u16, cols: u16) -> (u16, u16) {
    (
        rows.clamp(2, emulator::MAX_ROWS as u16),
        cols.clamp(2, emulator::MAX_COLS as u16),
    )
}
fn winsize(rows: u16, cols: u16) -> Winsize {
    Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

/// Cap on queued input (keys, pastes and reply bytes) for the child program.
const QUEUE_LIMIT: usize = 1024 * 1024;

pub struct Terminal {
    child: Child,
    group: Group,
    master: File,
    parser: Emulator,
    /// Lines scrolled back from the live screen.
    offset: usize,
    /// Latest size requested through `request_size`, applied once stable.
    pending_size: Option<(u16, u16)>,
    pending: VecDeque<u8>,
    pub status: Option<ExitStatus>,
    pub last_activity: Option<Instant>,
    pub name: String,
    pub cwd: PathBuf,
    sel: Selection,
    /// Reused buffer for pty reads; avoids zeroing 64 KiB on every poll.
    read_buf: Box<[u8]>,
}
impl Terminal {
    pub fn screen(&self) -> &Emulator {
        &self.parser
    }
    /// Lines scrolled back from the live screen.
    pub fn scrollback(&self) -> usize {
        self.offset.min(self.parser.scrollback_count())
    }
    pub fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let (rows, cols) = dimensions(rows, cols);
        self.pending_size = None;
        if self.parser.size() != (rows, cols) {
            tcsetwinsize(&self.master, winsize(rows, cols))?;
            if self.parser.size().1 != cols {
                self.sel.clear()
            }
            self.parser.resize(rows, cols)
        }
        Ok(())
    }
    /// Ask for a new size from the draw path. A size that keeps changing (a
    /// window or pane drag) is only recorded; it is applied once the same
    /// request arrives twice in a row, so a drag does not reflow the whole
    /// scrollback every frame. [`Terminal::resize`] remains the immediate
    /// path used by tests and the PTY's own resize handler.
    pub fn request_size(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let (rows, cols) = dimensions(rows, cols);
        if self.parser.size() == (rows, cols) {
            self.pending_size = None;
            return Ok(());
        }
        if self.pending_size == Some((rows, cols)) {
            self.pending_size = None;
            return self.resize(rows, cols);
        }
        self.pending_size = Some((rows, cols));
        Ok(())
    }
    pub fn scroll(&mut self, lines: isize) {
        self.offset = self.scrollback().saturating_add_signed(lines)
    }
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.status.is_some() {
            return Err(io::Error::other("Terminal has exited"));
        }
        if self.pending.len() + bytes.len() > QUEUE_LIMIT {
            return Err(io::Error::other("Terminal input queue full"));
        }
        self.offset = 0;
        self.sel.clear();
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
        if let Some((begin, end)) = self.parser.paste_markers() {
            let mut data = begin.to_vec();
            data.extend(bytes.iter().copied().filter(|&b| b != 27));
            data.extend_from_slice(end);
            self.send(&data)
        } else {
            self.send(bytes)
        }
    }
    pub fn input(&mut self, key: &str, mods: u8, text: Option<&str>) -> io::Result<()> {
        let data = self.parser.encode_key(key, mods, text);
        if data.is_empty() {
            Ok(())
        } else {
            self.send(&data)
        }
    }
    /// Start a selection at a cell of the visible picture.
    pub fn select_start(&mut self, row: usize, col: usize, now: Instant) {
        self.sel
            .start(&self.parser, self.scrollback(), row, col, now)
    }
    /// Move the end of the selection to a cell of the visible picture.
    pub fn select_extend(&mut self, row: usize, col: usize) {
        if self.sel.ends(self.parser.alternate_screen()).is_none() {
            self.sel.clear()
        } else {
            self.sel.extend(&self.parser, self.scrollback(), row, col)
        }
    }
    pub fn select_finish(&mut self) {
        self.sel.finish()
    }
    pub fn select_clear(&mut self) {
        self.sel.clear()
    }
    /// A button is down that started a selection.
    pub fn selecting(&self) -> bool {
        self.sel.dragging()
    }
    /// The selected cells as first and last line id and column.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.sel.ends(self.parser.alternate_screen())
    }
    pub fn selected_text(&self) -> Option<String> {
        self.sel.text(&self.parser)
    }
    /// Report a mouse event at a cell when the program asked for the mouse.
    /// Returns false when it did not, so the pane can use the event itself.
    pub fn mouse(
        &mut self,
        kind: Mouse,
        button: Option<u8>,
        mods: u8,
        col: i32,
        row: i32,
    ) -> io::Result<bool> {
        let data = self.parser.encode_mouse(kind, button, mods, col, row);
        if !data.is_empty() {
            if self.status.is_some() {
                return Ok(true);
            }
            if self.pending.len() + data.len() > QUEUE_LIMIT {
                // A program that asked for mouse reports and stopped
                // reading must not grow the queue without bound.
                return Ok(self.parser.mouse_mode() != 0);
            }
            self.pending.extend(data);
            self.flush()?
        }
        Ok(self.parser.mouse_mode() != 0)
    }
    /// Poll the pty for up to `budget` time and 1 MiB of output, returning
    /// whether anything changed and how many bytes were read so the caller
    /// can keep draining a burst without waiting for a frame. Linux PTY reads
    /// can be much shorter than the requested size, even when the child has
    /// plenty to write.
    pub fn poll_read(&mut self, budget: Duration) -> io::Result<(bool, usize)> {
        if self.status.is_some() {
            return Ok((false, 0));
        }
        let mut count = 0;
        let start = Instant::now();
        while count < QUEUE_LIMIT && (count == 0 || start.elapsed() < budget) {
            let request = self.read_buf.len().min(QUEUE_LIMIT - count);
            match self.master.read(&mut self.read_buf[..request]) {
                Ok(0) => break,
                Ok(n) => {
                    self.parser.process(&self.read_buf[..n]);
                    // Status replies queue behind the user's input.
                    let reply = self.parser.take_reply();
                    if self.pending.len() + reply.len() <= QUEUE_LIMIT {
                        self.pending.extend(reply)
                    }
                    count += n;
                }
                // Linux returns EIO once all slave descriptors have closed.
                Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => break,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    // Once we have read something this poll, return as soon as
                    // the pty is momentarily drained; the event loop polls
                    // again and we avoid sleeping out the rest of the budget.
                    if count > 0 {
                        break;
                    }
                    let Some(remaining) = budget.checked_sub(start.elapsed()) else {
                        break;
                    };
                    if remaining.is_zero() {
                        break;
                    }
                    // With nothing read yet, wait briefly for the child to
                    // refill the pty so a stream is drained without gaps
                    // between polls, while an idle session stays responsive.
                    let wait = remaining.min(Duration::from_millis(1));
                    let ts = rustix::time::Timespec {
                        tv_sec: wait.as_secs() as _,
                        tv_nsec: wait.subsec_nanos() as _,
                    };
                    let mut fds = [rustix::event::PollFd::new(
                        &self.master,
                        rustix::event::PollFlags::IN,
                    )];
                    match rustix::event::poll(&mut fds, Some(&ts)) {
                        Ok(0) => break,
                        Ok(_) => continue,
                        Err(rustix::io::Errno::INTR) => continue,
                        Err(_) => break,
                    }
                }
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
        Ok((count != 0 || self.status.is_some(), count))
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        if self.status.is_some() {
            return;
        }
        self.group
            .terminate(&mut self.child, Signal::HUP, Duration::from_millis(200));
    }
}

#[test]
fn mouse_reports_never_push_the_queue_past_its_cap() {
    let c = Config::parse(r#"agents={.s={.command="/bin/sh",.args={"-c","sleep 5"}}};"#).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 4, 20).unwrap();
    term.parser.process(b"\x1b[?1000h\x1b[?1006h");
    assert_eq!(term.parser.mouse_mode(), 1000);
    term.pending
        .extend(std::iter::repeat_n(0u8, QUEUE_LIMIT - 4));
    let _ = term.mouse(Mouse::Press, Some(0), 0, 1, 1).unwrap();
    assert!(
        term.pending.len() <= QUEUE_LIMIT,
        "queue grew to {} bytes",
        term.pending.len()
    );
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
        term.poll_read(Duration::from_millis(12)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(3))
    }
    let content = term.screen().contents();
    assert!(term.status.unwrap().success(), "{content}");
    assert!(content.contains("24 80"), "{content}");
    assert!(content.contains("xterm-256color:ok"), "{content}");
    assert!(content.ends_with("works"), "{content}");
    let row = term.screen().cursor_position().0;
    assert_eq!(
        term.screen().view_line(row as usize, 0)[0].fgcolor(),
        Color::Idx(1)
    );
}

#[test]
fn dropping_live_session_reaps_it() {
    let c=Config::parse(r#"agents={.wait={.command="/bin/sh",.args={"-c","trap '' HUP; echo ready; exec sleep 30"}}};"#).unwrap();
    let mut t = Agent::configured(&c)[0]
        .spawn(Path::new("."), 5, 40)
        .unwrap();
    let pid = t.child.id();
    for _ in 0..100 {
        t.poll_read(Duration::from_millis(12)).unwrap();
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
        if term.poll_read(Duration::from_millis(5)).unwrap().0 && term.status.is_none() {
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

#[test]
fn poll_read_reports_the_bytes_it_drains() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"0123456789abcdef\n".repeat(20_000);
    bytes.extend_from_slice(b"last line");
    std::fs::write(dir.path().join("burst"), &bytes).unwrap();
    let c = Config::parse(r#"agents={.cat={.command="cat",.args={"burst"}}};"#).unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 8, 40).unwrap();
    let start = Instant::now();
    let mut total = 0usize;
    let mut polls = 0usize;
    while term.status.is_none() {
        let (dirty, count) = term.poll_read(Duration::from_millis(4)).unwrap();
        assert_eq!(dirty, count != 0 || term.status.is_some());
        total += count;
        polls += 1;
        if count == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    assert!(term.status.unwrap().success());
    assert!(total >= bytes.len(), "read {total} of {}", bytes.len());
    assert!(polls > 1);
    assert!(term.screen().contents().ends_with("last line"));
}

#[test]
fn poll_read_returns_quickly_when_a_session_is_idle() {
    let c = Config::parse(
        r#"agents={.idle={.command="/bin/sh",.args={"-c","echo ready; exec sleep 30"}}};"#,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 8, 40).unwrap();
    let start = Instant::now();
    while !term.screen().contents().contains("ready") {
        term.poll_read(Duration::from_millis(4)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(1));
    }
    // Let the prompt-less child sit idle, then poll with a 5 ms budget: it
    // waits at most a millisecond for more output and then returns.
    std::thread::sleep(Duration::from_millis(20));
    let start = Instant::now();
    let (dirty, count) = term.poll_read(Duration::from_millis(5)).unwrap();
    assert!(!dirty);
    assert_eq!(count, 0);
    assert!(start.elapsed() < Duration::from_millis(100));
}

#[test]
fn poll_read_returns_promptly_after_draining_a_burst() {
    let c = Config::parse(
        r#"agents={.burst={.command="/bin/sh",.args={"-c","printf hello; exec sleep 30"}}};"#,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 8, 40).unwrap();
    std::thread::sleep(Duration::from_millis(40));
    let start = Instant::now();
    let (dirty, count) = term.poll_read(Duration::from_millis(800)).unwrap();
    assert!(dirty);
    assert!(count >= 5);
    assert!(
        start.elapsed() < Duration::from_millis(300),
        "poll_read waited {:?} after draining",
        start.elapsed()
    );
    assert!(term.screen().contents().contains("hello"));
}

#[test]
fn mouse_reports_reach_a_program_that_asked_for_them() {
    let c = Config::parse(
        r#"agents={.m={.command="/bin/sh",.args={"-c","printf '\\033[?1000h\\033[?1006h'; stty raw -echo; dd bs=1 count=18 2>/dev/null | od -An -c"}}};"#,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 24, 80).unwrap();
    let start = Instant::now();
    // The program has not asked yet: the pane keeps the event.
    while term.screen().mouse_mode() == 0 {
        term.poll_read(Duration::from_millis(12)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(3))
    }
    assert!(term.mouse(Mouse::Press, Some(0), 0, 4, 2).unwrap());
    assert!(term.mouse(Mouse::Release, Some(0), 0, 4, 2).unwrap());
    while term.status.is_none() {
        term.poll_read(Duration::from_millis(12)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(3))
    }
    let text = term.screen().contents();
    assert!(
        text.contains("033   [   <   0   ;   5   ;   3   M"),
        "{text}"
    );
    assert!(text.contains("m"), "{text}");
}

#[test]
fn requested_size_is_applied_once_stable() {
    let c = Config::parse(r#"agents={.wait={.command="/bin/sh",.args={"-c","exec sleep 30"}}};"#)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut term = Agent::configured(&c)[0].spawn(dir.path(), 5, 40).unwrap();
    assert_eq!(term.screen().size(), (5, 40));
    term.request_size(12, 24).unwrap();
    assert_eq!(term.screen().size(), (5, 40));
    term.request_size(10, 20).unwrap();
    assert_eq!(term.screen().size(), (5, 40));
    // The final size of a drag is repeated on the next frame and applied.
    term.request_size(10, 20).unwrap();
    assert_eq!(term.screen().size(), (10, 20));
    // A request equal to the current size clears any pending change.
    term.request_size(14, 30).unwrap();
    term.request_size(10, 20).unwrap();
    term.request_size(10, 20).unwrap();
    assert_eq!(term.screen().size(), (10, 20));
}

#[test]
fn configured_agent_names_are_bounded_and_valid_names_preserved() {
    // The config parser caps identifiers at the same boundary, so use the
    // largest accepted name here and exercise truncation directly below.
    let long = "x".repeat(MAX_AGENT_NAME);
    let text = format!(r#"agents={{.{long}={{.command="/bin/sh"}}}};"#);
    let cfg = Config::parse(&text).unwrap();
    let agents = Agent::configured(&cfg);
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].name.len(), MAX_AGENT_NAME);
    assert!(agents[0].name.bytes().all(|b| b == b'x'));
    assert_eq!(bounded_agent_name("x".repeat(4096)).len(), MAX_AGENT_NAME);

    let cfg = Config::parse(r#"agents={.shell={.command="/bin/sh"},.a_b1={.command="/bin/sh"}};"#)
        .unwrap();
    let names: Vec<_> = Agent::configured(&cfg)
        .into_iter()
        .map(|agent| agent.name)
        .collect();
    assert_eq!(names, ["shell", "a_b1"]);

    let exact = "y".repeat(MAX_AGENT_NAME);
    assert_eq!(bounded_agent_name(exact.clone()), exact);
    let split = format!("{}é", "a".repeat(MAX_AGENT_NAME - 1));
    let bounded = bounded_agent_name(split);
    assert_eq!(bounded.len(), MAX_AGENT_NAME - 1);
    assert!(bounded.bytes().all(|b| b == b'a'));
}
