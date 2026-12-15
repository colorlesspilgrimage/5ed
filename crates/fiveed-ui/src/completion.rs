use super::*;
use std::collections::HashSet;

// Name, expansion, cursor and mark from the built-in 5ed snippets.
const SNIPPETS: &[(&str, &str, usize, usize)] = &[
    ("if", "if (){\n\n}\n", 4, 7),
    ("ifelse", "if (){\n\n}\nelse{\n\n}", 4, 7),
    (
        "forn",
        "for (node = ;\nnode != 0;\nnode = node->next){\n\n}\n",
        5,
        38,
    ),
    ("fori", "for (i = 0; i < ; i += 1){\n\n}\n", 5, 16),
    ("forj", "for (j = 0; j < ; j += 1){\n\n}\n", 5, 16),
    ("fork", "for (k = 0; k < ; k += 1){\n\n}\n", 5, 16),
    ("for", "for (;;){\n\n}\n", 5, 10),
    ("///", "////////////////////////////////", 32, 32),
    ("#guard", "#if !defined(Z)\n#define Z\n#endif\n", 0, 26),
    ("op+", "Z\noperator+(Z a, Z b){\n,\n}\n", 0, 23),
    ("op-", "Z\noperator-(Z a, Z b){\n,\n}\n", 0, 23),
    ("op*", "Z\noperator*(Z a, Z b){\n,\n}\n", 0, 23),
    ("op/", "Z\noperator/(Z a, Z b){\n,\n}\n", 0, 23),
    ("op+=", "Z&\noperator+=(Z &a, Z b){\n,\n}\n", 0, 26),
    ("op-=", "Z&\noperator-=(Z &a, Z b){\n,\n}\n", 0, 26),
    ("op*=", "Z&\noperator*=(Z &a, Z b){\n,\n}\n", 0, 26),
    ("op/=", "Z&\noperator/=(Z &a, Z b){\n,\n}\n", 0, 26),
    ("4command", "CUSTOM_COMMAND_SIG()\n{\n\n}\n", 19, 19),
    ("4app", "Application_Links *app", 22, 22),
];

pub(super) struct Completion {
    file: FileId,
    pane: usize,
    revision: u64,
    range: Range<usize>,
    candidates: Vec<Vec<u8>>,
    index: usize,
}
fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 128
}

