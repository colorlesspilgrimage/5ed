use super::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Clipboard {
    history: VecDeque<Vec<u8>>,
    publish: bool,
    last: Option<PasteRange>,
    collected: Vec<String>,
}
/// An interactive multi-paste in progress, owned by `Query::MultiPaste`.
pub(super) struct Multi {
    file: FileId,
    pane: usize,
    revision: Option<u64>,
    range: Range<usize>,
    count: usize,
    old_to_new: bool,
}
struct PasteRange {
    file: FileId,
    pane: usize,
    revision: u64,
    range: Range<usize>,
    index: usize,
}

impl Clipboard {
    pub(super) fn record(&mut self, data: Vec<u8>, publish: bool) {
        self.push(data, publish);
    }
    /// Add a clip and report whether it differs from the latest one.
    fn push(&mut self, data: Vec<u8>, publish: bool) -> bool {
        self.publish = publish;
        if self.history.front() == Some(&data) {
            return false;
        }
        self.last = None;
        self.history.push_front(data);
        let mut bytes = 0;
        for (i, entry) in self.history.iter().enumerate() {
            bytes += entry.len();
            if i >= 64 || (i > 0 && bytes > 16 << 20) {
                self.history.truncate(i);
                break;
            }
        }
        true
    }
    pub(super) fn top(&self) -> &[u8] {
        self.history.front().map_or(&[], Vec::as_slice)
    }
    pub(super) fn reset(&mut self) {
        self.last = None
    }
    /// The previous paste, if the next command can extend it.
    fn chained(&self, file: FileId, f: &File, pane: usize) -> Option<&PasteRange> {
        self.last.as_ref().filter(|last| {
            last.file == file
                && last.pane == pane
                && last.revision == f.doc.buffer.revision()
                && f.views[pane].cursor == last.range.end
                // Notepad-like mode drops the mark after each command.
                && f.views[pane].mark.is_none_or(|m| m == last.range.start)
        })
    }
    fn remember(&mut self, file: FileId, f: &File, pane: usize, index: usize) {
        let v = f.views[pane];
        self.last = Some(PasteRange {
            file,
            pane,
            revision: f.doc.buffer.revision(),
            range: v.selection().unwrap_or(v.cursor..v.cursor),
            index,
        })
    }
    pub(super) fn paste(&mut self, f: &mut File, paste: Paste<'_>) {
        let Paste {
            file,
            pane,
            intent,
            notepad,
            cfg,
            tab,
        } = paste;
        if self.history.is_empty() {
            return;
        }
        let pos = f.views[pane].cursor;
        let chained = self
            .chained(file, f, pane)
            .map(|l| (l.range.clone(), l.index));
        let index = match (intent.kind, chained) {
            (command::PasteKind::Next, Some((range, index))) => {
                let index = (index + 1) % self.history.len();
                f.change(pane, range.clone(), &self.history[index]);
                f.views[pane].mark = Some(range.start);
                index
            }
            (command::PasteKind::Multi, Some((range, index))) => {
                // Append the next older clip on its own line and select it.
                let index = (index + 1) % self.history.len();
                let mut text = vec![b'\n'];
                text.extend_from_slice(&self.history[index]);
                f.change(pane, range.end..range.end, &text);
                f.views[pane].mark = Some(range.end + 1);
                index
            }
            (command::PasteKind::New, _)
            | (command::PasteKind::Next | command::PasteKind::Multi, None) => {
                let range = f.views[pane]
                    .selection()
                    .filter(|_| notepad)
                    .unwrap_or(pos..pos);
                let start = range.start;
                f.change(pane, range, &self.history[0]);
                f.views[pane].mark = Some(start);
                0
            }
        };
        // Like the reference editor, only code buffers have indentation rules.
        if intent.indents && f.code {
            f.indent(pane, command::IndentMode::Range, cfg, tab)
        }
        self.remember(file, f, pane, index)
    }
}

