use super::*;
use fiveed_syntax::Category;

/// Upper bound on a single-line whitespace/column scan. Ordinary lines are
/// far shorter; longer ones keep interactive motion and indentation bounded.
pub(super) const MAX_SCAN: usize = 1 << 16;

pub(crate) fn push_indent_unit(cfg: &Config, out: &mut Vec<u8>) {
    if cfg.flag("indent_with_tabs", false) {
        out.push(b'\t');
    } else {
        out.extend(std::iter::repeat_n(
            b' ',
            cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize,
        ));
    }
}

pub(super) fn leading(b: &Buffer, line: Range<usize>) -> usize {
    let stop = line.end.min(line.start.saturating_add(MAX_SCAN));
    let at = (line.start..stop).find(|&i| !matches!(b.byte(i), Some(b' ' | b'\t')));
    match at {
        Some(i) => i,
        None if stop < line.end => stop,
        None => line.end,
    }
}
fn blank_row(b: &Buffer, mut row: usize, forward: bool) -> usize {
    let blank = |row| b.slice(b.line(row)).iter().all(u8::is_ascii_whitespace);
    let next = |row: usize| {
        if forward {
            (row + 1).min(b.line_count() - 1)
        } else {
            row.saturating_sub(1)
        }
    };
    while next(row) != row && blank(row) {
        row = next(row)
    }
    while next(row) != row && !blank(row) {
        row = next(row)
    }
    row
}
fn boundary(b: &Buffer, mut pos: usize, right: bool, alpha: bool, camel: bool) -> usize {
    let included = |c: u8| {
        if alpha {
            c.is_ascii_alphanumeric()
        } else {
            !c.is_ascii_whitespace()
        }
    };
    let step = |i| if right { b.next(i) } else { b.prev(i) };
    let mut started = false;
    let mut scanned = 0usize;
    while scanned < MAX_SCAN && if right { pos < b.len() } else { pos > 0 } {
        let to = step(pos);
        // A cursor left on a UTF-8 continuation byte after a reload has no
        // previous character boundary at `prev(pos) == pos`. Stop instead of
        // spinning forever.
        if to == pos {
            break;
        }
        let Some(ch) = b.byte(to.min(pos)) else {
            break;
        };
        if started && (!included(ch) || (right && camel && ch.is_ascii_uppercase())) {
            break;
        }
        started |= included(ch);
        pos = to;
        scanned += 1;
        if !right && camel && ch.is_ascii_uppercase() {
            break;
        }
    }
    pos
}
impl File {
    fn token_boundary(&self, pos: usize, right: bool) -> usize {
        let b = &self.doc.buffer;
        if self.indexed != Some(b.revision()) {
            return boundary(b, pos, right, false, false);
        }
        let tokens = &self.syntax.tokens;
        let keep = |t: &&fiveed_syntax::Token| {
            t.kind().category() != Category::Whitespace && t.at() < t.end()
        };
        if right {
            let i = tokens.partition_point(|t| t.end() <= pos);
            tokens[i..].iter().find(keep).map_or(b.len(), |t| t.end())
        } else {
            let i = tokens.partition_point(|t| t.at() < pos);
            tokens[..i].iter().rev().find(keep).map_or(0, |t| t.at())
        }
    }
    pub(super) fn seek(&self, seek: command::BoundarySeek, pos: usize) -> usize {
        let b = &self.doc.buffer;
        let right = seek.right;
        match seek.kind {
            command::BoundaryKind::Token => self.token_boundary(pos, right),
            command::BoundaryKind::Whitespace => boundary(b, pos, right, false, false),
            command::BoundaryKind::WhitespaceOrToken => {
                let space = boundary(b, pos, right, false, false);
                let token = self.token_boundary(pos, right);
                if right {
                    space.min(token)
                } else {
                    space.max(token)
                }
            }
            command::BoundaryKind::AlphaNumeric | command::BoundaryKind::AlphaNumericOrCamel => {
                boundary(b, pos, right, true, seek.camel)
            }
        }
    }
    pub(super) fn seek_blank(&mut self, p: usize, seek: command::BlankLineSeek) {
        let b = &self.doc.buffer;
        let row = blank_row(b, b.row(self.views[p].cursor), seek.forward);
        let line = b.line(row);
        self.views[p].cursor = match seek.target {
            command::BlankTarget::LineStart => line.start,
            command::BlankTarget::LineEnd => line.end,
            command::BlankTarget::Leading => leading(b, line),
        };
    }
    pub(super) fn line_edit(&mut self, p: usize, edit: command::LineEdit) {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let row = b.row(pos);
        let line = b.line(row);
        match edit {
            command::LineEdit::Duplicate => {
                let mut data = b.slice(line.clone()).into_owned();
                if row + 1 < b.line_count() {
                    data.extend_from_slice(&b.slice(line.end..b.start(row + 1)))
                } else {
                    data.extend_from_slice(self.newline())
                }
                self.change(p, line.start..line.start, &data);
                self.views[p].cursor = pos + data.len();
            }
            command::LineEdit::Delete => {
                let start = if row + 1 == b.line_count() {
                    b.prev(line.start)
                } else {
                    line.start
                };
                self.change(p, start..b.start(row + 1), b"");
            }
            command::LineEdit::Move { up } => {
                let Some(first) = (if up { row.checked_sub(1) } else { Some(row) }) else {
                    return;
                };
                if first + 1 >= b.line_count() {
                    return;
                }
                let a = b.line(first);
                let z = b.line(first + 1);
                let mut bytes = b.slice(z.clone()).into_owned();
                bytes.extend_from_slice(&b.slice(a.end..z.start));
                let between = a.start + bytes.len();
                bytes.extend_from_slice(&b.slice(a.clone()));
                self.change(p, a.start..z.end, &bytes);
                self.views[p].cursor = if up { a.start } else { between }
            }
            command::LineEdit::Comment { action } => {
                let at = leading(b, line);
                let present = b.byte(at) == Some(b'/') && b.byte(at + 1) == Some(b'/');
                let edit = if present && action != command::CommentAction::Add {
                    Edit {
                        range: at..at + 2,
                        text: b"",
                    }
                } else if !present && action != command::CommentAction::Remove {
                    Edit {
                        range: at..at,
                        text: b"//",
                    }
                } else {
                    return;
                };
                if self.doc.buffer.edit(&[edit], &mut self.views).is_err() {
                    debug_assert!(false, "comment range is valid");
                }
            }
            command::LineEdit::Clean { all_lines } => {
                let mut edits = vec![];
                for row in 0..b.line_count() {
                    let line = b.line(row);
                    let mut at = line.end;
                    let floor = line.start.max(line.end.saturating_sub(MAX_SCAN));
                    while at > floor && b.byte(at - 1).is_some_and(|c| c.is_ascii_whitespace()) {
                        at -= 1
                    }
                    if at < line.end && (all_lines || at > line.start) {
                        edits.push(Edit {
                            range: at..line.end,
                            text: b"",
                        })
                    }
                }
                if self.doc.buffer.edit(&edits, &mut self.views).is_err() {
                    debug_assert!(false, "trailing-whitespace edits are disjoint");
                }
            }
        }
    }
    pub(super) fn write_code(&mut self, p: usize, code: command::WriteCode, cfg: &Config) {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let nl = self.newline();
        match code {
            command::WriteCode::Insert(text) => self.change(p, pos..pos, text),
            command::WriteCode::Tag(tag) => {
                let tag = match tag {
                    command::WriteTag::Note => "NOTE",
                    command::WriteTag::Hack => "HACK",
                    command::WriteTag::Todo => "TODO",
                };
                let name = cfg.string("user_name").unwrap_or("");
                let label = if name.is_empty() {
                    format!("// {tag}: ")
                } else {
                    format!("// {tag}({name}): ")
                };
                self.change(p, pos..pos, label.as_bytes())
            }
            command::WriteCode::OpenBraces { close } => {
                let line = b.line(b.row(pos));
                let prefix = b.slice(line.start..leading(b, line.clone()).min(pos));
                let mut data = [b"{".as_slice(), nl, &prefix].concat();
                push_indent_unit(cfg, &mut data);
                let cursor = pos + data.len();
                data.extend_from_slice(nl);
                data.extend_from_slice(&prefix);
                data.extend_from_slice(close);
                self.change(p, pos..pos, &data);
                self.views[p].cursor = cursor;
            }
            command::WriteCode::Enclose { open, close } => {
                let range = self.views[p].selection().unwrap_or(pos..pos);
                let a = b.start(b.row(range.start));
                let z = b.line(b.row(range.end)).end;
                if self
                    .doc
                    .buffer
                    .edit(
                        &[
                            Edit {
                                range: a..a,
                                text: &[open, nl].concat(),
                            },
                            Edit {
                                range: z..z,
                                text: &[nl, close].concat(),
                            },
                        ],
                        &mut self.views,
                    )
                    .is_err()
                {
                    debug_assert!(false, "enclosing line delimiters are ordered");
                    return;
                }
                self.views[p].cursor = pos + open.len() + nl.len()
            }
        }
    }
}

