//! Visual rows: line wrapping and virtual indentation.
//!
//! A buffer line becomes one or more rows. With virtual whitespace, a code
//! line's leading blanks take no space and the text starts at the column the
//! auto-indenter would choose. With wrapping, a line that is wider than the
//! pane continues on the next row, and a ghost `\` marks the break.
use super::{Editor, File, FileId, code};
use fiveed_core::Buffer;
use fiveed_syntax::{Category, Kind, Token};

/// Larger buffers get their indentation from the index worker, never from
/// the event thread.
pub(super) const SYNC_INDENT_LIMIT: usize = 32 << 10;

impl File {
    pub(super) fn large(&self) -> bool {
        self.doc.buffer.len() > SYNC_INDENT_LIMIT
    }

    /// Whether the worker still owes this large file indentation columns
    /// for its current text and settings.
    pub(super) fn indents_stale(&self, want: (usize, usize)) -> bool {
        self.large()
            && (self.indents_for != want
                || self
                    .indents
                    .as_ref()
                    .is_none_or(|(r, _)| *r != self.doc.buffer.revision()))
    }

    /// Wrapping follows enable_code_wrapping for code, enable_output_wrapping
    /// for *output* buffers and is on for other text, until toggled.
    pub(super) fn wraps(&self, code: bool, output: bool) -> bool {
        self.wrap.unwrap_or_else(|| {
            if self.doc.path().is_none() && self.label.starts_with('*') && self.label.ends_with('*')
            {
                output
            } else if self.code {
                code
            } else {
                true
            }
        })
    }

    /// The rows of this file in a pane `cols` wide.
    pub(super) fn shape(
        &self,
        wrapping: bool,
        cols: usize,
        tab: usize,
        regular: usize,
    ) -> Shape<'_> {
        let b = &self.doc.buffer;
        Shape {
            b,
            tab,
            width: wrapping.then_some(cols.max(2)),
            indents: self.indents.as_ref().map(|(_, cols)| cols.as_slice()),
            tokens: if self.indexed == Some(b.revision()) {
                &self.syntax.tokens
            } else {
                &[]
            },
            regular,
        }
    }
}

impl Editor {
    /// automatically_indent_text_on_save applies to code files while
    /// virtual whitespace is on, as in the reference editor.
    pub(super) fn indent_before_save(&mut self, id: FileId) {
        let f = &mut self.files[id];
        if self.view.indent_on_save && self.view.virtual_whitespace && f.code && !f.readonly {
            let len = f.doc.buffer.len();
            f.indent_span(0, 0..len, false, &self.build.settings, self.view.tab)
        }
    }

    /// Bring the virtual indentation of each file shown in a pane up to date.
    pub(super) fn refresh_indents(&mut self) {
        for pane in &self.panes {
            let f = &mut self.files[pane.file];
            if !(self.view.virtual_whitespace && f.code) {
                f.indents = None;
                continue;
            }
            let want = (self.view.regular_indent.max(1), self.view.tab);
            let b = &f.doc.buffer;
            let revision = b.revision();
            if f.indents_for == want && f.indents.as_ref().is_some_and(|(r, _)| *r == revision) {
                continue;
            }
            if f.large() {
                // Keep the old columns until the worker delivers new ones.
                self.session.indexing = true;
                continue;
            }
            let tokens = f.tokens();
            let cols = code::indent_columns(b, &tokens, b.line_count() - 1, want.0, want.1)
                .into_iter()
                .map(|(cols, _)| cols)
                .collect();
            drop(tokens);
            f.indents = Some((revision, cols));
            f.indents_for = want;
        }
    }

    /// The rows of the file in pane `p`, at its last width.
    pub(super) fn shape(&self, p: usize) -> Shape<'_> {
        let pane = &self.panes[p];
        let f = &self.files[pane.file];
        f.shape(
            f.wraps(self.view.wrap_code, self.view.wrap_output) && pane.cols > 0,
            pane.cols,
            self.view.tab,
            self.view.regular_indent,
        )
    }
}

/// One visual row of a buffer line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Row {
    /// First byte of the row. The first row of a line starts at the line.
    pub start: usize,
    /// First byte that takes up a cell. Leading blanks before it have no width.
    pub skip: usize,
    /// End of the row: the line end or the first byte of the next row.
    pub end: usize,
    /// Column of the byte at `skip`.
    pub indent: usize,
    /// The line continues on the next row.
    pub wrapped: bool,
}