/// The editor state a clipboard paste needs besides the target buffer.
pub(super) struct Paste<'a> {
    file: FileId,
    pane: usize,
    intent: command::PasteIntent,
    notepad: bool,
    cfg: &'a Config,
    tab: usize,
}
impl Editor {
    pub(super) fn clipboard_command(&mut self, cmd: Command) -> io::Result<()> {
        let Some(role) = command::clipboard_role(cmd) else {
            return Ok(());
        };
        let p = self.active;
        self.panes[p].scrolled = false;
        let id = self.panes[p].file;
        match role {
            command::ClipboardRole::Clear => {
                self.clipboard = Default::default();
                return Ok(());
            }
            command::ClipboardRole::Collect => {
                self.clipboard.collected.clear();
                self.ask(cmd);
                return Ok(());
            }
            _ => (),
        }
        if self.files[id].readonly {
            return Err(io::Error::other("Read-only buffer"));
        }
        if self.clipboard.history.is_empty() {
            return Ok(());
        }
        match role {
            command::ClipboardRole::Clear | command::ClipboardRole::Collect => (),
            command::ClipboardRole::MultiInteractive => {
                let query = self.start_multi_paste(1);
                self.set_query(query)
            }
            command::ClipboardRole::MultiInteractiveQuick => self.ask(cmd),
            command::ClipboardRole::Paste(intent) => self.clipboard.paste(
                &mut self.files[id],
                Paste {
                    file: id,
                    pane: p,
                    intent,
                    notepad: self.session.notepad,
                    cfg: &self.build.settings,
                    tab: self.view.tab,
                },
            ),
        }
        Ok(())
    }
    /// Answer to "How many slots to paste". Like the reference editor,
    /// text that is not a number pastes one slot.
    pub(super) fn answer_multi_paste_count(&mut self, input: &str) -> Option<Query> {
        let count = input.trim().parse::<usize>().unwrap_or(0);
        self.start_multi_paste(count.clamp(1, self.clipboard.history.len().max(1)))
    }
    fn start_multi_paste(&mut self, count: usize) -> Option<Query> {
        let p = self.active;
        let id = self.panes[p].file;
        if self.files[id].readonly || self.clipboard.history.is_empty() {
            return None;
        }
        let pos = self.files[id].views[p].cursor;
        let mut multi = Multi {
            file: id,
            pane: p,
            revision: None,
            range: pos..pos,
            count,
            old_to_new: true,
        };
        self.refresh_multi_paste(&mut multi);
        Some(Query::MultiPaste(multi))
    }
    /// Replace the interactive paste range with the current selection of
    /// clips. Returns false once the buffer or pane no longer matches.
    fn refresh_multi_paste(&mut self, m: &mut Multi) -> bool {
        let Some(f) = self.files.get_mut(m.file) else {
            return false;
        };
        if self.panes.get(m.pane).is_none_or(|p| p.file != m.file)
            || m.revision.is_some_and(|r| r != f.doc.buffer.revision())
            || m.range.end > f.doc.buffer.len()
        {
            return false;
        }
        m.count = m.count.clamp(1, self.clipboard.history.len());
        let mut clips: Vec<&[u8]> = self
            .clipboard
            .history
            .iter()
            .take(m.count)
            .map(Vec::as_slice)
            .collect();
        if m.old_to_new {
            clips.reverse()
        }
        let text = clips.join(&b'\n');
        if m.revision.is_none() || f.doc.buffer.slice(m.range.clone()).as_ref() != text {
            let start = m.range.start;
            f.change(m.pane, m.range.clone(), &text);
            f.views[m.pane].mark = Some(start);
            m.range = start..start + text.len();
            m.revision = Some(f.doc.buffer.revision());
        }
        true
    }
    /// Up and Down change how many clips are pasted and R reverses their
    /// order. Any other key leaves the query open untouched.
    pub(super) fn multi_paste_key(&mut self, m: &mut Multi, key: &str, mods: u8) -> bool {
        let plain = mods & !SHIFT == 0;
        match key {
            "Up" if plain => m.count = m.count.saturating_sub(1).max(1),
            "Down" if plain => m.count += 1,
            "R" if plain => m.old_to_new = !m.old_to_new,
            _ => return true,
        }
        self.refresh_multi_paste(m)
    }
    /// Escape removes the interactive paste text and drops the query.
    pub(super) fn multi_paste_abort(&mut self, m: &Multi) {
        if let Some(f) = self.files.get_mut(m.file)
            && Some(f.doc.buffer.revision()) == m.revision
        {
            f.change(m.pane, m.range.clone(), b"");
            f.views[m.pane].mark = None;
        }
    }
    /// Collection mode owns every key until Escape.
    pub(super) fn collect_clips_key(&mut self, key: &str) -> bool {
        if key != "Escape" {
            return true;
        }
        self.clipboard.collected.clear();
        false
    }
    /// Footer text while a clipboard mode owns the keyboard.
    pub(super) fn clipboard_bar(&self, q: &Query) -> Option<String> {
        match q {
            Query::CollectClips => Some(format!(
                "Collecting clipboard changes   Esc stop   {} collected",
                self.clipboard.collected.len()
            )),
            Query::MultiPaste(_) => Some(
                "Up/Down condense or expand   R reverse order   Return finish   Esc abort".into(),
            ),
            _ => None,
        }
    }
    /// Clips gathered by collection mode, oldest first, as one line each.
    pub(super) fn collected_clips(&self) -> &[String] {
        &self.clipboard.collected
    }
    /// True while clipboard collection mode records every new selection.
    pub fn collecting_clipboard(&self) -> bool {
        matches!(self.query, Some(Query::CollectClips))
    }
    /// Report a failed desktop clipboard read in the footer.
    pub fn clipboard_error(&mut self, e: &io::Error) {
        self.session.message = format!("Clipboard: {e}")
    }
    /// Only request Wayland selection contents on a paste action.
    pub fn needs_selection(&self, key: &str, mods: u8) -> bool {
        let cmd = match self.focus() {
            Focus::Query => {
                if key == "V" && mods == fiveed_config::CONTROL {
                    return true;
                }
                if key != "Return" {
                    return false;
                }
                self.query
                    .as_ref()
                    .filter(|q| q.is_command_lister())
                    .and_then(|q| q.selected_command(self))
            }
            Focus::Git => return key == "V" && mods == fiveed_config::CONTROL,
            _ => self.key_command(key, mods),
        };
        match cmd.map(command::selection_need) {
            Some(command::SelectionNeed::Always) => true,
            // Extending a paste uses the history as it was, like the
            // reference editor. A new paste reads the desktop first.
            Some(command::SelectionNeed::IfNotChained) => {
                let p = self.active;
                let id = self.panes[p].file;
                self.clipboard.chained(id, &self.files[id], p).is_none()
            }
            Some(command::SelectionNeed::Never) | None => false,
        }
    }
    pub fn accept_selection(&mut self, text: String) {
        // Keep original bytes when a binary selection comes back from the
        // desktop as the UTF-8 representation we published.
        if self
            .clipboard
            .history
            .front()
            .is_some_and(|s| String::from_utf8_lossy(s) == text)
        {
            return;
        }
        // External selections may carry terminal/control bytes; keep newlines
        // and tabs, drop every other control character.
        let text = if text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            text.chars()
                .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
                .collect::<String>()
        } else {
            text
        };
        let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let line: String = line.chars().take(200).collect();
        if self.clipboard.push(text.into_bytes(), false) && self.collecting_clipboard() {
            self.clipboard.collected.push(line)
        }
    }
    pub fn take_selection(&mut self) -> Option<String> {
        std::mem::take(&mut self.clipboard.publish)
            .then(|| String::from_utf8_lossy(self.clipboard.top()).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(bytes: &[u8], clips: &[&str]) -> Editor {
        let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
        let (bindings, _) = Bindings::load(&cfg);
        let mut e = Editor::new(&Config::default(), bindings, Config::default(), "");
        e.files[0].doc.buffer = Buffer::new(bytes.to_vec());
        for clip in clips {
            e.accept_selection(clip.to_string())
        }
        e
    }
    fn text(e: &Editor) -> String {
        String::from_utf8_lossy(&e.buffer().bytes()).into_owned()
    }

    #[test]
    fn paste_and_indent_indents_the_pasted_lines_in_code() {
        let mut e = editor(b"{\n\n}", &["a;\n  b;"]);
        e.files[0].code = true;
        e.files[0].views[0].cursor = 2;
        e.run(PasteAndIndent).unwrap();
        assert_eq!(text(&e), "{\n    a;\n    b;\n}");
        // The indented paste can still be cycled.
        e.accept_selection("c;".into());
        e.clipboard.reset();
        e.files[0].views[0] = View::default();
        e.files[0].doc.buffer = Buffer::new(b"{\n\n}".to_vec());
        e.files[0].views[0].cursor = 2;
        e.run(PasteAndIndent).unwrap();
        e.run(PasteNextAndIndent).unwrap();
        assert_eq!(text(&e), "{\n    a;\n    b;\n}");
    }

    #[test]
    fn paste_and_indent_leaves_text_buffers_alone() {
        let mut e = editor(b"{\n\n}", &["  a;"]);
        e.files[0].views[0].cursor = 2;
        e.run(PasteAndIndent).unwrap();
        assert_eq!(text(&e), "{\n  a;\n}");
    }

    #[test]
    fn multi_paste_appends_older_clips_on_new_lines() {
        let mut e = editor(b"", &["one", "two", "three"]);
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "three");
        e.run(MultiPaste).unwrap();
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "three\ntwo\none");
        // The last clip is selected, like the reference editor.
        assert_eq!(e.file().views[0].selection(), Some(10..13));
        // Moving away starts a fresh paste.
        e.input("Home", 0, None);
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "three\ntwo\nthreeone");
    }

    #[test]
    fn interactive_multi_paste_expands_reverses_and_aborts() {
        let mut e = editor(b"<>", &["one", "two", "three"]);
        e.files[0].views[0].cursor = 1;
        e.run(MultiPasteInteractive).unwrap();
        assert_eq!(text(&e), "<three>");
        e.input("Down", 0, None);
        assert_eq!(text(&e), "<two\nthree>");
        e.input("Down", 0, None);
        e.input("Down", 0, None);
        assert_eq!(text(&e), "<one\ntwo\nthree>");
        e.input("R", 0, Some("r"));
        assert_eq!(text(&e), "<three\ntwo\none>");
        e.input("Up", 0, None);
        e.input("X", 0, Some("x"));
        assert_eq!(text(&e), "<three\ntwo>");
        e.input("Return", 0, None);
        assert!(e.query.is_none());
        assert_eq!(text(&e), "<three\ntwo>");

        e.run(MultiPasteInteractive).unwrap();
        e.input("Down", 0, None);
        e.input("Escape", 0, None);
        assert!(e.query.is_none());
        assert_eq!(text(&e), "<three\ntwo>");
    }

    #[test]
    fn quick_multi_paste_starts_from_a_typed_count() {
        let mut e = editor(b"", &["one", "two", "three"]);
        e.run(MultiPasteInteractiveQuick).unwrap();
        e.input("2", 0, Some("2"));
        e.input("Return", 0, None);
        assert_eq!(text(&e), "two\nthree");
        assert!(matches!(e.query, Some(Query::MultiPaste(_))));
        e.input("Return", 0, None);
        e.run(MultiPasteInteractiveQuick).unwrap();
        e.input("9", 0, Some("9"));
        e.input("Return", 0, None);
        assert_eq!(text(&e), "two\nthreeone\ntwo\nthree");
        e.input("Escape", 0, None);
        e.run(MultiPasteInteractiveQuick).unwrap();
        e.input("x", 0, Some("x"));
        e.input("Return", 0, None);
        assert_eq!(text(&e), "two\nthreethree");
    }

    #[test]
    fn collection_mode_records_each_new_selection_until_escape() {
        let mut e = editor(b"", &["before"]);
        e.run(BeginClipboardCollectionMode).unwrap();
        assert!(e.collecting_clipboard());
        e.accept_selection("first\nsecond line".into());
        e.accept_selection("first\nsecond line".into());
        e.accept_selection("next".into());
        e.input("A", 0, Some("a"));
        assert_eq!(text(&e), "");
        assert_eq!(e.collected_clips(), ["first", "next"]);
        e.input("Escape", 0, None);
        assert!(!e.collecting_clipboard());
        assert!(e.collected_clips().is_empty());
        e.run(MultiPaste).unwrap();
        e.run(MultiPaste).unwrap();
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "next\nfirst\nsecond line\nbefore");
    }

    #[test]
    fn clearing_the_clipboard_makes_pastes_do_nothing() {
        let mut e = editor(b"", &["one", "two"]);
        e.run(Paste).unwrap();
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "two\none");
        e.run(ClearClipboard).unwrap();
        e.run(MultiPaste).unwrap();
        assert_eq!(text(&e), "two\none");
    }

    #[test]
    fn external_selection_drops_control_characters_but_keeps_newlines_and_tabs() {
        let mut e = editor(b"", &[]);
        e.accept_selection("ok\x1b[31m\u{9b}\x07\tline\nnext".into());
        e.run(Paste).unwrap();
        let out = text(&e);
        assert!(
            !out.chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        );
        assert_eq!(out, "ok[31m\tline\nnext");

        // Our own binary selection still round-trips untouched through the
        // UTF-8 representation the desktop returns.
        let mut e = editor(b"", &[]);
        e.clipboard.record(b"raw\xffbytes".to_vec(), true);
        let published = e.take_selection().unwrap();
        assert_eq!(published, "raw\u{fffd}bytes");
        e.accept_selection(published);
        e.run(Paste).unwrap();
        assert_eq!(e.buffer().bytes().as_ref(), b"raw\xffbytes");
    }
}
