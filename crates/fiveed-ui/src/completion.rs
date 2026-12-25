use super::*;
use crate::ident::is_word;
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

/// Bounds for one completion scan: input is bounded so Tab cannot walk an
/// unbounded open-buffer set, and candidate rows are capped for the dropdown.
const MAX_SCAN_BYTES: usize = 1 << 20;
const MAX_CANDIDATES: usize = 8192;
const MAX_WORD_BYTES: usize = 4096;
const CHUNK: usize = 64 << 10;

pub(super) struct Completion {
    file: FileId,
    pane: usize,
    revision: u64,
    range: Range<usize>,
    candidates: Vec<Vec<u8>>,
    index: usize,
    id: u64,
}

impl Completion {
    pub(super) fn fingerprint(&self) -> (u64, u64, usize, usize) {
        (
            self.id,
            self.revision,
            self.range.end,
            self.candidates.len(),
        )
    }
    fn valid(&self, editor: &Editor) -> bool {
        self.pane == editor.active
            && self.file == editor.panes[editor.active].file
            && self.revision == editor.buffer().revision()
            && self.range.end == editor.file().views[editor.active].cursor
    }

    /// Scan `b` in bounded chunks for words starting with `prefix`, calling
    /// `on_match(at, word)` in buffer order. Never copies the whole buffer.
    fn scan_words(
        b: &Buffer,
        range: Range<usize>,
        prefix: &[u8],
        budget: &mut usize,
        mut on_match: impl FnMut(usize, &[u8]),
    ) {
        let mut next = range.start;
        let mut word_start = 0usize;
        let mut word_len = 0usize;
        let mut word_buf = Vec::new();
        let mut word_match = true;
        // A range that starts in the middle of a word must not invent a
        // candidate from that partial word.
        if range.start > 0
            && b.byte(range.start).is_some_and(is_word)
            && b.byte(range.start - 1).is_some_and(is_word)
        {
            word_len = 1;
            word_match = false;
        }
        while next < range.end && *budget > 0 {
            let take = (range.end - next).min(CHUNK).min(*budget);
            let cow = b.slice(next..next + take);
            let bytes = cow.as_ref();
            *budget -= bytes.len();
            for (i, &c) in bytes.iter().enumerate() {
                if is_word(c) {
                    if word_len == 0 {
                        word_start = next + i;
                        word_match = true;
                        word_buf.clear();
                    }
                    if word_match {
                        if word_len < prefix.len() {
                            if c != prefix[word_len] {
                                word_match = false;
                                word_buf.clear();
                            } else {
                                word_buf.push(c);
                            }
                        } else if word_buf.len() < MAX_WORD_BYTES {
                            word_buf.push(c);
                        } else {
                            word_match = false;
                            word_buf.clear();
                        }
                    }
                    word_len += 1;
                } else {
                    if word_match
                        && word_len > prefix.len()
                        && word_len <= MAX_WORD_BYTES
                        && word_buf.len() == word_len
                    {
                        on_match(word_start, &word_buf);
                    }
                    word_len = 0;
                    word_match = true;
                    word_buf.clear();
                }
            }
            next += take;
        }
        if word_match
            && word_len > prefix.len()
            && word_len <= MAX_WORD_BYTES
            && word_buf.len() == word_len
            // Do not emit a word cut off by a bounded window.
            && !(range.end < b.len()
                && b.byte(range.end - 1).is_some_and(is_word)
                && b.byte(range.end).is_some_and(is_word))
        {
            on_match(word_start, &word_buf);
        }
    }

