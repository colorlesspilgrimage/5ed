//! The terminal emulator of agent panes, ported from the C++ `5ed_term.cpp`
//! so both implementations share one golden file and one set of recorded
//! program streams. It keeps an xterm-like screen, a reflowing scrollback,
//! the status replies programs ask for, and the key and mouse encodings.
use crate::cell::{Cell, Row, WIDE_TAIL, WRAPPED, blank_rows, clear_wide_edges, line_text};
use crate::parser::{MAX_PARAMS, State};
use crate::screen::Saved;
use crate::select::selection_span;
use std::collections::VecDeque;

/// Largest grid an emulator will allocate, matching the PTY's clamp in
/// `lib.rs`. Untrusted resize requests must not turn into huge allocations.
pub(crate) const MAX_COLS: i32 = 1024;
pub(crate) const MAX_ROWS: i32 = 512;
/// Cell-work allowed for one `process` call, plus a little per input byte.
/// A short hostile stream (e.g. repeated repeat/scroll/reset sequences) can
/// otherwise do many screens' worth of work per byte; once the budget runs
/// out the remaining input of the chunk is dropped cleanly.
const WORK_BASE: u64 = 1_500_000;
const WORK_PER_BYTE: u64 = 8;

#[derive(Default)]
pub struct Emulator {
    pub(crate) cols: i32,
    pub(crate) rows: i32,
    pub(crate) main: Vec<Row>,
    pub(crate) alt: Vec<Row>,
    pub(crate) using_alt: bool,
    pub(crate) cur_x: i32,
    pub(crate) cur_y: i32,
    pub(crate) pending_wrap: bool,
    pub(crate) cur_fg: u32,
    pub(crate) cur_bg: u32,
    pub(crate) cur_attr: u16,
    pub(crate) scroll_top: i32,
    pub(crate) scroll_bot: i32,
    pub(crate) saved_main: Saved,
    pub(crate) saved_alt: Saved,
    pub(crate) tabs: Vec<bool>,
    pub(crate) mode_wrap: bool,
    pub(crate) mode_origin: bool,
    pub(crate) mode_insert: bool,
    pub(crate) mode_newline: bool,
    pub(crate) cursor_visible: bool,
    pub(crate) app_cursor_keys: bool,
    pub(crate) app_keypad: bool,
    pub(crate) bracketed_paste: bool,
    pub(crate) focus_events: bool,
    pub(crate) mouse_mode: i32,
    pub(crate) mouse_encoding: i32,
    pub(crate) sync_output: bool,
    pub(crate) charset: [u8; 2],
    pub(crate) gl: usize,
    pub(crate) scrollback: VecDeque<Row>,
    pub(crate) sb_max: usize,
    pub(crate) sb_pushed: i64,
    pub(crate) state: State,
    pub(crate) params: [i32; MAX_PARAMS],
    pub(crate) param_colon: [bool; MAX_PARAMS],
    pub(crate) param_count: usize,
    pub(crate) param_seen: bool,
    pub(crate) inter: Vec<u8>,
    pub(crate) private_marker: u8,
    pub(crate) string_kind: u8,
    pub(crate) string: Vec<u8>,
    pub(crate) utf8_code: u32,
    pub(crate) utf8_left: u32,
    /// Smallest code point the current multi-byte sequence may encode, to
    /// reject overlong forms that would smuggle control characters.
    pub(crate) utf8_min: u32,
    pub(crate) last_printed: u32,
    pub(crate) reply: Vec<u8>,
    pub(crate) title: String,
    /// Remaining cell-work for the current `process` call.
    pub(crate) work: u64,
    /// Set when `work` ran out; the parser stops and drops the rest.
    pub(crate) exhausted: bool,
}

impl Emulator {
    pub fn new(rows: u16, cols: u16, scrollback: usize) -> Self {
        let (cols, rows) = (
            i32::from(cols.max(1)).min(MAX_COLS),
            i32::from(rows.max(1)).min(MAX_ROWS),
        );
        let mut term = Self {
            cols,
            rows,
            main: blank_rows(cols, rows),
            alt: blank_rows(cols, rows),
            tabs: vec![false; cols as usize],
            sb_max: scrollback,
            work: WORK_BASE,
            ..Self::default()
        };
        term.reset_modes();
        term
    }

