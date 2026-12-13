use super::*;
use fiveed_render::{Rect, Renderer};
use fiveed_terminal::{Agent, Color, Terminal};
use std::time::{Duration, Instant};

/// Each session is shown in at most one pane, as in the C++ editor where
/// every agent buffer has its own view. `panes[i]` is the pane slot that
/// shows `sessions[i]`, or `None` while the session runs out of sight.
pub(super) struct Agents {
    pub definitions: Vec<Agent>,
    sessions: Vec<Terminal>,
    panes: Vec<Option<usize>>,
    pub follow: bool,
    pub activity: Option<(String, Instant)>,
}
impl Agents {
    pub fn new(cfg: &Config) -> Self {
        Self {
            definitions: Agent::configured(cfg),
            sessions: vec![],
            panes: vec![],
            follow: cfg.flag("agent_follow_edits", false),
            activity: None,
        }
    }
    fn index(&self, pane: usize) -> Option<usize> {
        self.panes.iter().position(|&p| p == Some(pane))
    }
    /// The session drawn in `pane`, if any.
    pub fn session(&self, pane: usize) -> Option<&Terminal> {
        self.index(pane).map(|i| &self.sessions[i])
    }
    pub fn session_mut(&mut self, pane: usize) -> Option<&mut Terminal> {
        self.index(pane).map(|i| &mut self.sessions[i])
    }
    /// The editor pane that follow mode moves: the first pane that does not
    /// show an agent.
    pub fn destination(&self, panes: usize) -> Option<usize> {
        (0..panes).find(|&p| self.index(p).is_none())
    }
    /// The pane now shows a file instead of its session.
    pub fn hide(&mut self, pane: usize) {
        if let Some(i) = self.index(pane) {
            self.panes[i] = None
        }
    }
    /// Keep pane slots in step with the layout: `pane` was inserted.
    pub fn inserted(&mut self, pane: usize) {
        for p in self.panes.iter_mut().flatten() {
            if *p >= pane {
                *p += 1
            }
        }
    }
    /// `pane` was removed; a session shown there keeps running unseen.
    pub fn removed(&mut self, pane: usize) {
        self.hide(pane);
        for p in self.panes.iter_mut().flatten() {
            if *p > pane {
                *p -= 1
            }
        }
    }
    pub fn swapped(&mut self, a: usize, b: usize) {
        for p in self.panes.iter_mut().flatten() {
            if *p == a {
                *p = b
            } else if *p == b {
                *p = a
            }
        }
    }
    pub fn source(&self, path: &Path) -> Option<String> {
        if !self.follow {
            return None;
        }
        self.sessions
            .iter()
            .filter(|t| t.status.is_none() && path.starts_with(&t.cwd))
            .max_by_key(|t| t.last_activity)
            .map(|t| t.name.clone())
    }
}
impl Editor {
    pub fn running_agent(&self) -> bool {
        self.replay.is_some() || self.agents.sessions.iter().any(|s| s.status.is_none())
    }
    pub fn poll_agents(&mut self) -> bool {
        let mut changed = false;
        if let Some(r) = &mut self.replay {
            let dest = self.agents.destination(self.panes.len());
            if dest.is_none_or(|d| self.panes[d].file != r.file)
                || self.files[r.file].doc.buffer.revision() != r.revision
                || !self.agents.follow
                || self.agents.session(self.active).is_none()
                || !r.advance()
            {
                self.replay = None
            }
            changed = true
        }
        let running = self
            .agents
            .sessions
            .iter()
            .filter(|t| t.status.is_none())
            .count();
        let budget = Duration::from_millis(12) / running.max(1) as u32;
        for (term, pane) in self.agents.sessions.iter_mut().zip(&self.agents.panes) {
            match term.poll_for(budget) {
                Ok(dirty) => changed |= dirty && pane.is_some(),
                Err(e) => self.message = e.to_string(),
            }
        }
        if self
            .agents
            .activity
            .as_ref()
            .is_some_and(|(_, stamp)| stamp.elapsed() > Duration::from_millis(1500))
        {
            self.agents.activity = None;
            changed = true
        }
        changed
    }
    pub(super) fn scroll_agent(&mut self, pane: usize, lines: isize) {
        if let Some(term) = self.agents.session_mut(pane) {
            if term.screen().alternate_screen() {
                for _ in 0..lines.unsigned_abs().min(12) {
                    let _ = term.input(if lines > 0 { "Up" } else { "Down" }, 0, None);
                }
            } else {
                term.scroll(lines)
            }
        }
    }
    pub(super) fn agent_focused(&self) -> bool {
        self.agents.session(self.active).is_some()
    }
    /// Show an agent in a new pane right of the active one, starting it
    /// unless it already runs. A session that is already shown gets focus.
    pub(super) fn open_agent(&mut self, index: usize) -> io::Result<()> {
        let spec = self
            .agents
            .definitions
            .get(index)
            .ok_or_else(|| io::Error::other("No matching agent"))?;
        let existing = self
            .agents
            .sessions
            .iter()
            .position(|t| t.name == spec.name);
        if let Some(pane) = existing.and_then(|i| self.agents.panes[i]) {
            self.active = pane;
            return Ok(());
        }
        let started = match existing {
            Some(_) => None,
            None if self.agents.sessions.len() >= 8 => {
                return Err(io::Error::other("Eight agents already open"));
            }
            None => {
                let cwd = self
                    .build
                    .project
                    .as_ref()
                    .map_or(&self.build.directory, |p| &p.root);
                Some(spec.spawn(cwd, self.rows as u16, self.cols as u16)?)
            }
        };
        // A failed split drops a new session, which reaps its process.
        self.split(true)?;
        let i = existing.unwrap_or_else(|| {
            self.agents.sessions.extend(started);
            self.agents.panes.push(None);
            self.agents.sessions.len() - 1
        });
        self.active += 1;
        self.agents.panes[i] = Some(self.active);
        Ok(())
    }
    pub(super) fn agent_command(&mut self, cmd: Command) -> io::Result<()> {
        let Some(i) = self.agents.index(self.active) else {
            return Ok(());
        };
        let term = &mut self.agents.sessions[i];
        match cmd {
            AgentClose | KillBuffer => {
                self.agents.sessions.remove(i);
                self.agents.panes.remove(i);
                self.close_panel();
                if self.agent_focused() {
                    self.active = self.agents.destination(self.panes.len()).unwrap_or(0)
                }
            }
            AgentFollowToggle => self.agents.follow = !self.agents.follow,
            AgentCopyScreen => self
                .clipboard
                .record(term.screen().contents().into_bytes(), true),
            AgentPaste => term.paste(self.clipboard.top())?,
            AgentScrollPageUp => term.scroll(self.rows as isize),
            AgentScrollPageDown => term.scroll(-(self.rows as isize)),
            _ => (),
        }
        Ok(())
    }
}