    fn new(e: &Editor) -> Option<Self> {
        let p = e.active;
        let id = e.panes[p].file;
        let pos = e.file().views[p].cursor;
        let b = e.buffer();
        let mut start = pos;
        let min_start = pos.saturating_sub(MAX_WORD_BYTES);
        while start > min_start && b.byte(start - 1).is_some_and(is_word) {
            start -= 1
        }
        if start == pos {
            return None;
        }
        if start == min_start && start > 0 && b.byte(start - 1).is_some_and(is_word) {
            return None;
        }
        let prefix = b.slice(start..pos);
        let prefix = prefix.as_ref();
        let mut seen = HashSet::new();
        let mut words: Vec<Vec<u8>> = Vec::new();
        let active = e.files.slot(id)?;
        let mut budget = MAX_SCAN_BYTES;
        let has_other = e.files.iter().any(|f| f.id != id && !f.readonly);
        // Active buffer first: when it exceeds the scan budget, take a
        // window around the cursor so nearby words still win. Leave half the
        // budget for the other buffers when there are any.
        {
            let len = b.len();
            let mut active_budget = if has_other { budget / 2 } else { budget };
            let range = if len <= active_budget {
                0..len
            } else {
                let start_at = pos.saturating_sub(active_budget / 2);
                start_at..(start_at + active_budget).min(len)
            };
            let mut hits: Vec<(usize, Vec<u8>)> = Vec::new();
            let cap = active_budget;
            Self::scan_words(b, range, prefix, &mut active_budget, |at, word| {
                if at != start && hits.len() < MAX_CANDIDATES {
                    hits.push((at.abs_diff(pos), word.to_vec()));
                }
            });
            budget = budget.saturating_sub(cap - active_budget);
            hits.sort_by_key(|&(distance, _)| distance);
            for (_, word) in hits {
                if words.len() >= MAX_CANDIDATES {
                    break;
                }
                if seen.insert(word.clone()) {
                    words.push(word)
                }
            }
        }
        for f in e
            .files
            .iter()
            .cycle()
            .skip(active + 1)
            .take(e.files.len().saturating_sub(1))
        {
            if f.readonly || budget == 0 || words.len() >= MAX_CANDIDATES {
                continue;
            }
            let bytes = &f.doc.buffer;
            if bytes.is_empty() {
                continue;
            }
            Self::scan_words(bytes, 0..bytes.len(), prefix, &mut budget, |_at, word| {
                if words.len() < MAX_CANDIDATES && !seen.contains(word) {
                    let owned = word.to_vec();
                    seen.insert(owned.clone());
                    words.push(owned);
                }
            });
        }
        if words.is_empty() {
            return None;
        }
        words.push(prefix.to_vec());
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Some(Self {
            file: id,
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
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
    pub(super) fn completion_fingerprint(&self) -> Option<(u64, u64, usize, usize)> {
        self.completion.as_ref().map(Completion::fingerprint)
    }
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
    /// Snapshot candidates shown by the completion lister (the last entry is
    /// the typed prefix itself and is not offered).
    fn completion_candidates(&self) -> impl Iterator<Item = (usize, &[u8])> + '_ {
        self.completion
            .iter()
            .flat_map(|s| {
                s.candidates
                    .iter()
                    .take(s.candidates.len().saturating_sub(1))
            })
            .enumerate()
            .map(|(i, text)| (i, text.as_slice()))
    }
    fn snippet_matches(s: &(&str, &str, usize, usize), filter: &str) -> bool {
        s.0.contains(filter)
    }
    fn completion_match<'a>(text: &'a [u8], filter: &str) -> Option<std::borrow::Cow<'a, str>> {
        let shown = String::from_utf8_lossy(text);
        shown.contains(filter).then_some(shown)
    }
    /// Snippet, completion and jump listers all come through `Query::choices`.
    pub(super) fn choice_list(&self, kind: command::ChoiceLister, filter: &str) -> Vec<Choice> {
        match kind {
            command::ChoiceLister::Snippet => SNIPPETS
                .iter()
                .enumerate()
                .filter(|(_, s)| Self::snippet_matches(s, filter))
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
                .completion_candidates()
                .filter_map(|(i, text)| {
                    Self::completion_match(text, filter).map(|shown| Choice {
                        text: shown.into_owned(),
                        action: ChoiceAction::Complete(i),
                        ..Choice::default()
                    })
                })
                .collect(),
            command::ChoiceLister::Jump => self.jump_choices(filter),
        }
    }
    /// Number of rows [`Editor::choice_list`] would return, without
    /// allocating the rows.
    pub(super) fn choice_list_len(&self, kind: command::ChoiceLister, filter: &str) -> usize {
        match kind {
            command::ChoiceLister::Snippet => SNIPPETS
                .iter()
                .filter(|s| Self::snippet_matches(s, filter))
                .count(),
            command::ChoiceLister::Complete => self
                .completion_candidates()
                .filter(|(_, text)| Self::completion_match(text, filter).is_some())
                .count(),
            command::ChoiceLister::Jump => self.jump_choices_len(filter),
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
                .session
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

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with(bytes: Vec<u8>) -> Editor {
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        e.files[0].doc.buffer = Buffer::new(bytes);
        let len = e.files[0].doc.buffer.len();
        e.files[0].views[0].cursor = len;
        e
    }

    #[test]
    fn completion_scan_is_bounded_and_finds_nearby_words() {
        let mut bytes = b"unique_start ".to_vec();
        bytes.extend_from_slice(&b"zx ".repeat(1 << 19));
        bytes.extend_from_slice(b"unique_tail uni");
        let e = editor_with(bytes);
        let started = std::time::Instant::now();
        let c = Completion::new(&e).expect("candidates");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(c.candidates.iter().any(|w| w == b"unique_tail"));
        assert!(!c.candidates.iter().any(|w| w == b"unique_start"));
        assert_eq!(c.candidates.last().unwrap(), b"uni");
    }

    #[test]
    fn completion_candidates_are_capped() {
        use std::io::Write as _;
        let mut bytes = Vec::new();
        for i in 0..12_000 {
            let _ = write!(&mut bytes, "w{i} ");
        }
        bytes.extend_from_slice(b"w");
        let e = editor_with(bytes);
        let started = std::time::Instant::now();
        let c = Completion::new(&e).expect("candidates");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(c.candidates.len() <= MAX_CANDIDATES + 1);
        assert_eq!(c.candidates.last().unwrap(), b"w");
    }

    #[test]
    fn choice_list_and_len_share_snippet_and_completion_filtering() {
        let mut e = editor_with(b"unique".to_vec());
        let file = e.files[0].id;
        let revision = e.files[0].doc.buffer.revision();
        e.completion = Some(Completion {
            file,
            pane: e.active,
            revision,
            range: 0..0,
            candidates: vec![b"alpha".to_vec(), b"beta".to_vec(), b"al".to_vec()],
            index: 0,
            id: 7,
        });
        for filter in ["", "for", "op", "al", "AL", "zzz"] {
            let snippets = e.choice_list(command::ChoiceLister::Snippet, filter);
            assert_eq!(
                snippets.len(),
                e.choice_list_len(command::ChoiceLister::Snippet, filter),
                "snippet count for {filter:?}"
            );
            let completes = e.choice_list(command::ChoiceLister::Complete, filter);
            assert_eq!(
                completes.len(),
                e.choice_list_len(command::ChoiceLister::Complete, filter),
                "completion count for {filter:?}"
            );
        }
        let completes = e.choice_list(command::ChoiceLister::Complete, "al");
        assert_eq!(
            completes
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["alpha"]
        );
        assert_eq!(
            e.choice_list(command::ChoiceLister::Jump, "").len(),
            e.choice_list_len(command::ChoiceLister::Jump, "")
        );
        assert_eq!(
            e.choice_list_len(command::ChoiceLister::Jump, "x"),
            e.jump_choices_len("x")
        );
    }
}