    // ---- State the pane reads.

    /// `(rows, cols)`.
    pub fn size(&self) -> (u16, u16) {
        (self.rows as u16, self.cols as u16)
    }
    /// `(row, col)` of the cursor.
    pub fn cursor_position(&self) -> (u16, u16) {
        (self.cur_y as u16, self.cur_x as u16)
    }
    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }
    pub fn alternate_screen(&self) -> bool {
        self.using_alt
    }
    /// 0, 1000 (buttons), 1002 (drag) or 1003 (all motion).
    pub fn mouse_mode(&self) -> i32 {
        self.mouse_mode
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Take the pending replies for the program.
    pub fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.reply)
    }
    pub fn scrollback_count(&self) -> usize {
        if self.using_alt {
            0
        } else {
            self.scrollback.len()
        }
    }
    /// Row `r` of the picture scrolled `offset` lines back.
    pub fn view_line(&self, r: usize, offset: usize) -> &[Cell] {
        let count = self.scrollback_count();
        let index = count.saturating_sub(offset.min(count)).saturating_add(r);
        if index < count {
            &self.scrollback[index]
        } else {
            let row = (index - count).min(self.rows.saturating_sub(1) as usize);
            &self.screen()[row]
        }
    }
    /// The text of the screen, one line per row, without trailing spaces.
    pub fn contents(&self) -> String {
        let lines: Vec<_> = (0..self.rows as usize)
            .map(|r| line_text(self.view_line(r, 0), false))
            .collect();
        lines.join("\n").trim_end_matches('\n').to_owned()
    }

    // ---- Selection support.

    /// A stable number for row `r` of the picture `offset` lines back.
    pub fn line_id(&self, r: usize, offset: usize) -> i64 {
        if self.using_alt {
            return r as i64;
        }
        self.sb_pushed - offset.min(self.scrollback.len()) as i64 + r as i64
    }
    pub fn line_by_id(&self, id: i64) -> Option<&[Cell]> {
        if self.using_alt {
            return (0..i64::from(self.rows))
                .contains(&id)
                .then(|| &self.alt[id as usize][..]);
        }
        let oldest = self.sb_pushed - self.scrollback.len() as i64;
        if id < oldest || id >= self.sb_pushed + i64::from(self.rows) {
            return None;
        }
        Some(if id < self.sb_pushed {
            &self.scrollback[(id - oldest) as usize]
        } else {
            &self.main[(id - self.sb_pushed) as usize]
        })
    }
    /// The text from `(id0, col0)` to `(id1, col1)`, both included. A line
    /// the program wrapped is joined to the next one.
    pub(crate) fn select_text(&self, mut a: (i64, usize), mut b: (i64, usize)) -> String {
        if b < a {
            std::mem::swap(&mut a, &mut b)
        }
        let (first_id, last_id) = if self.using_alt {
            (0, i64::from(self.rows) - 1)
        } else {
            let oldest = self.sb_pushed - self.scrollback.len() as i64;
            (oldest, self.sb_pushed + i64::from(self.rows) - 1)
        };
        let from = a.0.max(first_id);
        let to = b.0.min(last_id);
        if from > to {
            return String::new();
        }
        let mut out = String::new();
        for id in from..=to {
            let mut joined = false;
            if let Some(cells) = self.line_by_id(id).filter(|c| !c.is_empty()) {
                let width = cells.len();
                if let Some((first, last)) = selection_span((a, b), id, cells) {
                    joined = id < to && last == width - 1 && cells[width - 1].attr & WRAPPED != 0;
                    out += &line_text(&cells[first..=last], joined)
                }
            }
            if id < to && !joined {
                out.push('\n')
            }
        }
        out
    }

    // ---- Feeding output.

    /// Charge cell-work against the current `process` budget. On exhaustion
    /// sets `exhausted` and returns false; callers leave state untouched.
    pub(crate) fn charge(&mut self, units: u64) -> bool {
        if self.work < units {
            self.exhausted = true;
            false
        } else {
            self.work -= units;
            true
        }
    }

    pub fn process(&mut self, bytes: &[u8]) {
        self.work = WORK_BASE.saturating_add(bytes.len() as u64 * WORK_PER_BYTE);
        self.exhausted = false;
        let mut rest = bytes;
        while let Some((&b, tail)) = rest.split_first() {
            if self.state == State::Ground
                && self.utf8_left == 0
                && !self.mode_insert
                && self.charset[self.gl] != b'0'
            {
                if (b' '..=b'~').contains(&b) && !self.pending_wrap {
                    let limit = rest.len().min((self.cols - self.cur_x) as usize);
                    let n = rest[..limit]
                        .iter()
                        .take_while(|&&c| (b' '..=b'~').contains(&c))
                        .count();
                    if !self.charge(n as u64) {
                        break;
                    }
                    self.print_ascii(&rest[..n]);
                    rest = &rest[n..];
                    continue;
                }
                if b == b'\r' && rest.len() >= 2 && rest[1] == b'\n' {
                    // CR LF: column 0, one line feed, wrap cleared.
                    if !self.charge(2) {
                        break;
                    }
                    self.cur_x = 0;
                    self.pending_wrap = false;
                    self.index();
                    self.pending_wrap = false;
                    rest = &rest[2..];
                    if self.exhausted {
                        break;
                    }
                    continue;
                }
            }
            if !self.charge(1) {
                break;
            }
            self.byte(b);
            rest = tail;
            if self.exhausted {
                break;
            }
        }
        if self.exhausted {
            self.abandon_input();
            self.exhausted = false;
        }
    }

    // A printable run fits on one row. Only wide cells crossing either
    // boundary can leave an orphan outside the overwritten range.
    fn print_ascii(&mut self, bytes: &[u8]) {
        let x = self.cur_x as usize;
        let y = self.cur_y as usize;
        let end = x + bytes.len();
        let blank = self.blank();
        let style = Cell {
            ch: 0,
            fg: self.cur_fg,
            bg: self.cur_bg,
            attr: self.cur_attr,
        };
        let row = &mut self.screen_mut()[y];
        clear_wide_edges(row, x, end, blank);
        for (cell, &byte) in row[x..end].iter_mut().zip(bytes) {
            *cell = Cell {
                ch: u32::from(byte),
                ..style
            };
        }
        self.last_printed = u32::from(bytes[bytes.len() - 1]);
        self.cur_x = (end as i32).min(self.cols - 1);
        self.pending_wrap = end as i32 == self.cols && self.mode_wrap;
    }

    /// A text dump in the format of the C++ test, for the shared golden file.
    #[doc(hidden)]
    pub fn dump(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let b = |v: bool| i32::from(v);
        let _ = writeln!(
            out,
            "size {}x{} cursor {},{}{} region {}-{} alt {}",
            self.cols,
            self.rows,
            self.cur_x,
            self.cur_y,
            if self.pending_wrap { " wrap" } else { "" },
            self.scroll_top,
            self.scroll_bot,
            b(self.using_alt)
        );
        let _ = writeln!(
            out,
            "modes wrap={} origin={} insert={} nl={} cursor={} appcur={} appkp={} paste={} focus={} mouse={}",
            b(self.mode_wrap),
            b(self.mode_origin),
            b(self.mode_insert),
            b(self.mode_newline),
            b(self.cursor_visible),
            b(self.app_cursor_keys),
            b(self.app_keypad),
            b(self.bracketed_paste),
            b(self.focus_events),
            b(self.mouse_mode != 0)
        );
        if !self.title.is_empty() {
            let _ = writeln!(out, "title {}", self.title);
        }
        for r in 0..self.rows as usize {
            let _ = writeln!(out, "|{}|", line_text(self.view_line(r, 0), false));
        }
        let name = |c: u32| match c >> 24 {
            0 if c == 0 => "-".to_owned(),
            1 => format!("i{}", c & 0xFF),
            _ => format!("#{:06x}", c & 0xFFFFFF),
        };
        let style = |c: &Cell| c.attr & !(WIDE_TAIL | WRAPPED);
        for r in 0..self.rows as usize {
            let cells = self.view_line(r, 0);
            let mut c = 0;
            while c < cells.len() {
                let cell = &cells[c];
                if cell.fg == 0 && cell.bg == 0 && style(cell) == 0 {
                    c += 1;
                    continue;
                }
                let mut end = c + 1;
                while end < cells.len()
                    && cells[end].fg == cell.fg
                    && cells[end].bg == cell.bg
                    && style(&cells[end]) == style(cell)
                {
                    end += 1
                }
                let _ = writeln!(
                    out,
                    "style {r}:{c}-{} fg={} bg={} attr={:x}",
                    end - 1,
                    name(cell.fg),
                    name(cell.bg),
                    style(cell)
                );
                c = end
            }
        }
        let count = self.scrollback_count();
        if count > 0 {
            let _ = writeln!(out, "scrollback {count}");
            for i in 0..count {
                let _ = writeln!(out, "|{}|", line_text(self.view_line(0, count - i), false));
            }
        }
        if !self.reply.is_empty() {
            let mut text = String::new();
            for &c in &self.reply {
                match c {
                    0x1B => text += "\\e",
                    0x20..0x7F if c != b'\\' => text.push(char::from(c)),
                    _ => text += &format!("\\x{c:02x}"),
                }
            }
            let _ = writeln!(out, "reply {text}");
        }
        out
    }
}