/// Per-frame row buffers reused across panes to avoid per-line allocations.
#[derive(Default)]
pub(super) struct Scratch {
    pub rows: Vec<Row>,
    pub visual: Vec<(usize, usize, Row)>,
}

pub(super) struct Shape<'a> {
    pub b: &'a Buffer,
    pub tab: usize,
    /// Columns available to text when wrapping. The last one holds the mark.
    pub width: Option<usize>,
    /// Indentation columns for each line under virtual whitespace.
    pub indents: Option<&'a [usize]>,
    /// Tokens used to choose a break point in code.
    pub tokens: &'a [Token],
    /// Extra indentation of a continuation row of an indented code line.
    pub regular: usize,
}

const BREAK_KINDS: [Kind; 14] = [
    Kind::Eq,
    Kind::PlusEq,
    Kind::MinusEq,
    Kind::StarEq,
    Kind::DivEq,
    Kind::ModEq,
    Kind::LeftLeftEq,
    Kind::RightRightEq,
    Kind::Comma,
    Kind::AndAnd,
    Kind::OrOr,
    Kind::Ternary,
    Kind::Colon,
    Kind::Semicolon,
];

fn blank(c: Option<u8>) -> bool {
    matches!(c, Some(b' ' | b'\t'))
}

/// Caps for pathological single-line files: a huge line must not turn into an
/// unbounded row list or an unbounded scan on every frame. Ordinary lines are
/// far below these limits and keep exact behaviour.
const MAX_WRAP_ROWS: usize = 8192;
const MAX_ROW_SCAN: usize = 1 << 16;
const MAX_INDENT_SCAN: usize = 1 << 14;
/// Total bytes a single wrapped-line shape pass may inspect. Lines beyond
/// this keep a final capped row instead of being rescanned every frame.
const MAX_WRAP_SCAN: usize = MAX_ROW_SCAN;

