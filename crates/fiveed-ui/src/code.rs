//! Commands that need a current lexical snapshot, even just after typing.
use super::*;
use fiveed_syntax::{Category, Kind::*, Token};
use std::borrow::Cow;

/// Largest prefix a synchronous auto-indent pass may copy and lex.
pub(super) const MAX_SYNC_INDENT_BYTES: usize = 64 << 10;

impl File {
    pub(super) fn tokens(&self) -> Cow<'_, [Token]> {
        if self.indexed == Some(self.doc.buffer.revision()) {
            Cow::Borrowed(&self.syntax.tokens)
        } else {
            Cow::Owned(fiveed_syntax::Lexer::new(&self.doc.buffer.bytes()).collect())
        }
    }

    pub(super) fn scope(&mut self, p: usize, action: command::ScopeAction) {
        let v = self.views[p];
        let pos = v.cursor;
        let mut stack = vec![];
        let mut pairs = vec![];
        for t in self.tokens().iter().filter(|t| !t.preprocessor()) {
            match t.kind() {
                BraceOp => stack.push(t.at()),
                BraceCl => {
                    if let Some(start) = stack.pop() {
                        pairs.push(start..t.end())
                    }
                }
                _ => (),
            }
        }
        pairs.sort_unstable_by_key(|s| s.start);
        let selection = v.selection().filter(|r| pairs.contains(r));
        let which = match action {
            command::ScopeAction::Delete => {
                if let Some(range) = selection
                    && !self.readonly
                {
                    let b = &self.doc.buffer;
                    let first = b.line(b.row(range.start));
                    let last = b.line(b.row(range.end));
                    let mut a = range.start..range.start + 1;
                    let mut z = range.end - 1..range.end;
                    if first.start != last.start {
                        if b.slice(first.clone()).trim_ascii() == b"{" {
                            a = first.start..b.start(b.row(range.start) + 1)
                        }
                        if b.slice(last.clone()).trim_ascii() == b"}" {
                            z = last.start..b.start(b.row(range.end) + 1)
                        }
                    }
                    self.doc
                        .buffer
                        .edit(
                            &[
                                Edit {
                                    range: a,
                                    text: b"",
                                },
                                Edit {
                                    range: z,
                                    text: b"",
                                },
                            ],
                            &mut self.views,
                        )
                        .expect("disjoint delimiters");
                }
                return;
            }
            command::ScopeAction::Select(which) => which,
        };
        let contains = |r: &&Range<usize>| r.start < pos && pos < r.end;
        let prev = || pairs.iter().rev().find(|r| r.start < pos);
        let scope = match which {
            command::ScopeSelect::Surrounding => pairs.iter().rev().find(contains),
            command::ScopeSelect::SurroundingMaximal => pairs.iter().find(contains),
            command::ScopeSelect::NextAbsolute => pairs.iter().find(|r| r.start > pos),
            command::ScopeSelect::NextAfterCurrent => pairs
                .iter()
                .find(|r| r.start > selection.as_ref().map_or(pos, |s| s.end)),
            command::ScopeSelect::PrevAbsolute => prev(),
            command::ScopeSelect::PrevTopMost => {
                prev().and_then(|near| pairs.iter().find(|r| r.contains(&near.start)))
            }
        };
        if let Some(r) = scope {
            self.views[p] = View {
                cursor: r.start,
                mark: Some(r.end),
            }
        }
    }

    pub(super) fn indent(&mut self, p: usize, mode: command::IndentMode, cfg: &Config, tab: usize) {
        let b = &self.doc.buffer;
        let v = self.views[p];
        let span = match mode {
            command::IndentMode::WholeFile => 0..b.len(),
            command::IndentMode::Range => v.selection().unwrap_or(v.cursor..v.cursor),
            command::IndentMode::Line => v.cursor..v.cursor,
        };
        self.indent_span(p, span, mode != command::IndentMode::WholeFile, cfg, tab)
    }

    /// Indent the lines that `span` touches. With `past_blanks`, a cursor in
    /// the new leading blanks moves to the first character of its line.
    pub(super) fn indent_span(
        &mut self,
        p: usize,
        span: Range<usize>,
        past_blanks: bool,
        cfg: &Config,
        tab: usize,
    ) {
        let b = &self.doc.buffer;
        let width = cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize;
        let tabs = cfg.flag("indent_with_tabs", false);
        let last = b.row(span.end);
        // Recompute indentation synchronously only when the prefix that must
        // be lexed is bounded. Larger files keep their existing leading
        // whitespace until an explicit whole-buffer pass or the worker index;
        // otherwise every typed punctuation key would copy and lex the file.
        let prefix_end = b.start(last + 1);
        if prefix_end <= MAX_SYNC_INDENT_BYTES {
            let layout = if self.indexed == Some(b.revision()) {
                indent_columns(b, &self.syntax.tokens, last, width, tab)
            } else {
                // Keep lexical context from the start, including multiline comments,
                // without copying or tokenizing the untouched tail after each edit.
                let prefix = b.slice(0..prefix_end);
                layout_from_tokens(b, fiveed_syntax::Lexer::new(&prefix), last, width, tab)
            };
            let mut replacements = vec![];
            for (row, &(cols, inside)) in layout.iter().enumerate().skip(b.row(span.start)) {
                if inside {
                    continue;
                }
                let line = b.line(row);
                let begin = editing::leading(b, line.clone());
                let prefix = indent_bytes(cols, tabs, tab);
                if b.slice(line.start..begin).as_ref() != prefix {
                    replacements.push((line.start..begin, prefix))
                }
            }
            let edits: Vec<_> = replacements
                .iter()
                .map(|(range, text)| Edit {
                    range: range.clone(),
                    text,
                })
                .collect();
            self.doc
                .buffer
                .edit(&edits, &mut self.views)
                .expect("ordered indentation prefixes");
        }
        if past_blanks {
            let b = &self.doc.buffer;
            let at = self.views[p].cursor;
            self.views[p].cursor = at.max(editing::leading(b, b.line(b.row(at))))
        }
    }
}
/// The indentation column of each row up to `last`, and whether the row
/// starts inside a token from an earlier row, such as a block comment.
pub(super) fn indent_columns(
    b: &Buffer,
    tokens: &[Token],
    last: usize,
    width: usize,
    tab: usize,
) -> Vec<(usize, bool)> {
    layout_from_tokens(b, tokens.iter().copied(), last, width, tab)
}
fn layout_from_tokens(
    b: &Buffer,
    tokens: impl Iterator<Item = Token>,
    last: usize,
    width: usize,
    tab: usize,
) -> Vec<(usize, bool)> {
    let mut out = Vec::with_capacity(last + 1);
    let mut braces = 0usize;
    let mut parens = Vec::new();
    let mut iter = tokens
        .filter(|t| !matches!(t.kind(), Whitespace | Eof))
        .peekable();
    let mut skip_to = 0;
    for row in 0..=last.min(b.line_count() - 1) {
        let line = b.line(row);
        let begin = editing::leading(b, line.clone());
        let first = iter.peek().filter(|t| t.at() < line.end);
        let outdent = first.is_some_and(|t| matches!(t.kind(), BraceCl | Case | Default));
        let pre = first
            .is_some_and(|t| t.preprocessor() || t.kind().category() == Category::Preprocessor);
        let mut cols = if pre {
            0
        } else {
            braces.saturating_sub(usize::from(outdent)) * width
        };
        if !pre && let Some(&align) = parens.last() {
            cols = align
        }
        cols = cols.min(4096);
        out.push((cols, row < skip_to));
        // Each opener continues the same column scan, including tab stops.
        let (mut scanned, mut col) = (begin, 0);
        while let Some(t) = iter.next_if(|t| t.at() < line.end) {
            if t.end() > line.end {
                skip_to = b.row(t.end()) + 1
            }
            if t.preprocessor() {
                continue;
            }
            match t.kind() {
                BraceOp => braces += 1,
                BraceCl => braces = braces.saturating_sub(1),
                ParenOp | BrackOp => {
                    col = advance_column(b, scanned, t.end(), tab, col);
                    scanned = t.end();
                    parens.push(cols + col);
                }
                ParenCl | BrackCl => {
                    parens.pop();
                }
                _ => (),
            }
        }
    }
    out
}
/// Indentation columns of each line, for the index worker, which has only the
/// text and its tokens.
pub(super) fn indents_of(bytes: &[u8], tokens: &[Token], width: usize, tab: usize) -> Vec<usize> {
    let b = Buffer::new(bytes.to_vec());
    indent_columns(&b, tokens, b.line_count() - 1, width, tab)
        .into_iter()
        .map(|(cols, _)| cols)
        .collect()
}
fn indent_bytes(cols: usize, tabs: bool, tab: usize) -> Vec<u8> {
    let count = if tabs { cols / tab } else { 0 };
    let mut prefix = vec![b'\t'; count];
    prefix.extend(std::iter::repeat_n(b' ', cols - count * tab));
    prefix
}