#[test]
fn selected_text_clamps_scrollback_and_wide_characters() {
    let mut t = Emulator::new(3, 10, 5);
    t.process(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
    assert_eq!(t.select_text((1, 1), (4, 1)), "wo\nthree\nfour\nfi");
    assert_eq!(t.select_text((4, 1), (1, 1)), "wo\nthree\nfour\nfi");

    let mut t = Emulator::new(4, 6, 0);
    t.process(b"ab cdef  ghij\r\nnext");
    assert_eq!(t.select_text((0, 0), (3, 3)), "ab cdef  ghij\nnext");
    assert_eq!(t.select_text((0, 3), (1, 3)), "cdef  g");

    let mut t = Emulator::new(2, 12, 0);
    t.process("ab \u{4e2d} cd/ef g".as_bytes());
    assert_eq!(t.select_text((0, 4), (0, 4)), "\u{4e2d}");
}

#[test]
fn extremal_selection_range_stays_bounded() {
    let mut t = Emulator::new(4, 10, 5);
    t.process(b"hello\r\nworld");
    let text = t.select_text((i64::MIN, 0), (i64::MAX, 0));
    assert!(text.len() < 1024, "{}", text.len());
}

#[test]
fn ascii_runs_match_bytewise_output() {
    let stream = "界界界\r\x1b[2GXabc\x1b[31mred\x1b[3b\x1b[0m\r\n0123456789\r\n\x1b(0qqq\x1b(Bhello!\x1b[4hinsert\x1b[4l\x1b[?7lno wrap here\x1b[?7h\r\nlast line";
    for cols in [1, 2, 6, 12] {
        for history in [0, 2, 100] {
            let mut fast = Emulator::new(3, cols, history);
            let mut slow = Emulator::new(3, cols, history);
            for chunk in stream.as_bytes().chunks(11) {
                fast.process(chunk);
                for &b in chunk {
                    slow.byte(b);
                }
                assert_eq!(fast.main, slow.main);
                assert_eq!(fast.scrollback, slow.scrollback);
                assert_eq!(fast.cursor_position(), slow.cursor_position());
                assert_eq!(fast.pending_wrap, slow.pending_wrap);
                assert_eq!(fast.last_printed, slow.last_printed);
            }
        }
    }
}