pub(super) fn column(b: &Buffer, at: usize, end: usize, tab: usize) -> usize {
    // Cap the scan on pathological single-line files; beyond the cap count
    // remaining bytes as one column each so frame drawing stays bounded.
    let stop = end.min(at.saturating_add(MAX_SCAN));
    let col = advance_column(b, at, stop, tab, 0);
    if stop < end { col + (end - stop) } else { col }
}
pub(super) fn advance_column(
    b: &Buffer,
    mut at: usize,
    end: usize,
    tab: usize,
    mut col: usize,
) -> usize {
    while at < end && at < b.len() {
        col += if b.byte(at) == Some(b'\t') {
            tab - col % tab
        } else {
            1
        };
        at = b.next(at);
    }
    col
}
pub(super) fn position(b: &Buffer, row: usize, col: usize, tab: usize) -> usize {
    let line = b.line(row);
    let stop = line.end.min(line.start.saturating_add(MAX_SCAN));
    let mut at = line.start;
    let mut x = 0;
    while at < line.end && at < stop && x < col {
        x += if b.byte(at) == Some(b'\t') {
            tab - x % tab
        } else {
            1
        };
        at = b.next(at);
    }
    at
}

impl Editor {
    /// Cursor motion and view/selection commands that are safe on read-only
    /// buffers (the original execute arm order placed them before the guard).
    pub(super) fn motion_command(&mut self, cmd: Command) -> bool {
        let p = self.active;
        let id = self.panes[p].file;
        let f = &mut self.files[id];
        let view = f.views[p];
        let pos = view.cursor;
        let b = &f.doc.buffer;
        let row = b.row(pos);
        let line = b.line(row);
        match cmd {
            MoveLeft => f.views[p].cursor = b.prev(pos),
            MoveRight => f.views[p].cursor = b.next(pos),
            GotoBeginningOfFile => f.views[p].cursor = 0,
            GotoEndOfFile => f.views[p].cursor = b.len(),
            SeekBeginningOfLine | SeekBeginningOfTextualLine => f.views[p].cursor = line.start,
            SeekEndOfLine | SeekEndOfTextualLine => f.views[p].cursor = line.end,
            ToggleLineWrap => {
                let wrapping = f.wraps(self.view.wrap_code, self.view.wrap_output);
                f.wrap = Some(!wrapping);
                self.panes[p].left = 0;
                self.session.message = if wrapping {
                    "Line wrap off"
                } else {
                    "Line wrap on"
                }
                .into()
            }
            LeftAdjustView => {
                self.panes[p].left = column(b, line.start, pos, self.view.tab).saturating_sub(1)
            }
            SelectAll => {
                f.views[p] = View {
                    mark: Some(0),
                    cursor: b.len(),
                }
            }
            SetMark => f.views[p].mark = Some(pos),
            CursorMarkSwap => {
                if let Some(mark) = view.mark {
                    f.views[p] = View {
                        cursor: mark,
                        mark: Some(pos),
                    }
                }
            }
            ClipboardRecordClip => (),
            Copy => {
                if let Some(range) = view.selection() {
                    self.clipboard.record(b.slice(range).into_owned(), true)
                }
            }
            _ => {
                if let Some(motion) = command::vertical_move(cmd) {
                    let n = motion.rows(self.session.rows.max(1));
                    let up = motion.up;
                    let cols = self.panes[p].cols;
                    let wrapping = f.wraps(self.view.wrap_code, self.view.wrap_output) && cols > 0;
                    let to = if wrapping || f.indents.is_some() {
                        let shape =
                            f.shape(wrapping, cols, self.view.tab, self.view.regular_indent);
                        let (_, _, col) = shape.locate(pos);
                        shape.vertical(pos, n, !up, col)
                    } else {
                        let b = &f.doc.buffer;
                        let to = if up {
                            row.saturating_sub(n)
                        } else {
                            (row + n).min(b.line_count() - 1)
                        };
                        position(
                            b,
                            to,
                            column(b, line.start, pos, self.view.tab),
                            self.view.tab,
                        )
                    };
                    f.views[p].cursor = to;
                } else if let Some(seek) = command::boundary_seek(cmd)
                    && command::boundary_delete(cmd).is_none()
                {
                    f.views[p].cursor = f.seek(seek, pos)
                } else if let Some(seek) = command::blank_line_seek(cmd) {
                    f.seek_blank(p, seek)
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// Editing commands that mutate the active buffer; the caller has already
    /// applied the read-only guard.
    pub(super) fn editing_command(&mut self, cmd: Command) -> io::Result<bool> {
        let p = self.active;
        let id = self.panes[p].file;
        if matches!(
            cmd,
            IfReadOnlyGotoPosition | IfReadOnlyGotoPositionSamePanel
        ) {
            self.newline();
            return Ok(true);
        }
        let f = &mut self.files[id];
        let view = f.views[p];
        let pos = view.cursor;
        let b = &mut f.doc.buffer;
        match cmd {
            Undo => {
                b.undo(&mut f.views);
            }
            Redo => {
                b.redo(&mut f.views);
            }
            BackspaceChar | DeleteChar => {
                let range = if self.session.notepad
                    && let Some(selected) = view.selection().filter(|s| !s.is_empty())
                {
                    selected
                } else if cmd == BackspaceChar {
                    b.prev(pos)..pos
                } else {
                    pos..b.next(pos)
                };
                f.change(p, range, b"")
            }
            ToUppercase | ToLowercase => {
                if let Some(range) = view.selection() {
                    let mut text = b.slice(range.clone()).into_owned();
                    if cmd == ToUppercase {
                        text.make_ascii_uppercase()
                    } else {
                        text.make_ascii_lowercase()
                    }
                    f.change(p, range, &text);
                    f.views[p] = view;
                }
            }
            Cut | DeleteRange => {
                if let Some(range) = view.selection() {
                    if cmd == Cut {
                        self.clipboard
                            .record(b.slice(range.clone()).into_owned(), true)
                    }
                    f.change(p, range, b"")
                }
            }
            _ => {
                if let Some(edit) = command::line_edit(cmd) {
                    f.line_edit(p, edit)
                } else if let Some(code) = command::write_code(cmd) {
                    f.write_code(p, code, &self.build.settings)
                } else if let (Some(seek), Some(delete)) =
                    (command::boundary_seek(cmd), command::boundary_delete(cmd))
                {
                    let to = f.seek(seek, pos);
                    let range = match delete {
                        command::BoundaryDelete::SnipeBackward => {
                            to..pos.min(f.seek(command::SNIPE_FORWARD, to))
                        }
                        command::BoundaryDelete::SnipeForward => {
                            pos.max(f.seek(command::SNIPE_BACKWARD, to))..to
                        }
                        command::BoundaryDelete::Between => to.min(pos)..to.max(pos),
                    };
                    if !range.is_empty() {
                        f.change(p, range, b"")
                    }
                } else {
                    return Ok(false);
                }
            }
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
    fn boundary_motion_terminates_on_a_continuation_byte() {
        let mut e = code_editor("\u{e8}".as_bytes()); // C3 A8
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = 1;
        for kind in [
            command::BoundaryKind::Token,
            command::BoundaryKind::Whitespace,
            command::BoundaryKind::WhitespaceOrToken,
            command::BoundaryKind::AlphaNumeric,
            command::BoundaryKind::AlphaNumericOrCamel,
        ] {
            for right in [false, true] {
                let seek = command::BoundarySeek {
                    kind,
                    camel: matches!(kind, command::BoundaryKind::AlphaNumericOrCamel),
                    right,
                };
                let to = e.files[id].seek(seek, 1);
                assert!(to <= e.files[id].doc.buffer.len());
            }
        }
        for cmd in [
            MoveLeftWhitespaceBoundary,
            MoveLeftWhitespaceOrTokenBoundary,
            MoveLeftTokenBoundary,
            MoveLeftAlphaNumericBoundary,
            SnipeBackwardWhitespaceOrTokenBoundary,
        ] {
            e.files[id].views[0].cursor = 1;
            let _ = e.run(cmd);
            assert!(e.files[id].views[0].cursor <= e.files[id].doc.buffer.len());
        }
    }

    #[test]
    fn giant_word_boundary_motion_is_capped() {
        let mut e = code_editor(&vec![b'a'; 1 << 20]);
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = 0;
        let to = e.files[id].seek(
            command::BoundarySeek {
                kind: command::BoundaryKind::AlphaNumeric,
                camel: false,
                right: true,
            },
            0,
        );
        assert!(to <= MAX_SCAN);
    }

    #[test]
    fn giant_line_indentation_scans_are_capped() {
        let mut bytes = vec![b' '; MAX_SCAN * 4];
        bytes.extend_from_slice(b"x");
        let e = code_editor(&bytes);
        let b = &e.files[0].doc.buffer;
        let line = b.line(0);
        let at = leading(b, line.clone());
        assert!(at <= MAX_SCAN && at < line.end);
        let to = position(b, 0, usize::MAX, 4);
        assert!(to <= line.start + MAX_SCAN + 4);
    }
}