impl Editor {
    pub(super) fn code_select_command(&mut self, cmd: Command) -> bool {
        let Some(action @ command::ScopeAction::Select(_)) = command::scope(cmd) else {
            return false;
        };
        let p = self.active;
        let id = self.panes[p].file;
        self.files[id].scope(p, action);
        true
    }

    pub(super) fn code_command(&mut self, cmd: Command) -> io::Result<bool> {
        let p = self.active;
        let id = self.panes[p].file;
        if let Some(action @ command::ScopeAction::Delete) = command::scope(cmd) {
            self.files[id].scope(p, action);
        } else if let Some(mode) = command::indent_mode(cmd) {
            let f = &mut self.files[id];
            f.indent(p, mode, &self.build.settings, self.view.tab);
        } else if matches!(cmd, WordComplete | WordCompleteDropDown) {
            self.complete(cmd == WordCompleteDropDown);
        } else if cmd == SnippetLister {
            self.ask(cmd);
        } else {
            return Ok(false);
        }
        Ok(true)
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
    fn normal_auto_indent_is_unchanged() {
        let mut e = code_editor(b"int f() {\n        x");
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = e.files[id].doc.buffer.len();
        e.input("Semicolon", 0, Some(";"));
        assert_eq!(e.buffer().bytes().as_ref(), b"int f() {\n    x;");
        assert_eq!(e.files[id].views[0].cursor, e.files[id].doc.buffer.len());
    }

    #[test]
    fn auto_indent_work_is_bounded_on_large_buffers() {
        let mut bytes = b"int f() {\n    x;\n".repeat(9000);
        bytes.extend_from_slice(b"        tail");
        assert!(bytes.len() > MAX_SYNC_INDENT_BYTES * 2);
        let mut e = code_editor(&bytes);
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = e.files[id].doc.buffer.len();
        let before = bytes.len();
        let started = std::time::Instant::now();
        e.input("Semicolon", 0, Some(";"));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(e.files[id].doc.buffer.len(), before + 1);
        // The synchronous pass is capped, so the misindented tail is left for
        // the user/worker rather than copying and lexing the whole prefix.
        let b = &e.files[id].doc.buffer;
        let last = b.line(b.line_count() - 1);
        assert_eq!(b.slice(last).as_ref(), b"        tail;");
    }
}