impl Shape<'_> {
    fn advance(&self, pos: usize, col: usize) -> usize {
        if self.b.byte(pos) == Some(b'\t') {
            self.tab - col % self.tab
        } else {
            1
        }
    }

    /// The reference editor's preference for breaking before `pos`: after
    /// assignments, commas, logical operators and statement ends, and not
    /// between a keyword and its parenthesis.
    fn score(&self, pos: usize) -> i32 {
        let t = self.tokens;
        let i = t.partition_point(|t| t.end() <= pos);
        let Some(b) = t.get(i).filter(|t| t.at() <= pos) else {
            return 0;
        };
        // Bound lookbehind by both byte distance and token count: trivia-only
        // runs (e.g. thousands of adjacent comments) must not be rescanned at
        // every break candidate on the line. Lexer tokens are ordered by start.
        let window_start = pos.saturating_sub(256);
        let Some(a) = t[..i]
            .iter()
            .rev()
            .take_while(|t| t.at() >= window_start)
            .take(64)
            .find(|t| {
                !matches!(
                    t.kind().category(),
                    Category::Whitespace | Category::Comment
                )
            })
        else {
            return 0;
        };
        let (a, b) = (a.kind(), b.kind());
        let mut score = 0;
        if a.category() == Category::Keyword
            && (b == Kind::ParenOp || b.category() == Category::Keyword)
        {
            score -= 2
        }
        for k in BREAK_KINDS {
            if a != k && b == k {
                score -= 1
            } else if a == k && b != k {
                score += 1
            }
        }
        score
    }

    fn first_indent(&self, line: usize, start: usize, end: usize) -> (usize, usize) {
        match self.indents {
            Some(indents) => {
                let stop = end.min(start.saturating_add(MAX_INDENT_SCAN));
                let skip = (start..stop)
                    .find(|&i| !blank(self.b.byte(i)))
                    .unwrap_or(if stop < end { stop } else { end });
                (skip, indents.get(line).copied().unwrap_or(0))
            }
            None => (start, 0),
        }
    }

    pub fn rows(&self, line: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        self.rows_into(line, &mut rows);
        rows
    }

    /// Fill `rows` with the visual rows of `line`.
    pub fn rows_into(&self, line: usize, rows: &mut Vec<Row>) {
        rows.clear();
        self.visit_rows(line, |row| rows.push(row));
    }

    /// Number of visual rows of `line`, without allocating a row list.
    pub fn row_count(&self, line: usize) -> usize {
        let mut count = 0;
        self.visit_rows(line, |_| count += 1);
        count
    }

    /// Emit each visual row of `line` in order.
    fn visit_rows(&self, line: usize, mut emit: impl FnMut(Row)) {
        let b = self.b;
        let range = b.line(line);
        let (skip, indent) = self.first_indent(line, range.start, range.end);
        let first = Row {
            start: range.start,
            skip,
            end: range.end,
            indent,
            wrapped: false,
        };
        let Some(width) = self.width else {
            emit(first);
            return;
        };
        let limit = width.saturating_sub(1).max(1);
        let continuation = if self.indents.is_some() && indent + self.regular < limit / 2 {
            indent + self.regular
        } else {
            0
        };
        // ASCII lines short enough to copy once scan a bounded slice instead
        // of asking the gap buffer for every character twice. Giant lines use
        // the byte path with row and scan budgets so a frame stays bounded.
        if range.end - range.start <= MAX_ROW_SCAN {
            let cow = b.slice(range.clone());
            let bytes = cow.as_ref();
            if bytes.is_ascii() {
                let base = range.start;
                let n = bytes.len();
                let mut row = first;
                let mut count = 0usize;
                'fast: loop {
                    if count >= MAX_WRAP_ROWS {
                        emit(Row {
                            end: range.end,
                            wrapped: false,
                            ..row
                        });
                        return;
                    }
                    let mut col = row.indent;
                    let mut i = row.skip - base;
                    let skip_i = i;
                    let mut best: Option<(i32, usize)> = None;
                    while i < n {
                        let c = bytes[i];
                        if c != b' ' && c != b'\t' && i > skip_i && blank(Some(bytes[i - 1])) {
                            let score = if self.tokens.is_empty() {
                                0
                            } else {
                                self.score(base + i)
                            };
                            if best.is_none_or(|(s, _)| score >= s) {
                                best = Some((score, base + i))
                            }
                        }
                        let w = if c == b'\t' {
                            self.tab - col % self.tab
                        } else {
                            1
                        };
                        if col + w > limit && i > skip_i {
                            let at = best.map_or(base + i, |(_, at)| at);
                            emit(Row {
                                end: at,
                                wrapped: true,
                                ..row
                            });
                            count += 1;
                            row = Row {
                                start: at,
                                skip: at,
                                end: range.end,
                                indent: continuation,
                                wrapped: false,
                            };
                            continue 'fast;
                        }
                        col += w;
                        i += 1;
                    }
                    emit(row);
                    return;
                }
            }
        }
        let mut row = first;
        let mut count = 0usize;
        let mut scanned = 0usize;
        'rows: loop {
            if count >= MAX_WRAP_ROWS || scanned >= MAX_WRAP_SCAN {
                emit(Row {
                    end: range.end,
                    wrapped: false,
                    ..row
                });
                return;
            }
            let mut col = row.indent;
            let mut pos = row.skip;
            let mut best: Option<(i32, usize)> = None;
            while pos < range.end {
                if scanned >= MAX_WRAP_SCAN {
                    emit(Row {
                        end: range.end,
                        wrapped: false,
                        ..row
                    });
                    return;
                }
                let c = b.byte(pos);
                if !blank(c) && pos > row.skip && blank(b.byte(pos - 1)) {
                    let score = if self.tokens.is_empty() {
                        0
                    } else {
                        self.score(pos)
                    };
                    if best.is_none_or(|(s, _)| score >= s) {
                        best = Some((score, pos))
                    }
                }
                let w = self.advance(pos, col);
                if col + w > limit && pos > row.skip {
                    // Break at the best earlier boundary, or inside a word
                    // that is wider than the row.
                    let at = best.map_or(pos, |(_, at)| at);
                    emit(Row {
                        end: at,
                        wrapped: true,
                        ..row
                    });
                    count += 1;
                    row = Row {
                        start: at,
                        skip: at,
                        end: range.end,
                        indent: continuation,
                        wrapped: false,
                    };
                    continue 'rows;
                }
                col += w;
                pos = match c {
                    Some(b'\r') if b.byte(pos + 1) == Some(b'\n') => pos + 2,
                    Some(c) if c < 0x80 => pos + 1,
                    _ => b.next(pos),
                };
                scanned += 1;
            }
            emit(row);
            return;
        }
    }

    /// The position and column at or after `min_col`, scanning at most
    /// `MAX_ROW_SCAN` characters from the row start.
    fn cell_at_or_after(&self, row: &Row, min_col: usize) -> (usize, usize) {
        if min_col <= row.indent {
            return (row.skip, row.indent);
        }
        let mut pos = row.skip;
        let mut col = row.indent;
        let mut scanned = 0usize;
        while pos < row.end && col < min_col && scanned < MAX_ROW_SCAN {
            let c = self.b.byte(pos);
            col += self.advance(pos, col);
            pos = match c {
                Some(b'\r') if self.b.byte(pos + 1) == Some(b'\n') => pos + 2,
                Some(c) if c < 0x80 => pos + 1,
                _ => self.b.next(pos),
            };
            scanned += 1;
        }
        if pos < row.end && col < min_col {
            // Beyond the cap, count remaining bytes as one column each (the
            // approximation used by `locate_in` and `editing::column`).
            let jump = min_col - col;
            pos = pos.saturating_add(jump).min(row.end);
            col = min_col;
        }
        (pos, col)
    }

    /// Byte positions and columns of the cells in a row, then the row end.
    pub fn cells(&self, row: &Row) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.cells_from(row, row.indent)
    }

    /// Cells from the first cell at or after column `min_col` onward. Skips
    /// an off-screen prefix without walking a pathological row from its start.
    pub fn cells_from(
        &self,
        row: &Row,
        min_col: usize,
    ) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (mut pos, mut col) = self.cell_at_or_after(row, min_col);
        let end = row.end;
        let mut done = false;
        std::iter::from_fn(move || {
            if done {
                return None;
            }
            let item = (pos, col);
            if pos >= end {
                done = true;
            } else {
                let c = self.b.byte(pos);
                col += self.advance(pos, col);
                pos = match c {
                    Some(b'\r') if self.b.byte(pos + 1) == Some(b'\n') => pos + 2,
                    Some(c) if c < 0x80 => pos + 1,
                    _ => self.b.next(pos),
                };
            }
            Some(item)
        })
    }

    /// The row index within its line and the column of `pos`.
    pub fn locate_in(&self, rows: &[Row], pos: usize) -> (usize, usize) {
        let sub = rows
            .iter()
            .rposition(|r| r.start <= pos)
            .unwrap_or_default();
        let Some(row) = rows.get(sub) else {
            debug_assert!(false, "a line always has at least one row");
            return (0, 0);
        };
        if pos <= row.skip {
            return (sub, row.indent);
        }
        let mut at = row.skip;
        let mut col = row.indent;
        let mut scanned = 0;
        while at < pos && at < row.end && scanned < MAX_ROW_SCAN {
            col += self.advance(at, col);
            at = self.b.next(at);
            scanned += 1;
        }
        if at < pos {
            // Only very large single rows reach this approximation; count
            // remaining bytes as one column each so a hostile line stays cheap.
            col += pos - at;
        }
        (sub, col)
    }

    /// The line, row and column of `pos`.
    pub fn locate(&self, pos: usize) -> (usize, usize, usize) {
        let line = self.b.row(pos);
        let (sub, col) = self.locate_in(&self.rows(line), pos);
        (line, sub, col)
    }

    /// [`Shape::locate`] using a caller-owned row buffer.
    pub fn locate_into(&self, pos: usize, buf: &mut Vec<Row>) -> (usize, usize, usize) {
        let line = self.b.row(pos);
        self.rows_into(line, buf);
        let (sub, col) = self.locate_in(buf, pos);
        (line, sub, col)
    }

    /// The byte nearest to `col` in a row. A wrapped row ends before the
    /// first byte of the next row.
    pub fn position_in(&self, row: &Row, col: usize) -> usize {
        let mut last = row.skip;
        for (steps, (at, c)) in self.cells(row).enumerate() {
            if steps >= MAX_ROW_SCAN {
                return self
                    .b
                    .next(row.skip.saturating_add(MAX_ROW_SCAN))
                    .min(row.end);
            }
            if c >= col {
                return if at == row.end && row.wrapped {
                    last
                } else {
                    at
                };
            }
            last = at;
        }
        if row.wrapped {
            self.b.prev(row.end).max(row.start)
        } else {
            row.end
        }
    }

    /// Move `n` rows up or down from `pos`, keeping `col`.
    pub fn vertical(&self, pos: usize, n: usize, down: bool, col: usize) -> usize {
        let mut rows = Vec::new();
        let (mut line, mut sub, _) = self.locate_into(pos, &mut rows);
        for _ in 0..n {
            if down {
                if sub + 1 < rows.len() {
                    sub += 1
                } else if line + 1 < self.b.line_count() {
                    line += 1;
                    self.rows_into(line, &mut rows);
                    sub = 0
                } else {
                    break;
                }
            } else if sub > 0 {
                sub -= 1
            } else if line > 0 {
                line -= 1;
                self.rows_into(line, &mut rows);
                sub = rows.len().saturating_sub(1)
            } else {
                break;
            }
        }
        let Some(row) = rows.get(sub) else {
            debug_assert!(false, "a line always has at least one row");
            return pos;
        };
        self.position_in(row, col)
    }

    /// Count `n` rows after the row at (`line`, `sub`), stopping at the end.
    pub fn forward(&self, mut line: usize, mut sub: usize, n: usize) -> (usize, usize) {
        let mut count = self.row_count(line);
        for _ in 0..n {
            if sub + 1 < count {
                sub += 1
            } else if line + 1 < self.b.line_count() {
                line += 1;
                sub = 0;
                count = self.row_count(line)
            } else {
                break;
            }
        }
        (line, sub)
    }

    /// Count `n` rows before the row at (`line`, `sub`), stopping at the top.
    pub fn backward(&self, mut line: usize, mut sub: usize, n: usize) -> (usize, usize) {
        for _ in 0..n {
            if sub > 0 {
                sub -= 1
            } else if line > 0 {
                line -= 1;
                sub = self.row_count(line).saturating_sub(1)
            } else {
                break;
            }
        }
        (line, sub)
    }

    /// Scroll so that the row at (`line`, `sub`) is among `size` visible rows.
    pub fn keep_visible(&self, top: &mut (usize, usize), line: usize, sub: usize, size: usize) {
        if (line, sub) < *top {
            *top = (line, sub);
            return;
        }
        let size = size.max(1);
        // Walk forward from `top` for at most `size` rows: the target is
        // already visible if we reach it before the budget runs out.
        let (mut at_line, mut at_sub) = *top;
        let mut seen = 0usize;
        while (at_line, at_sub) < (line, sub) && seen < size {
            if at_line == line {
                let step = (sub - at_sub).min(size - seen);
                at_sub += step;
                seen += step
            } else {
                let remaining = self.row_count(at_line).saturating_sub(at_sub);
                if remaining == 0 {
                    seen = size;
                } else if remaining <= size - seen {
                    seen += remaining;
                    at_line += 1;
                    at_sub = 0;
                } else {
                    seen = size;
                }
            }
        }
        if seen < size && (at_line, at_sub) == (line, sub) {
            return;
        }
        *top = self.backward(line, sub, size - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bindings, Config};

    fn shape<'a>(b: &'a Buffer, width: Option<usize>) -> Shape<'a> {
        Shape {
            b,
            tab: 4,
            width,
            indents: None,
            tokens: &[],
            regular: 4,
        }
    }
    fn text(b: &Buffer, rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| String::from_utf8_lossy(&b.slice(r.skip..r.end)).into_owned())
            .collect()
    }

    #[test]
    fn unwrapped_lines_are_single_rows() {
        let b = Buffer::new(b"one two three\nfour".to_vec());
        let s = shape(&b, None);
        assert_eq!(text(&b, &s.rows(0)), ["one two three"]);
        assert_eq!(s.locate(16), (1, 0, 2));
    }

    #[test]
    fn wrapping_breaks_at_word_boundaries_and_keeps_the_mark_column() {
        let b = Buffer::new(b"alpha beta gamma delta".to_vec());
        let s = shape(&b, Some(12));
        let rows = s.rows(0);
        assert_eq!(text(&b, &rows), ["alpha beta ", "gamma delta"]);
        assert!(rows[0].wrapped && !rows[1].wrapped);
        assert_eq!(s.locate(11), (0, 1, 0));
        assert_eq!(s.locate(10), (0, 0, 10));
        // Moving down keeps the column and up returns to the first row.
        assert_eq!(s.vertical(2, 1, true, 2), 13);
        assert_eq!(s.vertical(13, 1, false, 2), 2);
        // A column past a wrapped row stays on that row.
        assert_eq!(s.position_in(&rows[0], 40), 10);
    }

    #[test]
    fn long_words_break_inside_the_word() {
        let b = Buffer::new(b"abcdefghij".to_vec());
        let s = shape(&b, Some(5));
        assert_eq!(text(&b, &s.rows(0)), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn code_breaks_prefer_commas_and_assignments() {
        let src = b"call(first, second + third + fourth)";
        let b = Buffer::new(src.to_vec());
        let tokens = fiveed_syntax::Lexer::new(src).collect::<Vec<_>>();
        let s = Shape {
            tokens: &tokens,
            ..shape(&b, Some(32))
        };
        assert_eq!(
            text(&b, &s.rows(0)),
            ["call(first, ", "second + third + fourth)"]
        );
    }

    #[test]
    fn trivia_only_lines_do_not_stall_wrap_scoring() {
        // Line 1 is ~800 KB of adjacent comments (no code tokens), so an
        // unbounded backward scan for a non-trivia token walks all of them
        // from every break candidate on line 2.
        let line1 = "/**/".repeat(200_000);
        let line2 = format!("{}{}", "/**/ ".repeat(13_106), "/**/");
        assert!(line2.len() <= MAX_ROW_SCAN && MAX_ROW_SCAN - line2.len() < 64);
        let src = format!("{line1}\n{line2}");
        let tokens = fiveed_syntax::Lexer::new(src.as_bytes()).collect::<Vec<_>>();
        let b = Buffer::new(src.into_bytes());
        assert!(tokens.len() < fiveed_syntax::MAX_TOKENS);
        let s = Shape {
            tokens: &tokens,
            ..shape(&b, Some(75))
        };
        let start = std::time::Instant::now();
        let count = s.row_count(1);
        let mut rows = Vec::new();
        s.rows_into(1, &mut rows);
        let elapsed = start.elapsed();
        assert_eq!(count, rows.len());
        assert!(count >= 800, "expected wrapped line 2, got {count} rows");
        let budget = if cfg!(debug_assertions) {
            std::time::Duration::from_secs(5)
        } else {
            std::time::Duration::from_secs(2)
        };
        assert!(
            elapsed < budget,
            "wrapping trivia-heavy line took {elapsed:?}, budget {budget:?}"
        );
    }

    #[test]
    fn virtual_indentation_hides_leading_blanks() {
        let b = Buffer::new(b"{\n\t\t  x = 1;\n}".to_vec());
        let indents = [0, 4, 0];
        let s = Shape {
            indents: Some(&indents),
            ..shape(&b, Some(40))
        };
        let rows = s.rows(1);
        assert_eq!(text(&b, &rows), ["x = 1;"]);
        assert_eq!(rows[0].indent, 4);
        // The cursor in the hidden blanks sits at the indentation.
        assert_eq!(s.locate(3), (1, 0, 4));
        assert_eq!(s.locate(6), (1, 0, 4));
        assert_eq!(s.locate(8), (1, 0, 6));
        assert_eq!(s.position_in(&rows[0], 0), 6);
    }

    #[test]
    fn continuation_rows_of_indented_code_are_indented() {
        let b = Buffer::new(b"{\n    aaaa bbbb cccc dddd\n}".to_vec());
        let indents = [0, 4, 0];
        let s = Shape {
            indents: Some(&indents),
            ..shape(&b, Some(20))
        };
        let rows = s.rows(1);
        assert_eq!(text(&b, &rows), ["aaaa bbbb cccc ", "dddd"]);
        assert_eq!(rows[1].indent, 8);
    }

    #[test]
    fn keep_visible_counts_wrapped_rows() {
        let b = Buffer::new(b"aaaa bbbb cccc\nx\ny\nz".to_vec());
        let s = shape(&b, Some(6));
        assert_eq!(s.rows(0).len(), 3);
        let mut top = (0, 0);
        s.keep_visible(&mut top, 1, 0, 3);
        assert_eq!(top, (0, 1));
        s.keep_visible(&mut top, 0, 0, 3);
        assert_eq!(top, (0, 0));
        s.keep_visible(&mut top, 3, 0, 2);
        assert_eq!(top, (2, 0));
    }

    /// The row scan without the ASCII fast path, for differential testing.
    fn reference_rows(
        s: &Shape<'_>,
        line: usize,
        width: Option<usize>,
        indents: Option<&[usize]>,
    ) -> Vec<Row> {
        let b = s.b;
        let range = b.line(line);
        let (skip, indent) = match indents {
            Some(cols) => {
                let stop = range.end.min(range.start + MAX_INDENT_SCAN);
                let skip = (range.start..stop)
                    .find(|&i| !blank(b.byte(i)))
                    .unwrap_or(if stop < range.end { stop } else { range.end });
                (skip, cols.get(line).copied().unwrap_or(0))
            }
            None => (range.start, 0),
        };
        let first = Row {
            start: range.start,
            skip,
            end: range.end,
            indent,
            wrapped: false,
        };
        let Some(width) = width else {
            return vec![first];
        };
        let limit = width.saturating_sub(1).max(1);
        let continuation = if indents.is_some() && indent + s.regular < limit / 2 {
            indent + s.regular
        } else {
            0
        };
        let mut rows = vec![];
        let mut row = first;
        'rows: loop {
            if rows.len() >= MAX_WRAP_ROWS {
                rows.push(Row {
                    end: range.end,
                    wrapped: false,
                    ..row
                });
                return rows;
            }
            let mut col = row.indent;
            let mut pos = row.skip;
            let mut best: Option<(i32, usize)> = None;
            while pos < range.end {
                let c = b.byte(pos);
                if !blank(c) && pos > row.skip && blank(b.byte(pos - 1)) {
                    let score = if s.tokens.is_empty() { 0 } else { s.score(pos) };
                    if best.is_none_or(|(v, _)| score >= v) {
                        best = Some((score, pos))
                    }
                }
                let w = if c == Some(b'\t') {
                    s.tab - col % s.tab
                } else {
                    1
                };
                if col + w > limit && pos > row.skip {
                    let at = best.map_or(pos, |(_, at)| at);
                    rows.push(Row {
                        end: at,
                        wrapped: true,
                        ..row
                    });
                    row = Row {
                        start: at,
                        skip: at,
                        end: range.end,
                        indent: continuation,
                        wrapped: false,
                    };
                    continue 'rows;
                }
                col += w;
                match c {
                    Some(b'\r') if b.byte(pos + 1) == Some(b'\n') => pos += 2,
                    Some(c) if c < 0x80 => pos += 1,
                    _ => pos = b.next(pos),
                }
            }
            rows.push(row);
            return rows;
        }
    }

    #[test]
    fn ascii_rows_match_the_reference_scan() {
        let src = b"alpha beta gamma delta\n\tone\ttwo three\n\n{\n    aaaa bbbb cccc dddd\nfoo\tbar  baz qux\rwend\nlast";
        let b = Buffer::new(src.to_vec());
        let tokens = fiveed_syntax::Lexer::new(src).collect::<Vec<_>>();
        let indents: Vec<usize> = (0..b.line_count()).map(|i| i * 4 % 12).collect();
        let mut buf = Vec::new();
        for tokens in [&[][..], &tokens[..]] {
            for width in [None, Some(1), Some(6), Some(12), Some(20)] {
                for indents in [None, Some(&indents[..])] {
                    let s = Shape {
                        b: &b,
                        tab: 4,
                        width,
                        indents,
                        tokens,
                        regular: 4,
                    };
                    for line in 0..b.line_count() {
                        s.rows_into(line, &mut buf);
                        assert_eq!(
                            buf,
                            reference_rows(&s, line, width, indents),
                            "line {line} width {width:?} indents {}",
                            indents.is_some()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn row_count_matches_allocating_rows() {
        let src = b"alpha beta gamma delta\n\tone\ttwo three\n\n{\n    aaaa bbbb cccc dddd\nfoo\tbar  baz qux\rwend\nlast";
        let b = Buffer::new(src.to_vec());
        let tokens = fiveed_syntax::Lexer::new(src).collect::<Vec<_>>();
        let indents: Vec<usize> = (0..b.line_count()).map(|i| i * 4 % 12).collect();
        for tokens in [&[][..], &tokens[..]] {
            for width in [None, Some(1), Some(6), Some(12), Some(20)] {
                for indents in [None, Some(&indents[..])] {
                    let s = Shape {
                        b: &b,
                        tab: 4,
                        width,
                        indents,
                        tokens,
                        regular: 4,
                    };
                    for line in 0..b.line_count() {
                        assert_eq!(s.row_count(line), s.rows(line).len(), "line {line}");
                    }
                }
            }
        }
        let uni = Buffer::new("ééé éééé 中中中\n".as_bytes().to_vec());
        let s = Shape {
            b: &uni,
            tab: 4,
            width: Some(5),
            indents: None,
            tokens: &[],
            regular: 4,
        };
        assert_eq!(s.row_count(0), s.rows(0).len());
    }

    #[test]
    fn keep_visible_matches_the_forward_walk_reference() {
        let b = Buffer::new(b"aaaa bbbb cccc\nx\ny\nlong line with several words here\nz".to_vec());
        let s = shape(&b, Some(6));
        let reference = |top: (usize, usize), line: usize, sub: usize, size: usize| {
            let mut top = top;
            if (line, sub) < top {
                return (line, sub);
            }
            let size = size.max(1);
            if line - top.0 < size {
                let mut seen = 0;
                let mut at = top;
                while at < (line, sub) && seen < size {
                    let next = s.forward(at.0, at.1, 1);
                    if next == at {
                        break;
                    }
                    at = next;
                    seen += 1;
                }
                if seen < size {
                    return top;
                }
            }
            let _ = &mut top;
            s.backward(line, sub, size - 1)
        };
        for tl in 0..b.line_count() {
            for ts in 0..s.row_count(tl) {
                for top_line in 0..b.line_count() {
                    for top_sub in 0..s.row_count(top_line) {
                        for size in 1..=4 {
                            let mut got = (top_line, top_sub);
                            s.keep_visible(&mut got, tl, ts, size);
                            assert_eq!(
                                got,
                                reference((top_line, top_sub), tl, ts, size),
                                "top {top_line},{top_sub} target {tl},{ts} size {size}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cells_from_skips_a_giant_row_prefix_in_bounded_work() {
        let b = Buffer::new(vec![b'x'; 8 << 20]);
        let s = shape(&b, None);
        let rows = s.rows(0);
        let row = rows[0];
        let started = std::time::Instant::now();
        let visible: Vec<_> = s.cells_from(&row, 6_000_000).take(4).collect();
        assert_eq!(visible.len(), 4);
        assert_eq!(visible[0], (6_000_000, 6_000_000));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        // A skip column beyond the row end collapses to the end sentinel
        // without walking the row.
        let started = std::time::Instant::now();
        let tail: Vec<_> = s.cells_from(&row, 20_000_000).take(2).collect();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].0, b.len());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn moderate_large_code_files_defer_indents_to_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("small.cpp");
        std::fs::write(&small, b"int f() {\nreturn 1;\n}\n").unwrap();
        let large = dir.path().join("large.cpp");
        let text = "int f() {\nreturn 1;\n}\n".repeat(3000);
        assert!(text.len() > SYNC_INDENT_LIMIT && text.len() < 128 << 10);
        std::fs::write(&large, &text).unwrap();
        let cfg = Config::parse("enable_virtual_whitespace = true;").unwrap();
        let mut e = Editor::new(&cfg, Bindings::default(), Config::default(), "");
        e.open(&small, Some(0)).unwrap();
        e.refresh_indents();
        assert!(e.file().indents.is_some(), "small files indent immediately");
        e.open(&large, Some(0)).unwrap();
        e.refresh_indents();
        assert!(e.file().indents.is_none());
        assert!(e.indexing());
    }
}