fn color(c: Color, default: u32) -> u32 {
    const BASE: [u32; 16] = [
        0x171a20, 0xe05666, 0x68ca92, 0xe9c65e, 0x6099ee, 0xb779e0, 0x69c5df, 0xc9cdd5, 0x78848c,
        0xff7c78, 0x83edb0, 0xffdf80, 0x8db8ff, 0xdd99ff, 0x80eaff, 0xffffff,
    ];
    let rgb = match c {
        Color::Default => return default,
        Color::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        Color::Idx(n @ 0..=15) => BASE[n as usize],
        Color::Idx(n @ 232..) => u32::from(8 + (n - 232) * 10) * 0x010101,
        Color::Idx(n) => {
            let n = n - 16;
            let channel = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            u32::from_be_bytes([0, channel(n / 36), channel(n / 6 % 6), channel(n % 6)])
        }
    };
    rgb | 0xff000000
}

pub(super) fn draw(
    agents: &mut Agents,
    pane: usize,
    r: &mut Renderer,
    rect: Rect,
    active: bool,
    colors: [u32; 4],
) {
    let [back, ink, accent, pop] = colors;
    let follow = agents.follow;
    let Some(t) = agents.session_mut(pane) else {
        return;
    };
    let rows = (rect.h / r.height).max(2) as u16;
    let cols = (rect.w / r.cell).max(2) as u16;
    if let Err(e) = t.resize(rows, cols) {
        r.text(rect.x, rect.y, &e.to_string(), accent, false);
        return;
    }
    let screen = t.screen();
    r.text(
        rect.x,
        rect.y - 34,
        &format!("*agent: {}*", t.name),
        if active { accent } else { ink },
        true,
    );
    let status = if let Some(exit) = t.status {
        exit.to_string()
    } else if screen.scrollback() > 0 {
        format!("{} lines back", screen.scrollback())
    } else if follow {
        "FOLLOW".into()
    } else {
        "TERMINAL".into()
    };
    r.text(rect.x + 60, rect.y + rect.h + 5, &status, pop, true);
    r.clip = rect;
    let (rows, cols) = screen.size();
    for y in 0..rows {
        for x in 0..cols {
            let Some(c) = screen.cell(y, x) else { continue };
            let mut fg = color(c.fgcolor(), ink);
            let mut bg = color(c.bgcolor(), back);
            if c.inverse() {
                std::mem::swap(&mut fg, &mut bg)
            }
            if active
                && !screen.hide_cursor()
                && screen.scrollback() == 0
                && screen.cursor_position() == (y, x)
            {
                bg = accent;
                fg = back;
            }
            let left = rect.x + i32::from(x) * r.cell;
            let top = rect.y + i32::from(y) * r.height;
            if bg != back {
                r.rect(Rect::new(left, top, r.cell, r.height), bg)
            }
            if c.has_contents() {
                r.text(left, top, c.contents(), fg, false);
            }
            if c.underline() {
                r.rect(Rect::new(left, top + r.height - 1, r.cell, 1), fg)
            }
        }
    }
}
