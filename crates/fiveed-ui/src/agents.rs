use super::*;
use fiveed_render::{Rect, Renderer};
use fiveed_terminal::{Agent, Color, DirWatch, Mouse, Terminal, selection_span};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Each session is shown in at most one pane, as in the C++ editor where
/// every agent buffer has its own view. `panes[i]` is the pane slot that
/// shows `sessions[i]`, or `None` while the session runs out of sight.
#[derive(Default)]
pub(super) struct Agents {
    pub definitions: Vec<Agent>,
    sessions: Vec<Terminal>,
    panes: Vec<Option<usize>>,
    pub follow: bool,
    pub activity: Option<(String, Instant)>,
    /// `agent_open_touched_files`: watchers keyed by session name.
    open_touched: bool,
    touched: Vec<Touched>,
    /// Where each shown session was drawn: pane, x, y, cell and row height.
    pub(super) grid: Vec<(usize, [i32; 4])>,
    /// The shown session and button that a mouse press went to.
    held: Option<(usize, u8)>,
    /// Shift, Alt and Control as the window last saw them.
    pub mods: u8,
    /// The editor pane that had focus last.
    pub editor: usize,
}

/// The files one session wrote that were opened for it.
struct Touched {
    name: String,
    watch: Option<DirWatch>,
    opened: Vec<PathBuf>,
    told: bool,
}
const MAX_TOUCHED: usize = 32;
impl Agents {
    pub fn new(cfg: &Config) -> Self {
        Self {
            definitions: Agent::configured(cfg),
            follow: cfg.flag("agent_follow_edits", false),
            open_touched: cfg.flag("agent_open_touched_files", false),
            ..Default::default()
        }
    }
    fn index(&self, pane: usize) -> Option<usize> {
        self.panes.iter().position(|&p| p == Some(pane))
    }
    /// The session drawn in `pane`, if any.
    pub fn session(&self, pane: usize) -> Option<&Terminal> {
        self.index(pane).and_then(|i| self.sessions.get(i))
    }
    pub fn session_mut(&mut self, pane: usize) -> Option<&mut Terminal> {
        self.index(pane).and_then(|i| self.sessions.get_mut(i))
    }
    pub fn sessions_mut(&mut self) -> impl Iterator<Item = &mut Terminal> {
        self.sessions.iter_mut()
    }
    /// The editor pane that follow mode moves: the one used last, or else the
    /// first pane that does not show an agent.
    pub fn destination(&self, panes: usize) -> Option<usize> {
        Some(self.editor)
            .filter(|&p| p < panes && self.index(p).is_none())
            .or_else(|| (0..panes).find(|&p| self.index(p).is_none()))
    }
    /// The pane now shows a file instead of its session.
    pub fn hide(&mut self, pane: usize) {
        if let Some(i) = self.index(pane) {
            self.panes[i] = None
        }
    }
    /// Keep pane slots in step with the layout: `pane` was inserted.
    pub fn inserted(&mut self, pane: usize) {
        if self.editor >= pane {
            self.editor += 1
        }
        for p in self.panes.iter_mut().flatten() {
            if *p >= pane {
                *p += 1
            }
        }
    }
    /// `pane` was removed; a session shown there keeps running unseen.
    pub fn removed(&mut self, pane: usize) {
        self.hide(pane);
        if self.editor > pane {
            self.editor -= 1
        }
        for p in self.panes.iter_mut().flatten() {
            if *p > pane {
                *p -= 1
            }
        }
    }
    pub fn swapped(&mut self, a: usize, b: usize) {
        if self.editor == a {
            self.editor = b
        } else if self.editor == b {
            self.editor = a
        }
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
    /// Whether the last `poll_agents` read output from a terminal session.
    pub fn agent_flowed(&self) -> bool {
        self.session.agent_flowed
    }
    pub fn poll_agents(&mut self) -> bool {
        self.note_editor();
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
        let budget = Duration::from_millis(6) / running.max(1) as u32;
        let mut flowed = false;
        for (term, pane) in self.agents.sessions.iter_mut().zip(&self.agents.panes) {
            match term.poll_read(budget) {
                Ok((dirty, bytes)) => {
                    changed |= dirty && pane.is_some();
                    flowed |= bytes != 0;
                }
                Err(e) => self.session.message = e.to_string(),
            }
        }
        self.session.agent_flowed = flowed;
        changed |= self.open_touched();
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
    /// Remember the editor pane in use, so follow mode moves that one.
    fn note_editor(&mut self) {
        if self.agents.session(self.active).is_none() {
            self.agents.editor = self.active
        }
    }
    /// Open text files that an agent finished writing under its directory,
    /// without taking a pane. With follow on, the destination pane shows
    /// them. A newly created file is not replayed.
    fn open_touched(&mut self) -> bool {
        if !self.agents.open_touched {
            return false;
        }
        let sessions = &self.agents.sessions;
        self.agents
            .touched
            .retain(|t| sessions.iter().any(|s| s.name == t.name));
        let mut found = vec![];
        let mut notes = vec![];
        for s in sessions {
            let i = match self.agents.touched.iter().position(|t| t.name == s.name) {
                Some(i) => i,
                None => {
                    let watch = DirWatch::open(&s.cwd).ok();
                    self.agents.touched.push(Touched {
                        name: s.name.clone(),
                        watch,
                        opened: vec![],
                        told: false,
                    });
                    self.agents.touched.len() - 1
                }
            };
            let t = &mut self.agents.touched[i];
            let Some(watch) = &mut t.watch else { continue };
            for path in std::iter::from_fn(|| watch.next_file()).take(MAX_TOUCHED) {
                if t.opened.contains(&path)
                    || self.files.iter().any(|f| f.doc.path() == Some(&path))
                {
                    continue;
                }
                if t.opened.len() >= MAX_TOUCHED {
                    if !t.told {
                        t.told = true;
                        notes.push(format!("agent: it wrote more files than the pane opens ({MAX_TOUCHED}). The rest are not opened."));
                    }
                    continue;
                }
                t.opened.push(path.clone());
                found.push((t.name.clone(), path));
            }
            if watch.truncated && !t.told {
                t.told = true;
                notes.push("agent: there are too many directories to watch. Files in some of them are not opened.".into());
            }
            // The final writes of a finished program are already queued.
            if s.status.is_some() {
                t.watch = None
            }
        }
        let changed = !found.is_empty() || !notes.is_empty();
        for note in notes {
            self.log_to_messages(&note)
        }
        for (name, path) in found {
            if let Err(e) = self.open(&path, None) {
                self.log_to_messages(&format!(
                    "agent {name}: cannot open {}: {e}",
                    path.display()
                ));
                continue;
            }
            self.log_to_messages(&format!("agent {name}: opened {}", path.display()));
            if self.agents.follow && self.agents.session(self.active).is_some() {
                let Some(id) = self
                    .files
                    .iter()
                    .find(|f| f.doc.path() == Some(&path))
                    .map(|f| f.id)
                else {
                    continue;
                };
                let Some(dest) = self.agents.destination(self.panes.len()) else {
                    continue;
                };
                self.replay = None;
                self.show(dest, id);
                self.files[id].views[dest].cursor = 0;
                self.agents.activity = Some((name, Instant::now()));
            }
        }
        changed
    }
    pub fn set_modifiers(&mut self, mods: u8) {
        self.agents.mods = mods
    }
    /// The cell of the session shown in `pane` under a point.
    fn agent_cell(&self, pane: usize, x: i32, y: i32, clamp: bool) -> Option<(i32, i32)> {
        let &(_, [left, top, cell, height]) = self.agents.grid.iter().find(|g| g.0 == pane)?;
        let (rows, cols) = self.agents.session(pane)?.screen().size();
        let (col, row) = ((x - left).div_euclid(cell), (y - top).div_euclid(height));
        let inside = (0..i32::from(cols)).contains(&col) && (0..i32::from(rows)).contains(&row);
        if inside {
            Some((col, row))
        } else if clamp {
            Some((
                col.clamp(0, i32::from(cols) - 1),
                row.clamp(0, i32::from(rows) - 1),
            ))
        } else {
            None
        }
    }
    fn agent_report(
        &mut self,
        pane: usize,
        kind: Mouse,
        button: Option<u8>,
        x: i32,
        y: i32,
        clamp: bool,
    ) -> bool {
        let mods = self.agents.mods;
        let Some((col, row)) = self.agent_cell(pane, x, y, clamp) else {
            return false;
        };
        let Some(term) = self.agents.session_mut(pane) else {
            return false;
        };
        match term.mouse(kind, button, mods, col, row) {
            Ok(asked) => asked,
            Err(e) => {
                self.session.message = e.to_string();
                true
            }
        }
    }
    /// A button went down or up over the agent pane under the pointer. True
    /// when the program took it or it began or ended a selection. Shift
    /// keeps the event for the editor, as in xterm, which selects text
    /// instead. A release always goes to the pane that got the press.
    pub fn agent_button(&mut self, x: i32, y: i32, button: u8, pressed: bool) -> bool {
        self.agent_button_at(x, y, button, pressed, Instant::now())
    }
    pub(super) fn agent_button_at(
        &mut self,
        x: i32,
        y: i32,
        button: u8,
        pressed: bool,
        now: Instant,
    ) -> bool {
        if !pressed {
            if let Some((pane, held)) = self.agents.held {
                if held != button {
                    return false;
                }
                self.agents.held = None;
                self.agent_report(pane, Mouse::Release, Some(button), x, y, true);
                return true;
            }
            let term = self.agents.sessions.iter_mut().find(|t| t.selecting());
            return button == 0 && term.map(Terminal::select_finish).is_some();
        }
        let Some(pane) = self.panel_at(x, y) else {
            return false;
        };
        if self.agents.session(pane).is_none() {
            return false;
        }
        if self.agents.mods & fiveed_config::SHIFT == 0
            && self.agent_report(pane, Mouse::Press, Some(button), x, y, false)
        {
            self.agents.held = Some((pane, button));
            if let Some(term) = self.agents.session_mut(pane) {
                term.select_clear();
            }
            return true;
        }
        if button != 0 {
            return false;
        }
        let Some((col, row)) = self.agent_cell(pane, x, y, false) else {
            return false;
        };
        let Some(term) = self.agents.session_mut(pane) else {
            return false;
        };
        term.select_start(row as usize, col as usize, now);
        true
    }
    /// The button that selects text is down: move the end of the selection
    /// to the pointer. Above or below the pane it also scrolls a line.
    fn agent_drag(&mut self, x: i32, y: i32) -> Option<bool> {
        let i = self.agents.sessions.iter().position(Terminal::selecting)?;
        let Some(pane) = self.agents.panes[i] else {
            self.agents.sessions[i].select_finish();
            return Some(false);
        };
        let &(_, [_, top, _, height]) = self.agents.grid.iter().find(|g| g.0 == pane)?;
        let term = &mut self.agents.sessions[i];
        let rows = i32::from(term.screen().size().0);
        if y < top {
            term.scroll(1)
        } else if y >= top + rows * height {
            term.scroll(-1)
        }
        if let Some((col, row)) = self.agent_cell(pane, x, y, true) {
            self.agents.sessions[i].select_extend(row as usize, col as usize)
        }
        Some(true)
    }
    /// The pointer moved. Drags go to the pane that got the press. All
    /// other motion reaches only the focused pane.
    pub fn agent_motion(&mut self, x: i32, y: i32) -> bool {
        if let Some((pane, button)) = self.agents.held {
            return self.agent_report(pane, Mouse::Motion, Some(button), x, y, true);
        }
        if let Some(moved) = self.agent_drag(x, y) {
            return moved;
        }
        let focused = self.active;
        if self.agents.session(focused).is_none()
            || self.agents.mods & fiveed_config::SHIFT != 0
            || self.panel_at(x, y) != Some(focused)
        {
            return false;
        }
        self.agent_report(focused, Mouse::Motion, None, x, y, false)
    }
    /// Wheel steps for a program that asked for the mouse.
    pub(super) fn agent_wheel(&mut self, pane: usize, x: i32, y: i32, lines: isize) -> bool {
        if self.agents.mods & fiveed_config::SHIFT != 0 {
            return false;
        }
        let kind = if lines > 0 {
            Mouse::WheelUp
        } else {
            Mouse::WheelDown
        };
        let asked = self
            .agents
            .session(pane)
            .is_some_and(|t| t.screen().mouse_mode() != 0);
        if asked {
            for _ in 0..lines.unsigned_abs().min(12) {
                self.agent_report(pane, kind, None, x, y, true);
            }
        }
        asked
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
    /// Show an agent in a new pane right of the active one, starting it
    /// unless it already runs. A session that is already shown gets focus.
    pub(super) fn open_agent(&mut self, index: usize) -> io::Result<()> {
        self.note_editor();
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
        if let Some(pane) = existing.and_then(|i| self.agents.panes.get(i).copied().flatten()) {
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
                Some(spec.spawn(cwd, self.session.rows as u16, self.session.cols as u16)?)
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
        let Some(term) = self.agents.sessions.get_mut(i) else {
            return Ok(());
        };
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
            AgentCopyScreen => match term.selected_text() {
                Some(text) if text.is_empty() => (),
                Some(text) => self.clipboard.record(text.into_bytes(), true),
                None => self
                    .clipboard
                    .record(term.screen().contents().into_bytes(), true),
            },
            AgentPaste => term.paste(self.clipboard.top())?,
            AgentScrollPageUp => term.scroll(self.session.rows as isize),
            AgentScrollPageDown => term.scroll(-(self.session.rows as isize)),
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
    colors: [u32; 6],
    show_title: bool,
) {
    let [back, ink, accent, pop, select, selected_ink] = colors;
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
    let (name, exit) = (t.name.clone(), t.status);
    let back_lines = t.scrollback();
    if show_title {
        let title = clean_limited(&format!("*agent: {name}*"), 1024);
        let color = if active { accent } else { ink };
        r.text(rect.x, rect.y - 34, &title, color, true);
    }
    let status = if let Some(exit) = exit {
        exit.to_string()
    } else if back_lines > 0 {
        format!("{back_lines} lines back")
    } else if follow {
        "FOLLOW".into()
    } else {
        "TERMINAL".into()
    };
    r.text(rect.x + 60, rect.y + rect.h + 5, &status, pop, true);
    let (cell_w, cell_h) = (r.cell, r.height);
    agents.grid.retain(|g| g.0 != pane);
    agents.grid.push((pane, [rect.x, rect.y, cell_w, cell_h]));
    let Some(t) = agents.session(pane) else {
        return;
    };
    let screen = t.screen();
    r.clip = rect;
    let (rows, cols) = screen.size();
    let cursor = screen.cursor_position();
    let selection = t.selection();
    for y in 0..rows {
        let line = screen.view_line(usize::from(y), back_lines);
        let span = selection.and_then(|ends| {
            selection_span(ends, screen.line_id(usize::from(y), back_lines), line)
        });
        for x in 0..cols {
            let c = &line[usize::from(x)];
            let mut fg = color(c.fgcolor(), ink);
            let mut bg = color(c.bgcolor(), back);
            if c.inverse() {
                std::mem::swap(&mut fg, &mut bg)
            }
            if span.is_some_and(|(first, last)| (first..=last).contains(&usize::from(x))) {
                bg = select;
                fg = selected_ink;
            }
            if active && screen.cursor_visible() && back_lines == 0 && cursor == (y, x) {
                bg = accent;
                fg = back;
            }
            let left = rect.x + i32::from(x) * r.cell;
            let top = rect.y + i32::from(y) * r.height;
            if bg != back {
                r.rect(Rect::new(left, top, r.cell, r.height), bg)
            }
            if let Some(ch) = c.character() {
                r.text(left, top, ch.encode_utf8(&mut [0; 4]), fg, false);
            }
            if c.underline() {
                r.rect(Rect::new(left, top + r.height - 1, r.cell, 1), fg)
            }
            if c.strike() {
                r.rect(Rect::new(left, top + r.height / 2, r.cell, 1), fg)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lookup_tolerates_missing_sessions() {
        let mut agents = Agents::default();
        agents.panes.push(Some(0));
        assert!(agents.session(0).is_none());
        assert!(agents.session_mut(0).is_none());
        agents.panes.push(None);
        assert!(agents.session(1).is_none());
        assert!(agents.session_mut(1).is_none());
    }
}
