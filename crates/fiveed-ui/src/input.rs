//! Input ownership: one `Focus` value decides which owner receives a key.
use super::*;

/// Who owns keyboard input right now. Each mode's handler owns its
/// preconditions; `dispatch` never probes modes in an ordered ladder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Focus {
    Query,
    Git,
    Agent(usize),
    Editor,
}

impl Editor {
    /// Whether the active pane shows an agent session. Key maps and hints use
    /// this even while a query overlays the pane.
    pub(super) fn agent_focused(&self) -> bool {
        self.agent_pane().is_some()
    }
    pub(super) fn agent_pane(&self) -> Option<usize> {
        self.agents.session(self.active).map(|_| self.active)
    }
    /// The single authoritative answer to "who owns input right now?".
    pub(super) fn focus(&self) -> Focus {
        if self.query.is_some() {
            Focus::Query
        } else if self.git.as_ref().is_some_and(|g| g.focus) {
            Focus::Git
        } else if let Some(pane) = self.agent_pane() {
            Focus::Agent(pane)
        } else {
            Focus::Editor
        }
    }
    /// True when replay or macro recording must not feed keys to an owner.
    pub(super) fn input_guarded(&self) -> bool {
        self.agent_focused()
            || self.git.is_some()
            || self
                .query
                .as_ref()
                .is_some_and(Query::requires_manual_input)
    }

    fn begin_key(&mut self, key: &str, mods: u8) {
        if self.query.is_none()
            && !self
                .key_command(key, mods)
                .is_some_and(command::keeps_completion)
        {
            self.completion = None;
        }
        self.end_drag();
        self.panes[self.active].scrolled = false;
        self.session.message.clear();
    }

    pub(super) fn dispatch(&mut self, key: &str, mods: u8, text: Option<&str>) {
        if !self
            .key_command(key, mods)
            .is_some_and(command::extends_paste)
        {
            self.clipboard.reset()
        }
        match self.focus() {
            Focus::Query => {
                self.begin_key(key, mods);
                self.query_key(key, mods, text);
            }
            Focus::Git => {
                if !self.git_key(key, mods, text) {
                    self.begin_key(key, mods);
                    self.after_git(key, mods, text);
                }
            }
            Focus::Agent(pane) => {
                if self.git_shortcut(key, mods) {
                    return;
                }
                self.begin_key(key, mods);
                self.agent_key(pane, key, mods, text);
            }
            Focus::Editor => {
                if self.git_shortcut(key, mods) {
                    return;
                }
                if self.start_key(key, mods) {
                    return;
                }
                self.begin_key(key, mods);
                self.editor_key(key, mods, text);
            }
        }
    }

    /// Keys owned by the start surface while it is visible: j/k and the arrows
    /// move the selection, Enter opens the selected recent project. Only bare
    /// keys are consumed; everything else falls through to the normal handler.
    fn start_key(&mut self, key: &str, mods: u8) -> bool {
        if mods != 0 || !self.start_visible() {
            return false;
        }
        match key {
            "J" | "j" | "Down" => {
                self.ensure_recents();
                self.start.step(1);
                true
            }
            "K" | "k" | "Up" => {
                self.ensure_recents();
                self.start.step(-1);
                true
            }
            "Return" | "Enter" => {
                self.ensure_recents();
                let Some(path) = self
                    .start
                    .recents
                    .get(self.start.selected)
                    .map(|recent| recent.path.clone())
                else {
                    return true;
                };
                if let Err(e) = self.load_project(&path) {
                    self.session.message = e.to_string();
                }
                true
            }
            _ => false,
        }
    }

    /// Query mode: the open Query owns every key and its preconditions.
    fn query_key(&mut self, key: &str, mods: u8, text: Option<&str>) {
        let Some(q) = self.query.take() else {
            return;
        };
        let before = q.lister_key();
        // A key may open a follow-up query (a confirmation, say) while `self.query`
        // is empty; keep that instead of installing the handler's `None`.
        match q.key(self, key, mods, text) {
            Ok(Some(next)) => self.replace_query(before, Some(next)),
            Ok(None) => {
                if self.query.is_none() {
                    self.lister_folded = false;
                }
            }
            Err(e) => {
                self.session.message = e.to_string();
                if self.query.is_none() {
                    self.lister_folded = false;
                }
            }
        }
    }

    /// Git mode declines a key only after clearing focus; hand it to the owner
    /// that has focus now.
    fn after_git(&mut self, key: &str, mods: u8, text: Option<&str>) {
        match self.focus() {
            Focus::Agent(pane) => self.agent_key(pane, key, mods, text),
            _ => self.editor_key(key, mods, text),
        }
    }

    /// Agent pane mode: bound agent commands run as commands, everything else
    /// goes to the terminal session shown in `pane`.
    fn agent_key(&mut self, pane: usize, key: &str, mods: u8, text: Option<&str>) {
        let result = if let Some(cmd) = self.key_command(key, mods) {
            self.run(cmd)
        } else {
            let Some(term) = self.agents.session_mut(pane) else {
                return;
            };
            term.input(key, mods, text)
        };
        if let Err(e) = result {
            self.session.message = e.to_string()
        }
    }

