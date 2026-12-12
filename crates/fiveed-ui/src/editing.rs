use super::*;
use fiveed_syntax::Category;

pub(super) fn leading(b: &Buffer, line: Range<usize>) -> usize {
    line.clone()
        .find(|&i| !matches!(b.byte(i), Some(b' ' | b'\t')))
        .unwrap_or(line.end)
}
pub(super) fn eol(b: &Buffer) -> &'static [u8] {
    if b.byte(b.line(0).end) == Some(b'\r') {
        b"\r\n"
    } else {
        b"\n"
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
    while if right { pos < b.len() } else { pos > 0 } {
        let to = step(pos);
        let ch = b.byte(to.min(pos)).unwrap();
        if started && (!included(ch) || (right && camel && ch.is_ascii_uppercase())) {
            break;
        }
        started |= included(ch);
        pos = to;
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
        let keep =
            |t: &&fiveed_syntax::Token| t.kind.category() != Category::Whitespace && t.at < t.end;
        if right {
            let i = tokens.partition_point(|t| t.end <= pos);
            tokens[i..].iter().find(keep).map_or(b.len(), |t| t.end)
        } else {
            let i = tokens.partition_point(|t| t.at < pos);
            tokens[..i].iter().rev().find(keep).map_or(0, |t| t.at)
        }
    }
    pub(super) fn seek(&self, cmd: Command, pos: usize) -> usize {
        let b = &self.doc.buffer;
        let right = matches!(
            cmd,
            MoveRightAlphaNumericBoundary
                | MoveRightAlphaNumericOrCamelBoundary
                | MoveRightWhitespaceBoundary
                | MoveRightWhitespaceOrTokenBoundary
                | MoveRightTokenBoundary
                | DeleteAlphaNumericBoundary
                | SnipeForwardWhitespaceOrTokenBoundary
        );
        match cmd {
            MoveRightTokenBoundary | MoveLeftTokenBoundary => self.token_boundary(pos, right),
            MoveLeftWhitespaceBoundary | MoveRightWhitespaceBoundary => {
                boundary(b, pos, right, false, false)
            }
            MoveRightWhitespaceOrTokenBoundary
            | MoveLeftWhitespaceOrTokenBoundary
            | SnipeForwardWhitespaceOrTokenBoundary
            | SnipeBackwardWhitespaceOrTokenBoundary => {
                let space = boundary(b, pos, right, false, false);
                let token = self.token_boundary(pos, right);
                if right {
                    space.min(token)
                } else {
                    space.max(token)
                }
            }
            _ => boundary(
                b,
                pos,
                right,
                true,
                matches!(
                    cmd,
                    MoveRightAlphaNumericOrCamelBoundary | MoveLeftAlphaNumericOrCamelBoundary
                ),
            ),
        }
    }
    pub(super) fn seek_blank(&mut self, p: usize, cmd: Command) {
        let b = &self.doc.buffer;
        let forward = matches!(
            cmd,
            MoveDownToBlankLine | MoveDownToBlankLineEnd | MoveDownToBlankLineSkipWhitespace
        );
        let row = blank_row(b, b.row(self.views[p].cursor), forward);
        let line = b.line(row);
        self.views[p].cursor = match cmd {
            MoveUpToBlankLine | MoveDownToBlankLine => line.start,
            MoveUpToBlankLineEnd | MoveDownToBlankLineEnd => line.end,
            _ => leading(b, line),
        };
    }
    pub(super) fn line_edit(&mut self, p: usize, cmd: Command) {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let row = b.row(pos);
        let line = b.line(row);
        match cmd {
            DuplicateLine => {
                let mut data = b.slice(line.clone()).into_owned();
                if row + 1 < b.line_count() {
                    data.extend_from_slice(&b.slice(line.end..b.start(row + 1)))
                } else {
                    data.extend_from_slice(eol(b))
                }
                self.change(p, line.start..line.start, &data);
                self.views[p].cursor = pos + data.len();
            }
            DeleteLine => {
                let start = if row + 1 == b.line_count() {
                    b.prev(line.start)
                } else {
                    line.start
                };
                self.change(p, start..b.start(row + 1), b"");
            }
            MoveLineUp | MoveLineDown => {
                let Some(first) = (if cmd == MoveLineUp {
                    row.checked_sub(1)
                } else {
                    Some(row)
                }) else {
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
                self.views[p].cursor = if cmd == MoveLineUp { a.start } else { between }
            }
            CommentLine | UncommentLine | CommentLineToggle => {
                let at = leading(b, line);
                let present = b.byte(at) == Some(b'/') && b.byte(at + 1) == Some(b'/');
                let edit = if present && cmd != CommentLine {
                    Edit {
                        range: at..at + 2,
                        text: b"",
                    }
                } else if !present && cmd != UncommentLine {
                    Edit {
                        range: at..at,
                        text: b"//",
                    }
                } else {
                    return;
                };
                self.doc
                    .buffer
                    .edit(&[edit], &mut self.views)
                    .expect("comment range");
            }
            CleanAllLines | CleanTrailingWhitespace => {
                let mut edits = vec![];
                for row in 0..b.line_count() {
                    let line = b.line(row);
                    let mut at = line.end;
                    while at > line.start && b.byte(at - 1).is_some_and(|c| c.is_ascii_whitespace())
                    {
                        at -= 1
                    }
                    if at < line.end && (cmd == CleanAllLines || at > line.start) {
                        edits.push(Edit {
                            range: at..line.end,
                            text: b"",
                        })
                    }
                }
                self.doc
                    .buffer
                    .edit(&edits, &mut self.views)
                    .expect("disjoint lines");
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn write_code(&mut self, p: usize, cmd: Command, cfg: &Config) {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let nl = eol(b);
        match cmd {
            WriteZeroStruct => self.change(p, pos..pos, b" = {};"),
            WriteSpace => self.change(p, pos..pos, b" "),
            WriteUnderscore => self.change(p, pos..pos, b"_"),
            WriteNote | WriteTodo | WriteHack => {
                let tag = match cmd {
                    WriteNote => "NOTE",
                    WriteHack => "HACK",
                    _ => "TODO",
                };
                let name = cfg.string("user_name").unwrap_or("");
                let label = if name.is_empty() {
                    format!("// {tag}: ")
                } else {
                    format!("// {tag}({name}): ")
                };
                self.change(p, pos..pos, label.as_bytes())
            }
            OpenLongBraces | OpenLongBracesSemicolon | OpenLongBracesBreak => {
                let line = b.line(b.row(pos));
                let prefix = b.slice(line.start..leading(b, line.clone()).min(pos));
                let mut data = [b"{".as_slice(), nl, &prefix].concat();
                if cfg.flag("indent_with_tabs", false) {
                    data.push(b'\t')
                } else {
                    data.extend(std::iter::repeat_n(
                        b' ',
                        cfg.number("indent_width").unwrap_or(4).clamp(1, 64) as usize,
                    ))
                }
                let cursor = pos + data.len();
                data.extend_from_slice(nl);
                data.extend_from_slice(&prefix);
                data.extend_from_slice(match cmd {
                    OpenLongBracesSemicolon => b"};",
                    OpenLongBracesBreak => b"}break;",
                    _ => b"}",
                });
                self.change(p, pos..pos, &data);
                self.views[p].cursor = cursor;
            }
            WriteBlock | If0Off | PlaceInScope => {
                let range = self.views[p].selection().unwrap_or(pos..pos);
                let (open, close): (&[u8], &[u8]) = match cmd {
                    If0Off => (b"#if 0", b"#endif"),
                    PlaceInScope => (b"{", b"}"),
                    _ => (b"/* ", b" */"),
                };
                let a = b.start(b.row(range.start));
                let z = b.line(b.row(range.end)).end;
                self.doc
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
                    .expect("enclosing lines");
                self.views[p].cursor = pos + open.len() + nl.len()
            }
            _ => unreachable!(),
        }
    }
}
