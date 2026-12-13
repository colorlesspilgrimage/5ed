use super::*;
use fiveed_render::{Rect, Renderer};
use fiveed_terminal::{Agent, Color, Terminal};
use std::time::{Duration, Instant};

pub(super) struct Agents {
    pub pane: usize,
    pub definitions: Vec<Agent>,
    sessions: Vec<Terminal>,
    pub follow: bool,
    pub shown: bool,
    pub activity: Option<(String, Instant)>,
}
impl Agents {
    pub fn destination(&self) -> usize {
        usize::from(self.pane == 0)
    }
    pub fn new(cfg: &Config) -> Self {
        Self {
            pane: 1,
            definitions: Agent::configured(cfg),
            sessions: vec![],
            follow: cfg.flag("agent_follow_edits", false),
            shown: false,
            activity: None,
        }
    }
    pub fn current(&self) -> Option<&Terminal> {
        self.sessions.last().filter(|_| self.shown)
    }
    pub fn current_mut(&mut self) -> Option<&mut Terminal> {
        self.sessions.last_mut().filter(|_| self.shown)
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
            if self.panes[self.agents.destination()].file != r.file
                || self.files[r.file].doc.buffer.revision() != r.revision
                || !self.agents.follow
                || !self.agents.shown
                || self.active != self.agents.pane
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
        let active = self.agents.sessions.len().checked_sub(1);
        for (i, term) in self.agents.sessions.iter_mut().enumerate() {
            match term.poll_for(budget) {
                Ok(dirty) => changed |= dirty && self.agents.shown && Some(i) == active,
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
    pub(super) fn scroll_agent(&mut self, lines: isize) {
        if let Some(term) = self.agents.current_mut() {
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
        self.active == self.agents.pane && self.agents.current().is_some()
    }
    pub(super) fn open_agent(&mut self, index: usize) -> io::Result<()> {
        let spec = self
            .agents
            .definitions
            .get(index)
            .ok_or_else(|| io::Error::other("No matching agent"))?;
        let sessions = &mut self.agents.sessions;
        if let Some(i) = sessions.iter().position(|t| t.name == spec.name) {
            let term = sessions.remove(i);
            sessions.push(term)
        } else {
            if sessions.len() >= 8 {
                return Err(io::Error::other("Eight agents already open"));
            }
            let cwd = self
                .build
                .project
                .as_ref()
                .map_or(&self.build.directory, |p| &p.root);
            sessions.push(spec.spawn(cwd, self.rows as u16, self.cols as u16)?)
        }
        if !self.agents.shown {
            self.agents.pane = self.other()?;
        }
        self.agents.shown = true;
        self.active = self.agents.pane;
        Ok(())
    }
    pub(super) fn agent_command(&mut self, cmd: Command) -> io::Result<()> {
        if !self.agent_focused() {
            return Ok(());
        }
        let term = self.agents.current_mut().unwrap();
        match cmd {
            AgentClose | KillBuffer => {
                self.agents.sessions.pop();
                self.agents.shown = !self.agents.sessions.is_empty();
                if !self.agents.shown {
                    self.active = self.agents.destination()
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
    r: &mut Renderer,
    rect: Rect,
    active: bool,
    colors: [u32; 4],
) {
    let [back, ink, accent, pop] = colors;
    let follow = agents.follow;
    let Some(t) = agents.current_mut() else {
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