impl Completion {
    fn valid(&self, editor: &Editor) -> bool {
        self.pane == editor.active
            && self.file == editor.panes[editor.active].file
            && self.revision == editor.buffer().revision()
            && self.range.end == editor.file().views[editor.active].cursor
    }
    fn new(e: &Editor) -> Option<Self> {
        let p = e.active;
        let id = e.panes[p].file;
        let pos = e.file().views[p].cursor;
        let b = e.buffer();
        let mut start = pos;
        while start > 0 && b.byte(start - 1).is_some_and(is_word) {
            start -= 1
        }
        if start == pos {
            return None;
        }
        let prefix = b.slice(start..pos);
        let mut seen = HashSet::new();
        let mut words = Vec::new();
        let active = e.files.slot(id);
        for (i, f) in e
            .files
            .iter()
            .enumerate()
            .cycle()
            .skip(active)
            .take(e.files.len())
        {
            if f.readonly {
                continue;
            }
            let bytes = f.doc.buffer.bytes();
            let mut hits = vec![];
            let mut offset = 0;
            for word in bytes.split(|&c| !is_word(c)) {
                let at = offset;
                offset += word.len() + 1;
                if word.len() > prefix.len()
                    && word.starts_with(&prefix)
                    && (i != active || at != start)
                {
                    hits.push((at.abs_diff(pos), word))
                }
            }
            if i == active {
                hits.sort_by_key(|&(distance, _)| distance)
            }
            for (_, word) in hits {
                if seen.insert(word.to_vec()) {
                    words.push(word.to_vec())
                }
            }
        }
        if words.is_empty() {
            return None;
        }
        words.push(prefix.into_owned());
        Some(Self {
            file: id,
            pane: p,
            revision: b.revision(),
            range: start..pos,
            candidates: words,
            index: 0,
        })
    }
    fn apply(&mut self, e: &mut Editor, index: usize) {
        let text = &self.candidates[index];
        let f = &mut e.files[self.file];
        f.change(self.pane, self.range.clone(), text);
        self.revision = f.doc.buffer.revision();
        self.range.end = self.range.start + text.len();
        self.index = (index + 1) % self.candidates.len()
    }
}
impl Editor {
    pub(super) fn complete(&mut self, dropdown: bool) {
        let state = self
            .completion
            .take()
            .filter(|s| s.valid(self))
            .or_else(|| Completion::new(self));
        if let Some(mut s) = state {
            if dropdown {
                self.ask(WordCompleteDropDown)
            } else {
                s.apply(self, s.index)
            }
            self.completion = Some(s)
        }
    }
    /// Snippet, completion and jump listers all come through `Query::choices`.
    pub(super) fn choice_list(&self, kind: command::ChoiceLister, filter: &str) -> Vec<Choice> {
        match kind {
            command::ChoiceLister::Snippet => SNIPPETS
                .iter()
                .enumerate()
                .filter(|(_, s)| s.0.contains(filter))
                .map(|(i, s)| {
                    let label = format!("{:12} {}", s.0, s.1.replace('\n', " "));
                    let (text, status) = label.split_once(' ').unwrap_or((&label, ""));
                    Choice {
                        text: text.trim_end().into(),
                        status: status.trim().into(),
                        action: ChoiceAction::Snippet(i),
                        ..Choice::default()
                    }
                })
                .collect(),
            command::ChoiceLister::Complete => self
                .completion
                .iter()
                .flat_map(|s| s.candidates.iter().take(s.candidates.len() - 1))
                .enumerate()
                .map(|(i, text)| (i, String::from_utf8_lossy(text).into_owned()))
                .filter(|(_, word)| word.contains(filter))
                .map(|(i, text)| Choice {
                    text,
                    action: ChoiceAction::Complete(i),
                    ..Choice::default()
                })
                .collect(),
            command::ChoiceLister::Jump => self.jump_choices(filter),
        }
    }
    /// The unfiltered item count for the lister's "matches / total" label.
    pub(super) fn choice_total(&self, kind: command::ChoiceLister) -> usize {
        match kind {
            command::ChoiceLister::Snippet => SNIPPETS.len(),
            command::ChoiceLister::Complete => self
                .completion
                .as_ref()
                .map_or(0, |s| s.candidates.len().saturating_sub(1)),
            command::ChoiceLister::Jump => self
                .jump_list
                .map_or(0, |slot| self.files[slot].list.hits.len()),
        }
    }
    pub(super) fn expand(&mut self, q: &CommandQuery) -> io::Result<()> {
        let choice = q
            .choices(self)
            .into_iter()
            .nth(q.selected)
            .ok_or_else(|| io::Error::other("No match"))?;
        let i = match choice.action {
            ChoiceAction::Snippet(i) => i,
            ChoiceAction::Complete(i) => i,
            _ => return Err(io::Error::other("No match")),
        };
        if command::lister(q.cmd) == Some(command::Lister::Choices(command::ChoiceLister::Complete))
        {
            let mut state = self
                .completion
                .take()
                .filter(|s| s.valid(self))
                .ok_or_else(|| io::Error::other("Buffer changed during completion"))?;
            state.apply(self, i);
            self.completion = Some(state);
            return Ok(());
        }
        let p = self.active;
        let f = &mut self.files[self.panes[p].file];
        let b = &f.doc.buffer;
        let pos = f.views[p].cursor;
        let line = b.line(b.row(pos));
        let base = b.slice(line.start..editing::leading(b, line.clone()).min(pos));
        let (_, text, cursor, mark) = SNIPPETS[i];
        let cfg = &self.build.settings;
        let unit = if cfg.flag("indent_with_tabs", false) {
            vec![b'\t']
        } else {
            vec![b' '; cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize]
        };
        let mut bytes = Vec::new();
        let nl = f.newline();
        let mut offsets = vec![];
        let mut depth = 0usize;
        for (i, c) in text.bytes().enumerate() {
            if c == b'}' {
                depth = depth.saturating_sub(1)
            }
            if i > 0 && text.as_bytes()[i - 1] == b'\n' {
                bytes.extend_from_slice(&base);
                for _ in 0..depth {
                    bytes.extend_from_slice(&unit)
                }
            }
            offsets.push(pos + bytes.len());
            if c == b'\n' {
                bytes.extend_from_slice(nl)
            } else {
                bytes.push(c)
            }
            if c == b'{' {
                depth += 1
            }
        }
        offsets.push(pos + bytes.len());
        f.change(p, pos..pos, &bytes);
        f.views[p] = View {
            cursor: offsets[cursor.min(text.len())],
            mark: Some(offsets[mark.min(text.len())]),
        };
        Ok(())
    }
}
