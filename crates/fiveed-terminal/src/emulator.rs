//! The terminal emulator of agent panes, ported from the C++ `5ed_term.cpp`
//! so both implementations share one golden file and one set of recorded
//! program streams. It keeps an xterm-like screen, a reflowing scrollback,
//! the status replies programs ask for, and the key and mouse encodings.
use crate::cell::{Cell, Row, WIDE_TAIL, WRAPPED, blank_rows, line_text};
use crate::parser::{MAX_PARAMS, State};
use crate::screen::Saved;
use std::collections::VecDeque;

/// Largest grid an emulator will allocate, matching the PTY's clamp in
/// `lib.rs`. Untrusted resize requests must not turn into huge allocations.
pub(crate) const MAX_COLS: i32 = 1024;
pub(crate) const MAX_ROWS: i32 = 512;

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
    pub(crate) generation: u64,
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
            using_alt: false,
            cur_x: 0,
            cur_y: 0,
            pending_wrap: false,
            cur_fg: 0,
            cur_bg: 0,
            cur_attr: 0,
            scroll_top: 0,
            scroll_bot: 0,
            saved_main: Saved::reset(),
            saved_alt: Saved::reset(),
            tabs: vec![false; cols as usize],
            mode_wrap: true,
            mode_origin: false,
            mode_insert: false,
            mode_newline: false,
            cursor_visible: true,
            app_cursor_keys: false,
            app_keypad: false,
            bracketed_paste: false,
            focus_events: false,
            mouse_mode: 0,
            mouse_encoding: 0,
            sync_output: false,
            charset: [b'B'; 2],
            gl: 0,
            scrollback: VecDeque::new(),
            sb_max: scrollback,
            sb_pushed: 0,
            state: State::Ground,
            params: [0; MAX_PARAMS],
            param_colon: [false; MAX_PARAMS],
            param_count: 0,
            param_seen: false,
            inter: vec![],
            private_marker: 0,
            string_kind: 0,
            string: vec![],
            utf8_code: 0,
            utf8_left: 0,
            utf8_min: 0,
            last_printed: 0,
            reply: vec![],
            title: String::new(),
            generation: 1,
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
    pub fn application_cursor(&self) -> bool {
        self.app_cursor_keys
    }
    pub fn bracketed_paste(&self) -> bool {
        self.bracketed_paste
    }
    pub fn focus_events(&self) -> bool {
        self.focus_events
    }
    /// 0, 1000 (buttons), 1002 (drag) or 1003 (all motion).
    pub fn mouse_mode(&self) -> i32 {
        self.mouse_mode
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Changes whenever the screen may have changed.
    pub fn generation(&self) -> u64 {
        self.generation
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
        let index = count - offset.min(count) + r;
        if index < count {
            &self.scrollback[index]
        } else {
            &self.screen()[(index - count).min(self.rows as usize - 1)]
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
    pub fn select_text(&self, mut a: (i64, usize), mut b: (i64, usize)) -> String {
        if b < a {
            std::mem::swap(&mut a, &mut b)
        }
        let mut out = String::new();
        for id in a.0..=b.0 {
            let mut joined = false;
            if let Some(cells) = self.line_by_id(id).filter(|c| !c.is_empty()) {
                let width = cells.len();
                let mut first = if id == a.0 { a.1 } else { 0 }.min(width - 1);
                let mut last = if id == b.0 { b.1 } else { width - 1 }.min(width - 1);
                if first > 0 && cells[first].wide_tail() {
                    first -= 1
                }
                if last + 1 < width && cells[last + 1].wide_tail() {
                    last += 1
                }
                joined = id < b.0 && last == width - 1 && cells[width - 1].attr & WRAPPED != 0;
                if first <= last {
                    out += &line_text(&cells[first..=last], joined)
                }
            }
            if id < b.0 && !joined {
                out.push('\n')
            }
        }
        out
    }

    // ---- Feeding output.

    pub fn process(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while let Some((&b, tail)) = rest.split_first() {
            if (b' '..=b'~').contains(&b)
                && self.state == State::Ground
                && self.utf8_left == 0
                && !self.pending_wrap
                && !self.mode_insert
                && self.charset[self.gl] != b'0'
            {
                let limit = rest.len().min((self.cols - self.cur_x) as usize);
                let n = rest[..limit]
                    .iter()
                    .take_while(|&&c| (b' '..=b'~').contains(&c))
                    .count();
                self.print_ascii(&rest[..n]);
                rest = &rest[n..];
            } else {
                self.byte(b);
                rest = tail;
            }
        }
        if !bytes.is_empty() {
            self.generation += 1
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
        if x > 0 && row[x].wide_tail() {
            row[x - 1] = blank;
        }
        if end < row.len() && row[end].wide_tail() {
            row[end] = blank;
        }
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