    fn editor_key(&mut self, key: &str, mods: u8, text: Option<&str>) {
        self.replay = None;
        self.agents.activity = None;
        let mut command = self.key_command(key, mods);
        let mut extend = false;
        if self.session.notepad
            && mods & SHIFT != 0
            && command.is_none()
            && matches!(
                key,
                "Up" | "Down" | "Right" | "Left" | "Home" | "End" | "PageUp" | "PageDown"
            )
        {
            command = self.key_command(key, mods & !SHIFT);
            extend = true;
        }
        if let Some(cmd) = command {
            let result = if cmd == ProjectFkeyCommand {
                let fkey = match key {
                    "0" => "F10".into(),
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => format!("F{key}"),
                    _ => key.into(),
                };
                self.project_key(&fkey)
            } else if extend {
                let p = self.active;
                let file = self.panes[p].file;
                let v = self.files[file].views[p];
                let result = self.run(cmd);
                if self.panes.get(p).is_some_and(|pane| pane.file == file) {
                    let f = &mut self.files[file];
                    f.views[p].mark = Some(v.mark.unwrap_or(v.cursor).min(f.doc.buffer.len()))
                }
                result
            } else {
                self.run(cmd)
            };
            if let Err(e) = result {
                self.session.message = e.to_string()
            }
        } else if mods & !SHIFT == 0 {
            match key {
                "Return" => self.newline(),
                "Tab" => self.insert(b"\t"),
                _ => {
                    if let Some(s) = text {
                        self.insert(s.as_bytes())
                    }
                }
            }
        }
    }

    pub(super) fn insert(&mut self, text: &[u8]) {
        let p = self.active;
        let f = &mut self.files[self.panes[p].file];
        if f.readonly {
            return;
        }
        let pos = f.views[p].cursor;
        let selection = f.views[p].selection().filter(|_| self.session.notepad);
        let before = selection.clone().unwrap_or(pos..pos);
        f.change(p, before.clone(), text);
        if self.session.notepad {
            f.views[p].mark = None
        }
        // write_text_and_auto_indent: layout punctuation reindents the lines.
        if f.code && text.iter().any(|c| b";:{}()[]#\n\t".contains(c)) {
            let at = f.views[p].cursor;
            // The old selection end is no longer a position in the edited text.
            let span = before.start..at;
            f.indent_span(p, span, true, &self.build.settings, self.view.tab)
        }
    }

    pub(super) fn newline(&mut self) {
        let b = self.buffer();
        let mut text = self.file().newline().to_vec();
        if self.file().code {
            let pos = self.file().views[self.active].cursor;
            let line = b.line(b.row(pos));
            // Copy at most a bounded run of indentation from a pathological
            // whitespace-only line.
            let mut at = line.start;
            let lead_stop = pos.min(line.start.saturating_add(editing::MAX_SCAN));
            while at < lead_stop {
                match b.byte(at) {
                    Some(c @ (b' ' | b'\t')) => {
                        text.push(c);
                        at += 1
                    }
                    _ => break,
                }
            }
            // Whether the prefix before the cursor ends with an open brace,
            // scanning back over trailing blanks without copying the line.
            let mut end = pos;
            let back_stop = line.start.max(pos.saturating_sub(editing::MAX_SCAN));
            while end > back_stop && b.byte(end - 1).is_some_and(|c| c.is_ascii_whitespace()) {
                end -= 1
            }
            if end > line.start && b.byte(end - 1) == Some(b'{') {
                let cfg = &self.build.settings;
                if cfg.flag("indent_with_tabs", false) {
                    text.push(b'\t')
                } else {
                    text.extend(std::iter::repeat_n(
                        b' ',
                        cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize,
                    ));
                }
            }
        }
        self.insert(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code_editor(bytes: &[u8]) -> Editor {
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        e.files[0].code = true;
        e.files[0].doc.buffer = Buffer::new(bytes.to_vec());
        e
    }

    #[test]
    fn newline_preserves_normal_indentation_and_braces() {
        let mut e = code_editor(b"{\n    foo");
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = e.files[id].doc.buffer.len();
        e.newline();
        assert_eq!(e.buffer().bytes().as_ref(), b"{\n    foo\n    ");
        let mut e = code_editor(b"{\n    if (x) {");
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = e.files[id].doc.buffer.len();
        e.newline();
        assert_eq!(e.buffer().bytes().as_ref(), b"{\n    if (x) {\n        ");
    }

    #[test]
    fn newline_caps_leading_blanks_on_a_giant_line() {
        let bytes = vec![b' '; editing::MAX_SCAN * 4];
        let mut e = code_editor(&bytes);
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = bytes.len();
        let started = std::time::Instant::now();
        e.newline();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        let b = e.buffer();
        assert!(b.len() <= bytes.len() + 1 + editing::MAX_SCAN);
        assert_eq!(b.byte(bytes.len()), Some(b'\n'));
        let tail = b.len() - bytes.len() - 1;
        assert_eq!(tail, editing::MAX_SCAN);
    }
}
