//! Commands that need a current lexical snapshot, even just after typing.
use super::*;
use fiveed_syntax::{Category, Kind::*, Token};
use std::borrow::Cow;

/// Largest prefix a synchronous auto-indent pass may copy and lex.
pub(super) const MAX_SYNC_INDENT_BYTES: usize = 64 << 10;
/// Bounds for synchronous lexing/scope scans on the event thread.
const MAX_SYNC_TOKENS_BYTES: usize = MAX_SYNC_INDENT_BYTES;
const MAX_SYNC_TOKENS: usize = 131_072;
const MAX_SCOPE_TOKENS: usize = 131_072;
/// Bounds for indentation layout output and worker scanning.
const MAX_INDENT_LINES: usize = 65_536;
const MAX_INDENT_BYTES: usize = 4 << 20;
const MAX_INDENT_TOKENS: usize = 1_000_000;

impl File {
    pub(super) fn tokens(&self) -> Cow<'_, [Token]> {
        if self.indexed == Some(self.doc.buffer.revision()) {
            Cow::Borrowed(&self.syntax.tokens)
        } else {
            let len = self.doc.buffer.len().min(MAX_SYNC_TOKENS_BYTES);
            let prefix = self.doc.buffer.slice(0..len);
            let mut tokens = Vec::new();
            let want = len.saturating_add(1).min(MAX_SYNC_TOKENS + 1);
            if tokens.try_reserve(want).is_err() {
                return Cow::Owned(tokens);
            }
            for token in fiveed_syntax::Lexer::new(prefix.as_ref()).take(MAX_SYNC_TOKENS + 1) {
                tokens.push(token);
            }
            Cow::Owned(tokens)
        }
    }

    pub(super) fn scope(
        &mut self,
        p: usize,
        action: command::ScopeAction,
    ) -> Result<(), &'static str> {
        let v = self.views[p];
        let pos = v.cursor;
        let pairs = {
            let indexed = self.indexed == Some(self.doc.buffer.revision());
            let tokens = self.tokens();
            if tokens.len() > MAX_SCOPE_TOKENS
                || (!indexed
                    && (self.doc.buffer.len() > MAX_SYNC_TOKENS_BYTES
                        || tokens.len() > MAX_SYNC_TOKENS))
            {
                return Err("File is too large to scan scopes; wait for indexing");
            }
            let mut stack = Vec::new();
            let mut pairs = Vec::new();
            for t in tokens.iter().filter(|t| !t.preprocessor()) {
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
            pairs
        };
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
                    if self
                        .doc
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
                        .is_err()
                    {
                        debug_assert!(false, "scope delimiter ranges are disjoint");
                        return Err("Could not delete scope");
                    }
                }
                return Ok(());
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
        Ok(())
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
            if self.doc.buffer.edit(&edits, &mut self.views).is_err() {
                debug_assert!(false, "indentation prefixes are ordered");
                return;
            }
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
    let last = last
        .min(b.line_count().saturating_sub(1))
        .min(MAX_INDENT_LINES - 1);
    let mut out = Vec::new();
    if out.try_reserve(last + 1).is_err() {
        return out;
    }
    let mut braces = 0usize;
    let mut parens = Vec::new();
    let mut iter = tokens
        .filter(|t| !matches!(t.kind(), Whitespace | Eof))
        .peekable();
    let mut skip_to = 0;
    let mut token_count = 0usize;
    for row in 0..=last {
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
        while token_count < MAX_INDENT_TOKENS
            && let Some(t) = iter.next_if(|t| t.at() < line.end)
        {
            token_count += 1;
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
        if token_count >= MAX_INDENT_TOKENS {
            break;
        }
    }
    out
}
/// Indentation columns of each line, for the index worker, which has only the
/// text and its tokens.
pub(super) fn indents_of(bytes: &[u8], tokens: &[Token], width: usize, tab: usize) -> Vec<usize> {
    let len = bytes.len().min(MAX_INDENT_BYTES);
    let b = Buffer::new(bytes[..len].to_vec());
    let last = b.line_count().saturating_sub(1).min(MAX_INDENT_LINES - 1);
    let layout = indent_columns(&b, tokens, last, width, tab);
    let mut out = Vec::new();
    if out.try_reserve(layout.len().min(MAX_INDENT_LINES)).is_err() {
        return out;
    }
    out.extend(
        layout
            .into_iter()
            .take(MAX_INDENT_LINES)
            .map(|(cols, _)| cols),
    );
    out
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
        if let Err(msg) = self.files[id].scope(p, action) {
            self.session.message = msg.into();
        }
        true
    }

    pub(super) fn code_command(&mut self, cmd: Command) -> io::Result<bool> {
        let p = self.active;
        let id = self.panes[p].file;
        if let Some(action @ command::ScopeAction::Delete) = command::scope(cmd) {
            if let Err(msg) = self.files[id].scope(p, action) {
                self.session.message = msg.into();
            }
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
    fn unindexed_tokens_and_scope_work_are_bounded() {
        let mut large = b"a;".repeat(500_000);
        large.extend_from_slice(b"\n");
        let mut e = code_editor(&large);
        let id = e.panes[0].file;
        let started = std::time::Instant::now();
        let tokens = e.files[id].tokens();
        assert!(tokens.len() <= MAX_SYNC_TOKENS);
        assert!(tokens.len() < 100_000);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        drop(tokens);
        assert!(e.files[id].tokens().len() <= MAX_SYNC_TOKENS);

        e.files[id].views[0].cursor = 10;
        let err = e.files[id]
            .scope(
                0,
                command::ScopeAction::Select(command::ScopeSelect::Surrounding),
            )
            .unwrap_err();
        assert!(err.contains("too large"));
        let before = e.files[id].doc.buffer.len();
        let delete = e.files[id].scope(0, command::ScopeAction::Delete);
        assert!(delete.is_err());
        assert_eq!(e.files[id].doc.buffer.len(), before);
    }

    #[test]
    fn scope_still_selects_small_unindexed_files() {
        let mut e = code_editor(b"{ a; }");
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = 3;
        e.files[id]
            .scope(
                0,
                command::ScopeAction::Select(command::ScopeSelect::Surrounding),
            )
            .unwrap();
        assert_eq!(
            e.files[id].views[0].selection(),
            Some(0..e.files[id].doc.buffer.len())
        );
    }

    #[test]
    fn indents_of_caps_lines_and_keeps_valid_output() {
        let src = b"int f() {\nreturn 1;\n}\n";
        let tokens = fiveed_syntax::Lexer::new(src).collect::<Vec<_>>();
        assert_eq!(indents_of(src, &tokens, 4, 4), vec![0, 4, 0, 0]);
        let lines = vec![b'\n'; 1_000_000];
        let started = std::time::Instant::now();
        let out = indents_of(&lines, &[], 4, 4);
        assert!(out.len() <= MAX_INDENT_LINES);
        assert!(!out.is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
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
