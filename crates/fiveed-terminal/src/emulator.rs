//! The terminal emulator of agent panes, ported from the C++ `5ed_term.cpp`
//! so both implementations share one golden file and one set of recorded
//! program streams. It keeps an xterm-like screen, a reflowing scrollback,
//! the status replies programs ask for, and the key and mouse encodings.
use fiveed_config::{ALT, CONTROL, SHIFT};
use std::collections::VecDeque;

pub const BOLD: u16 = 0x1;
pub const DIM: u16 = 0x2;
pub const ITALIC: u16 = 0x4;
pub const UNDERLINE: u16 = 0x8;
pub const BLINK: u16 = 0x10;
pub const INVERSE: u16 = 0x20;
pub const HIDDEN: u16 = 0x40;
pub const STRIKE: u16 = 0x80;
pub const WIDE_TAIL: u16 = 0x100;
pub const WRAPPED: u16 = 0x200;

const INDEX: u32 = 0x0100_0000;
const RGB: u32 = 0x0200_0000;
const MAX_PARAMS: usize = 16;
const REPLY_MAX: usize = 1024;
const TITLE_MAX: usize = 256;
const STRING_MAX: usize = 512;

/// A color as the program set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Idx(u8),
    Rgb(u8, u8, u8),
}
impl Color {
    fn from_raw(raw: u32) -> Self {
        match raw >> 24 {
            1 => Self::Idx(raw as u8),
            2 => {
                let [_, r, g, b] = raw.to_be_bytes();
                Self::Rgb(r, g, b)
            }
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub ch: u32,
    fg: u32,
    bg: u32,
    pub attr: u16,
}
impl Cell {
    pub fn fgcolor(&self) -> Color {
        Color::from_raw(self.fg)
    }
    pub fn bgcolor(&self) -> Color {
        Color::from_raw(self.bg)
    }
    pub fn inverse(&self) -> bool {
        self.attr & INVERSE != 0
    }
    pub fn underline(&self) -> bool {
        self.attr & UNDERLINE != 0
    }
    pub fn strike(&self) -> bool {
        self.attr & STRIKE != 0
    }
    pub fn bold(&self) -> bool {
        self.attr & BOLD != 0
    }
    pub fn wide_tail(&self) -> bool {
        self.attr & WIDE_TAIL != 0
    }
    /// The visible character, or `None` for a blank or the tail of a wide one.
    pub fn character(&self) -> Option<char> {
        if self.wide_tail() || self.ch == 0 || self.ch == u32::from(' ') || self.attr & HIDDEN != 0
        {
            None
        } else {
            char::from_u32(self.ch)
        }
    }
    fn is_blank(&self) -> bool {
        self.ch == 0 && self.bg == 0 && self.attr & !WRAPPED == 0
    }
    fn is_word(&self) -> bool {
        match char::from_u32(self.ch) {
            None | Some('\0' | ' ') => false,
            Some(c) if c.is_ascii() => c.is_ascii_alphanumeric() || "_-./~".contains(c),
            Some(_) => true,
        }
    }
    fn is_space(&self) -> bool {
        self.ch == 0 || self.ch == u32::from(' ')
    }
}

pub fn char_width(c: u32) -> i32 {
    if c < 0x300 {
        return 1;
    }
    let zero = [
        (0x300, 0x36F),
        (0x200B, 0x200F),
        (0x20D0, 0x20FF),
        (0xFE00, 0xFE0F),
        (0xFE20, 0xFE2F),
        (0x1AB0, 0x1AFF),
        (0x1DC0, 0x1DFF),
        (0x2060, 0x2060),
        (0xFEFF, 0xFEFF),
        (0xE0100, 0xE01EF),
    ];
    if zero.iter().any(|&(a, b)| (a..=b).contains(&c)) {
        return 0;
    }
    let wide = [
        (0x1100, 0x115F),
        (0x2E80, 0x303E),
        (0x3041, 0x33FF),
        (0x3400, 0x4DBF),
        (0x4E00, 0x9FFF),
        (0xA000, 0xA4CF),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFE30, 0xFE6F),
        (0xFF00, 0xFF60),
        (0xFFE0, 0xFFE6),
        (0x1F300, 0x1F64F),
        (0x1F900, 0x1F9FF),
        (0x20000, 0x3FFFD),
    ];
    if wide.iter().any(|&(a, b)| (a..=b).contains(&c)) {
        2
    } else {
        1
    }
}

const DEC_GRAPHICS: [u32; 32] = [
    0x00A0, 0x25C6, 0x2592, 0x2409, 0x240C, 0x240D, 0x240A, 0x00B0, 0x00B1, 0x2424, 0x240B, 0x2518,
    0x2510, 0x250C, 0x2514, 0x253C, 0x23BA, 0x23BB, 0x2500, 0x23BC, 0x23BD, 0x251C, 0x2524, 0x2534,
    0x252C, 0x2502, 0x2264, 0x2265, 0x03C0, 0x2260, 0x00A3, 0x00B7,
];

#[derive(Clone, Copy, Default)]
struct Saved {
    x: i32,
    y: i32,
    fg: u32,
    bg: u32,
    attr: u16,
    pending_wrap: bool,
    origin: bool,
    gl: usize,
    charset: [u8; 2],
}
impl Saved {
    fn reset() -> Self {
        Self {
            charset: [b'B'; 2],
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    Csi,
    String,
    StringEscape,
}

/// What a mouse event did, for [`Emulator::encode_mouse`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Press,
    Release,
    Motion,
    WheelUp,
    WheelDown,
}

type Row = Vec<Cell>;

pub struct Emulator {
    cols: i32,
    rows: i32,
    main: Vec<Row>,
    alt: Vec<Row>,
    using_alt: bool,
    cur_x: i32,
    cur_y: i32,
    pending_wrap: bool,
    cur_fg: u32,
    cur_bg: u32,
    cur_attr: u16,
    scroll_top: i32,
    scroll_bot: i32,
    saved_main: Saved,
    saved_alt: Saved,
    tabs: Vec<bool>,
    mode_wrap: bool,
    mode_origin: bool,
    mode_insert: bool,
    mode_newline: bool,
    cursor_visible: bool,
    app_cursor_keys: bool,
    app_keypad: bool,
    bracketed_paste: bool,
    focus_events: bool,
    mouse_mode: i32,
    mouse_encoding: i32,
    sync_output: bool,
    charset: [u8; 2],
    gl: usize,
    scrollback: VecDeque<Row>,
    sb_max: usize,
    sb_pushed: i64,
    state: State,
    params: [i32; MAX_PARAMS],
    param_colon: [bool; MAX_PARAMS],
    param_count: usize,
    param_seen: bool,
    inter: Vec<u8>,
    private_marker: u8,
    string_kind: u8,
    string: Vec<u8>,
    utf8_code: u32,
    utf8_left: u32,
    last_printed: u32,
    reply: Vec<u8>,
    title: String,
    generation: u64,
}

fn fix_row(row: &mut [Cell], blank: Cell) {
    let cols = row.len();
    for c in 0..cols {
        if row[c].wide_tail() {
            if c == 0 || row[c - 1].wide_tail() || char_width(row[c - 1].ch) != 2 {
                row[c] = blank
            }
        } else if char_width(row[c].ch) == 2 && (c + 1 >= cols || !row[c + 1].wide_tail()) {
            row[c] = blank
        }
    }
}
fn clear_range(row: &mut [Cell], first: i32, opl: i32, blank: Cell) {
    let (first, opl) = (first.max(0) as usize, (opl.max(0) as usize).min(row.len()));
    for cell in row.iter_mut().take(opl).skip(first) {
        *cell = blank
    }
    if first > 0 || opl < row.len() {
        fix_row(row, blank)
    }
}
fn blank_rows(cols: i32, rows: i32) -> Vec<Row> {
    vec![vec![Cell::default(); cols as usize]; rows as usize]
}

impl Emulator {
    pub fn new(rows: u16, cols: u16, scrollback: usize) -> Self {
        let (cols, rows) = (i32::from(cols.max(1)), i32::from(rows.max(1)));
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

    // ---- Input encoding.

    /// The bytes for a key, named as in bindings (`Return`, `A`, `Period`).
    /// `text` is what the key types without Control or Alt.
    pub fn encode_key(&self, key: &str, mods: u8, text: Option<&str>) -> Vec<u8> {
        encode_key(key, mods, text, self.app_cursor_keys)
    }
    pub fn paste_markers(&self) -> Option<(&'static [u8], &'static [u8])> {
        self.bracketed_paste
            .then_some((b"\x1b[200~".as_slice(), b"\x1b[201~".as_slice()))
    }
    /// The report of a mouse event at a cell, or nothing when the program
    /// did not ask for it. `button` is 0 to 2, or `None` for motion with no
    /// button down.
    pub fn encode_mouse(
        &self,
        kind: Mouse,
        button: Option<u8>,
        mods: u8,
        x: i32,
        y: i32,
    ) -> Vec<u8> {
        if self.mouse_mode == 0 {
            return vec![];
        }
        if kind == Mouse::Motion
            && (self.mouse_mode == 1000 || (self.mouse_mode == 1002 && button.is_none()))
        {
            return vec![];
        }
        let mut code: i32 = match kind {
            Mouse::WheelUp => 64,
            Mouse::WheelDown => 65,
            _ => button.map_or(3, |b| i32::from(b.min(2))),
        };
        let sgr = self.mouse_encoding == 1006;
        if kind == Mouse::Release && !sgr {
            code = 3
        }
        if mods & SHIFT != 0 {
            code += 4
        }
        if mods & ALT != 0 {
            code += 8
        }
        if mods & CONTROL != 0 {
            code += 16
        }
        if kind == Mouse::Motion {
            code += 32
        }
        let (x, y) = (x.max(0) + 1, y.max(0) + 1);
        if sgr {
            let end = if kind == Mouse::Release { 'm' } else { 'M' };
            return format!("\x1b[<{code};{x};{y}{end}").into_bytes();
        }
        if self.mouse_encoding == 1015 {
            return format!("\x1b[{};{x};{y}M", code + 32).into_bytes();
        }
        let mut out = b"\x1b[M".to_vec();
        out.push((code + 32) as u8);
        if self.mouse_encoding == 1005 {
            for v in [x, y] {
                let c = char::from_u32((v + 32) as u32).unwrap_or('\u{fffd}');
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes())
            }
            return out;
        }
        if x + 32 > 255 || y + 32 > 255 {
            return vec![];
        }
        out.extend([(x + 32) as u8, (y + 32) as u8]);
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

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let (cols, rows) = (i32::from(cols.max(1)), i32::from(rows.max(1)));
        if cols == self.cols && rows == self.rows {
            return;
        }
        let (old_cols, old_rows) = (self.cols, self.rows);
        let mut reflow_pending = false;
        let reflowed = cols != old_cols;
        if reflowed {
            let saved = self.using_alt;
            let (mut x, mut y, pending) = if saved {
                (
                    self.saved_main.x,
                    self.saved_main.y,
                    self.saved_main.pending_wrap,
                )
            } else {
                (self.cur_x, self.cur_y, self.pending_wrap)
            };
            let new_pending =
                self.reflow_main(old_cols, old_rows, cols, rows, &mut x, &mut y, pending);
            if saved {
                self.saved_main.x = x;
                self.saved_main.y = y;
                self.saved_main.pending_wrap = new_pending;
            } else {
                self.cur_x = x;
                self.cur_y = y;
                reflow_pending = new_pending;
            }
        } else if rows < old_rows {
            let mut y = if self.using_alt {
                self.saved_main.y
            } else {
                self.cur_y
            };
            while y >= rows {
                let line = self.main.remove(0);
                self.main.push(vec![Cell::default(); old_cols as usize]);
                self.sb_push(line);
                y -= 1
            }
            if self.using_alt {
                self.saved_main.y = y
            } else {
                self.cur_y = y
            }
        }
        if !reflowed {
            resize_screen(&mut self.main, cols, rows);
        }
        resize_screen(&mut self.alt, cols, rows);
        let tabs = (0..cols)
            .map(|i| self.tabs.get(i as usize).copied().unwrap_or(i % 8 == 0))
            .collect();
        self.tabs = tabs;
        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bot = rows - 1;
        self.cur_x = self.cur_x.clamp(0, cols - 1);
        self.cur_y = self.cur_y.clamp(0, rows - 1);
        self.pending_wrap = reflow_pending && self.mode_wrap;
        for s in [&mut self.saved_main, &mut self.saved_alt] {
            s.x = s.x.clamp(0, cols - 1);
            s.y = s.y.clamp(0, rows - 1);
        }
        self.generation += 1
    }

    // ---- Internals.

    fn screen(&self) -> &Vec<Row> {
        if self.using_alt {
            &self.alt
        } else {
            &self.main
        }
    }
    fn screen_mut(&mut self) -> &mut Vec<Row> {
        if self.using_alt {
            &mut self.alt
        } else {
            &mut self.main
        }
    }
    fn blank(&self) -> Cell {
        Cell {
            bg: self.cur_bg,
            ..Cell::default()
        }
    }
    fn reset_modes(&mut self) {
        self.mode_wrap = true;
        self.mode_origin = false;
        self.mode_insert = false;
        self.mode_newline = false;
        self.cursor_visible = true;
        self.app_cursor_keys = false;
        self.app_keypad = false;
        self.bracketed_paste = false;
        self.focus_events = false;
        self.mouse_mode = 0;
        self.mouse_encoding = 0;
        self.sync_output = false;
        self.charset = [b'B'; 2];
        self.gl = 0;
        self.cur_fg = 0;
        self.cur_bg = 0;
        self.cur_attr = 0;
        self.pending_wrap = false;
        self.scroll_top = 0;
        self.scroll_bot = self.rows - 1;
        self.saved_main = Saved::reset();
        self.saved_alt = Saved::reset();
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            *tab = i % 8 == 0
        }
    }
    fn sb_push(&mut self, line: Row) -> Option<Row> {
        self.sb_pushed += 1;
        if self.sb_max == 0 {
            return Some(line);
        }
        let recycled = if self.scrollback.len() == self.sb_max {
            self.scrollback.pop_front()
        } else {
            None
        };
        self.scrollback.push_back(line);
        recycled
    }
    fn scroll_up(&mut self, top: i32, bot: i32, n: i32, save: bool) {
        let n = n.min(bot - top + 1);
        let blank = self.blank();
        let cols = self.cols as usize;
        for _ in 0..n {
            let mut first = self.screen_mut().remove(top as usize);
            if save && !self.using_alt && top == 0 {
                first = self.sb_push(first).unwrap_or_default();
                first.resize(cols, blank);
            }
            clear_range(&mut first, 0, cols as i32, blank);
            self.screen_mut().insert(bot as usize, first);
        }
    }
    fn scroll_down(&mut self, top: i32, bot: i32, n: i32) {
        let n = n.min(bot - top + 1);
        let blank = self.blank();
        let cols = self.cols;
        for _ in 0..n {
            let rows = self.screen_mut();
            let mut last = rows.remove(bot as usize);
            clear_range(&mut last, 0, cols, blank);
            rows.insert(top as usize, last);
        }
    }
    fn index(&mut self) {
        if self.cur_y == self.scroll_bot {
            self.scroll_up(self.scroll_top, self.scroll_bot, 1, true)
        } else if self.cur_y < self.rows - 1 {
            self.cur_y += 1
        }
    }
    fn reverse_index(&mut self) {
        if self.cur_y == self.scroll_top {
            self.scroll_down(self.scroll_top, self.scroll_bot, 1)
        } else if self.cur_y > 0 {
            self.cur_y -= 1
        }
    }
    fn put(&mut self, mut c: u32) {
        if self.charset[self.gl] == b'0' && (0x5F..=0x7E).contains(&c) {
            c = DEC_GRAPHICS[(c - 0x5F) as usize]
        }
        let mut w = char_width(c);
        if w == 0 {
            return;
        }
        let cols = self.cols;
        if self.pending_wrap {
            self.pending_wrap = false;
            if self.mode_wrap {
                let y = self.cur_y as usize;
                self.screen_mut()[y][cols as usize - 1].attr |= WRAPPED;
                self.cur_x = 0;
                self.index()
            }
        }
        if w == 2 && cols < 2 {
            w = 1;
            c = 0xFFFD
        }
        if w == 2 && self.cur_x == cols - 1 {
            if self.mode_wrap {
                let blank = self.blank();
                let (x, y) = (self.cur_x as usize, self.cur_y as usize);
                let row = &mut self.screen_mut()[y];
                row[x] = blank;
                fix_row(row, blank);
                row[x].attr |= WRAPPED;
                self.cur_x = 0;
                self.index()
            } else {
                w = 1;
                c = 0xFFFD
            }
        }
        let blank = self.blank();
        let cell = Cell {
            ch: c,
            fg: self.cur_fg,
            bg: self.cur_bg,
            attr: self.cur_attr,
        };
        let insert = self.mode_insert;
        let (x, y) = (self.cur_x as usize, self.cur_y as usize);
        let wu = w as usize;
        let row = &mut self.screen_mut()[y];
        let cols = cols as usize;
        if insert {
            for i in (x + wu..cols).rev() {
                row[i] = row[i - wu]
            }
        }
        if row[x].wide_tail() && x > 0 {
            row[x - 1] = blank
        }
        if x + 1 < cols && row[x + 1].wide_tail() && w == 1 {
            row[x + 1] = blank
        }
        row[x] = cell;
        if w == 2 {
            let mut tail = cell;
            tail.ch = 0;
            tail.attr |= WIDE_TAIL;
            if x + 2 < cols && row[x + 2].wide_tail() {
                row[x + 2] = blank
            }
            row[x + 1] = tail
        }
        if insert {
            fix_row(row, blank)
        }
        self.cur_x += w;
        if self.cur_x >= self.cols {
            self.cur_x = self.cols - 1;
            self.pending_wrap = self.mode_wrap
        }
        self.last_printed = c
    }
    fn answer(&mut self, text: &str) {
        if self.reply.len() + text.len() <= REPLY_MAX {
            self.reply.extend_from_slice(text.as_bytes())
        }
    }
    fn move_to(&mut self, x: i32, y: i32) {
        self.cur_x = x.clamp(0, self.cols - 1);
        self.cur_y = y.clamp(0, self.rows - 1);
        self.pending_wrap = false
    }
    fn move_row(&mut self, mut y: i32) {
        if self.mode_origin {
            y = (y + self.scroll_top).clamp(self.scroll_top, self.scroll_bot)
        }
        self.cur_y = y.clamp(0, self.rows - 1);
        self.pending_wrap = false
    }
    fn save_cursor(&mut self) {
        let s = Saved {
            x: self.cur_x,
            y: self.cur_y,
            fg: self.cur_fg,
            bg: self.cur_bg,
            attr: self.cur_attr,
            pending_wrap: self.pending_wrap,
            origin: self.mode_origin,
            gl: self.gl,
            charset: self.charset,
        };
        if self.using_alt {
            self.saved_alt = s
        } else {
            self.saved_main = s
        }
    }
    fn restore_cursor(&mut self) {
        let s = if self.using_alt {
            self.saved_alt
        } else {
            self.saved_main
        };
        self.cur_x = s.x.clamp(0, self.cols - 1);
        self.cur_y = s.y.clamp(0, self.rows - 1);
        self.cur_fg = s.fg;
        self.cur_bg = s.bg;
        self.cur_attr = s.attr;
        self.pending_wrap = s.pending_wrap;
        self.mode_origin = s.origin;
        self.gl = s.gl;
        self.charset = s.charset
    }
    fn erase_display(&mut self, mode: i32) {
        let blank = self.blank();
        let (x, y, cols) = (self.cur_x, self.cur_y as usize, self.cols);
        let rows = self.screen_mut();
        match mode {
            0 => {
                clear_range(&mut rows[y], x, cols, blank);
                for row in &mut rows[y + 1..] {
                    clear_range(row, 0, cols, blank)
                }
            }
            1 => {
                for row in &mut rows[..y] {
                    clear_range(row, 0, cols, blank)
                }
                clear_range(&mut rows[y], 0, x + 1, blank)
            }
            2 => {
                for row in rows.iter_mut() {
                    clear_range(row, 0, cols, blank)
                }
            }
            3 => self.scrollback.clear(),
            _ => (),
        }
    }
    fn erase_line(&mut self, mode: i32) {
        let blank = self.blank();
        let (x, y, cols) = (self.cur_x, self.cur_y as usize, self.cols);
        let row = &mut self.screen_mut()[y];
        match mode {
            0 => clear_range(row, x, cols, blank),
            1 => clear_range(row, 0, x + 1, blank),
            2 => clear_range(row, 0, cols, blank),
            _ => (),
        }
    }
    fn set_alt(&mut self, on: bool, save_cursor: bool, clear: bool) {
        if on == self.using_alt {
            return;
        }
        if on {
            if save_cursor {
                self.save_cursor()
            }
            self.using_alt = true;
            if clear {
                self.alt = blank_rows(self.cols, self.rows)
            }
        } else {
            self.using_alt = false;
            if save_cursor {
                self.restore_cursor()
            }
        }
    }
    fn set_mode(&mut self, mode: i32, private: bool, on: bool) {
        if !private {
            match mode {
                4 => self.mode_insert = on,
                20 => self.mode_newline = on,
                _ => (),
            }
            return;
        }
        match mode {
            1 => self.app_cursor_keys = on,
            6 => {
                self.mode_origin = on;
                self.move_to(0, if on { self.scroll_top } else { 0 })
            }
            7 => self.mode_wrap = on,
            25 => self.cursor_visible = on,
            47 | 1047 => self.set_alt(on, false, true),
            1048 if on => self.save_cursor(),
            1048 => self.restore_cursor(),
            1049 => self.set_alt(on, true, true),
            2004 => self.bracketed_paste = on,
            1004 => self.focus_events = on,
            2026 => self.sync_output = on,
            1000 | 1002 | 1003 => {
                if on {
                    self.mouse_mode = mode
                } else if self.mouse_mode == mode {
                    self.mouse_mode = 0
                }
            }
            1005 | 1006 | 1015 => {
                if on {
                    self.mouse_encoding = mode
                } else if self.mouse_encoding == mode {
                    self.mouse_encoding = 0
                }
            }
            _ => (),
        }
    }
    fn mode_state(&self, mode: i32, private: bool) -> i32 {
        let on = |b: bool| if b { 1 } else { 2 };
        if !private {
            return match mode {
                4 => on(self.mode_insert),
                20 => on(self.mode_newline),
                _ => 0,
            };
        }
        match mode {
            1 => on(self.app_cursor_keys),
            6 => on(self.mode_origin),
            7 => on(self.mode_wrap),
            25 => on(self.cursor_visible),
            47 | 1047 | 1049 => on(self.using_alt),
            2004 => on(self.bracketed_paste),
            1004 => on(self.focus_events),
            2026 => on(self.sync_output),
            1000 | 1002 | 1003 => on(self.mouse_mode == mode),
            1005 | 1006 | 1015 => on(self.mouse_encoding == mode),
            _ => 0,
        }
    }
    fn sgr(&mut self) {
        if self.param_count == 0 {
            self.param_count = 1;
            self.params[0] = 0
        }
        let count = self.param_count;
        let mut i = 0;
        while i < count {
            let p = self.params[i];
            match p {
                0 => {
                    self.cur_fg = 0;
                    self.cur_bg = 0;
                    self.cur_attr = 0
                }
                1 => self.cur_attr |= BOLD,
                2 => self.cur_attr |= DIM,
                3 => self.cur_attr |= ITALIC,
                4 | 21 => self.cur_attr |= UNDERLINE,
                5 | 6 => self.cur_attr |= BLINK,
                7 => self.cur_attr |= INVERSE,
                8 => self.cur_attr |= HIDDEN,
                9 => self.cur_attr |= STRIKE,
                22 => self.cur_attr &= !(BOLD | DIM),
                23 => self.cur_attr &= !ITALIC,
                24 => self.cur_attr &= !UNDERLINE,
                25 => self.cur_attr &= !BLINK,
                27 => self.cur_attr &= !INVERSE,
                28 => self.cur_attr &= !HIDDEN,
                29 => self.cur_attr &= !STRIKE,
                39 => self.cur_fg = 0,
                49 => self.cur_bg = 0,
                38 | 48 => {
                    let colon = i + 1 < count && self.param_colon[i + 1];
                    let left = count - i - 1;
                    let mut color = None;
                    if left >= 2 && self.params[i + 1] == 5 {
                        color = Some(INDEX | self.params[i + 2].clamp(0, 255) as u32);
                        i += 2
                    } else if left >= 4 && self.params[i + 1] == 2 {
                        let mut at = i + 2;
                        if colon && left >= 5 {
                            at += 1
                        }
                        if at + 2 < count {
                            let c = |k: usize| self.params[k].clamp(0, 255) as u32;
                            color = Some(RGB | c(at) << 16 | c(at + 1) << 8 | c(at + 2));
                            i = at + 2
                        } else {
                            i = count
                        }
                    } else {
                        i = count
                    }
                    if let Some(color) = color {
                        if p == 38 {
                            self.cur_fg = color
                        } else {
                            self.cur_bg = color
                        }
                    }
                }
                30..=37 => self.cur_fg = INDEX | (p - 30) as u32,
                40..=47 => self.cur_bg = INDEX | (p - 40) as u32,
                90..=97 => self.cur_fg = INDEX | (p - 90 + 8) as u32,
                100..=107 => self.cur_bg = INDEX | (p - 100 + 8) as u32,
                _ => (),
            }
            i += 1
        }
    }
    fn param(&self, index: usize, default: i32) -> i32 {
        if index < self.param_count && self.params[index] > 0 {
            self.params[index]
        } else {
            default
        }
    }
    fn raw_param(&self) -> i32 {
        if self.param_count > 0 {
            self.params[0]
        } else {
            0
        }
    }
    fn tab_forward(&mut self) {
        let mut x = self.cur_x + 1;
        while x < self.cols - 1 && !self.tabs[x as usize] {
            x += 1
        }
        self.cur_x = x.min(self.cols - 1)
    }
    fn csi(&mut self, final_byte: u8) {
        let n = self.param(0, 1);
        let private = self.private_marker == b'?';
        if let Some(&inter) = self.inter.first() {
            if inter == b'$' && final_byte == b'p' {
                let mode = self.raw_param();
                let state = self.mode_state(mode, private);
                let mark = if private { "?" } else { "" };
                self.answer(&format!("\x1b[{mark}{mode};{state}$y"))
            }
            return;
        }
        if matches!(self.private_marker, b'>' | b'=' | b'<') {
            if final_byte == b'c' && self.private_marker == b'>' {
                self.answer("\x1b[>0;0;0c")
            }
            return;
        }
        let (cols, rows) = (self.cols, self.rows);
        let blank = self.blank();
        let (x, y) = (self.cur_x, self.cur_y);
        let (top, bot) = (self.scroll_top, self.scroll_bot);
        let up_limit = if y >= top { top } else { 0 };
        let down_limit = if y <= bot { bot } else { rows - 1 };
        match final_byte {
            b'@' => {
                let n = n.min(cols - x) as usize;
                let xu = x as usize;
                let row = &mut self.screen_mut()[y as usize];
                for i in (xu + n..cols as usize).rev() {
                    row[i] = row[i - n]
                }
                clear_range(row, x, x + n as i32, blank);
                fix_row(row, blank);
                self.pending_wrap = false
            }
            b'A' => self.move_to(x, (y - n).max(up_limit)),
            b'B' => self.move_to(x, (y + n).min(down_limit)),
            b'C' | b'a' => self.move_to(x + n, y),
            b'D' => self.move_to(x - n, y),
            b'E' => self.move_to(0, (y + n).min(down_limit)),
            b'F' => self.move_to(0, (y - n).max(up_limit)),
            b'G' | b'`' => self.move_to(n - 1, y),
            b'H' | b'f' => {
                self.move_row(self.param(0, 1) - 1);
                self.cur_x = (self.param(1, 1) - 1).clamp(0, cols - 1)
            }
            b'I' => {
                for _ in 0..n {
                    self.tab_forward()
                }
                self.pending_wrap = false
            }
            b'Z' => {
                for _ in 0..n {
                    let mut x = self.cur_x - 1;
                    while x > 0 && !self.tabs[x as usize] {
                        x -= 1
                    }
                    self.cur_x = x.max(0)
                }
                self.pending_wrap = false
            }
            b'J' => self.erase_display(self.raw_param()),
            b'K' => self.erase_line(self.raw_param()),
            b'L' if (top..=bot).contains(&y) => {
                self.scroll_down(y, bot, n);
                self.cur_x = 0;
                self.pending_wrap = false
            }
            b'M' if (top..=bot).contains(&y) => {
                self.scroll_up(y, bot, n, false);
                self.cur_x = 0;
                self.pending_wrap = false
            }
            b'P' => {
                let n = n.min(cols - x) as usize;
                let row = &mut self.screen_mut()[y as usize];
                for i in x as usize..cols as usize - n {
                    row[i] = row[i + n]
                }
                clear_range(row, cols - n as i32, cols, blank);
                fix_row(row, blank);
                self.pending_wrap = false
            }
            b'S' => self.scroll_up(top, bot, n, true),
            b'T' => self.scroll_down(top, bot, n),
            b'X' => {
                let n = n.min(cols - x);
                clear_range(&mut self.screen_mut()[y as usize], x, x + n, blank)
            }
            b'b' if self.last_printed != 0 => {
                for _ in 0..n.min(65536) {
                    self.put(self.last_printed)
                }
            }
            b'c' if self.private_marker == 0 && self.raw_param() == 0 => self.answer("\x1b[?62;c"),
            b'd' => self.move_row(n - 1),
            b'e' => self.move_to(x, y + n),
            b'g' => match self.raw_param() {
                0 => self.tabs[x as usize] = false,
                3 => self.tabs.fill(false),
                _ => (),
            },
            b'h' | b'l' => {
                for i in 0..self.param_count.max(1) {
                    self.set_mode(self.params[i], private, final_byte == b'h')
                }
            }
            b'm' => self.sgr(),
            b'n' => match self.raw_param() {
                5 => self.answer("\x1b[0n"),
                6 => {
                    let row = if self.mode_origin { y - top + 1 } else { y + 1 };
                    let mark = if private { "?" } else { "" };
                    self.answer(&format!("\x1b[{mark}{row};{}R", x + 1))
                }
                _ => (),
            },
            b'r' => {
                let t = (self.param(0, 1) - 1).clamp(0, rows - 1);
                let b = (self.param(1, rows) - 1).clamp(0, rows - 1);
                if t < b {
                    self.scroll_top = t;
                    self.scroll_bot = b;
                    self.move_to(0, if self.mode_origin { t } else { 0 })
                }
            }
            b's' => self.save_cursor(),
            b'u' => self.restore_cursor(),
            _ => (),
        }
    }
    fn osc(&mut self) {
        let s = &self.string;
        let mut code = 0;
        let mut at = 0;
        while at < s.len() && s[at].is_ascii_digit() {
            code = code * 10 + i32::from(s[at] - b'0');
            if code > 2 {
                return;
            }
            at += 1
        }
        if s.get(at) != Some(&b';') {
            return;
        }
        if code == 0 || code == 2 {
            let title: Vec<u8> = s[at + 1..]
                .iter()
                .copied()
                .filter(|&c| c >= 0x20 && c != 0x7F)
                .take(TITLE_MAX - 1)
                .collect();
            // The C++ title is bytes; keep valid UTF-8 and replace the rest.
            self.title = String::from_utf8_lossy(&title).into_owned()
        }
    }
    fn esc(&mut self, c: u8) {
        if let Some(&inter) = self.inter.first() {
            if inter == b'(' || inter == b')' {
                self.charset[usize::from(inter == b')')] = if c == b'0' { b'0' } else { b'B' }
            } else if inter == b'#' && c == b'8' {
                let e = Cell {
                    ch: u32::from('E'),
                    ..Cell::default()
                };
                for row in self.screen_mut() {
                    row.fill(e)
                }
                self.move_to(0, 0)
            }
            return;
        }
        match c {
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'D' => self.index(),
            b'E' => {
                self.cur_x = 0;
                self.pending_wrap = false;
                self.index()
            }
            b'M' => self.reverse_index(),
            b'H' => self.tabs[self.cur_x as usize] = true,
            b'=' => self.app_keypad = true,
            b'>' => self.app_keypad = false,
            b'Z' => self.answer("\x1b[?62;c"),
            b'c' => {
                self.set_alt(false, false, false);
                self.cur_bg = 0;
                self.reset_modes();
                self.move_to(0, 0);
                self.main = blank_rows(self.cols, self.rows);
                self.alt = blank_rows(self.cols, self.rows)
            }
            _ => (),
        }
    }
    fn control(&mut self, c: u8) {
        match c {
            0x08 => {
                if self.cur_x > 0 {
                    self.cur_x -= 1
                }
                self.pending_wrap = false
            }
            0x09 => {
                self.tab_forward();
                self.pending_wrap = false
            }
            0x0A..=0x0C => {
                self.index();
                if self.mode_newline {
                    self.cur_x = 0
                }
                self.pending_wrap = false
            }
            0x0D => {
                self.cur_x = 0;
                self.pending_wrap = false
            }
            0x0E => self.gl = 1,
            0x0F => self.gl = 0,
            _ => (),
        }
    }
    fn start_sequence(&mut self) {
        self.param_count = 0;
        self.param_seen = false;
        self.inter.clear();
        self.private_marker = 0;
        self.params = [0; MAX_PARAMS];
        self.param_colon = [false; MAX_PARAMS];
    }
    fn push_inter(&mut self, c: u8) {
        if self.inter.len() < 4 {
            self.inter.push(c)
        }
    }
    fn byte(&mut self, c: u8) {
        match self.state {
            State::Ground => {
                if self.utf8_left > 0 {
                    if c & 0xC0 == 0x80 {
                        self.utf8_code = self.utf8_code << 6 | u32::from(c & 0x3F);
                        self.utf8_left -= 1;
                        if self.utf8_left == 0 {
                            let code = self.utf8_code;
                            let code = if code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
                                0xFFFD
                            } else {
                                code
                            };
                            self.put(code)
                        }
                        return;
                    }
                    self.utf8_left = 0;
                    self.put(0xFFFD)
                }
                match c {
                    0x1B => {
                        self.state = State::Escape;
                        self.start_sequence()
                    }
                    0..0x20 => self.control(c),
                    0x20..0x7F => self.put(u32::from(c)),
                    0x7F => (),
                    0xC2..=0xDF => {
                        self.utf8_code = u32::from(c & 0x1F);
                        self.utf8_left = 1
                    }
                    0xE0..=0xEF => {
                        self.utf8_code = u32::from(c & 0x0F);
                        self.utf8_left = 2
                    }
                    0xF0..=0xF4 => {
                        self.utf8_code = u32::from(c & 0x07);
                        self.utf8_left = 3
                    }
                    _ => self.put(0xFFFD),
                }
            }
            State::Escape | State::EscapeIntermediate => match c {
                0x1B => {
                    self.start_sequence();
                    self.state = State::Escape
                }
                0x18 | 0x1A => self.state = State::Ground,
                0..0x20 => self.control(c),
                0x20..=0x2F => {
                    self.push_inter(c);
                    self.state = State::EscapeIntermediate
                }
                b'[' if self.state == State::Escape => self.state = State::Csi,
                b']' | b'P' | b'X' | b'^' | b'_' if self.state == State::Escape => {
                    self.string_kind = c;
                    self.string.clear();
                    self.state = State::String
                }
                _ => {
                    self.esc(c);
                    self.state = State::Ground
                }
            },
            State::Csi => match c {
                0x1B => {
                    self.start_sequence();
                    self.state = State::Escape
                }
                0x18 | 0x1A => self.state = State::Ground,
                0..0x20 => self.control(c),
                b'0'..=b'9' => {
                    if self.inter.is_empty() {
                        self.param_seen = true;
                        if self.param_count < MAX_PARAMS {
                            let p = &mut self.params[self.param_count];
                            if *p < 100000 {
                                *p = *p * 10 + i32::from(c - b'0')
                            }
                        }
                    }
                }
                b';' | b':' => {
                    if self.inter.is_empty() && self.param_count < MAX_PARAMS {
                        self.param_count += 1;
                        if self.param_count < MAX_PARAMS {
                            self.param_colon[self.param_count] = c == b':'
                        }
                        self.param_seen = false
                    }
                }
                b'<'..=b'?' => {
                    if !self.param_seen && self.param_count == 0 && self.private_marker == 0 {
                        self.private_marker = c
                    }
                }
                0x20..=0x2F => self.push_inter(c),
                0x40..=0x7E => {
                    if (self.param_seen || self.param_count > 0) && self.param_count < MAX_PARAMS {
                        self.param_count += 1
                    }
                    self.csi(c);
                    self.state = State::Ground
                }
                _ => self.state = State::Ground,
            },
            State::String => match c {
                0x07 => {
                    if self.string_kind == b']' {
                        self.osc()
                    }
                    self.state = State::Ground
                }
                0x1B => self.state = State::StringEscape,
                0x18 | 0x1A => self.state = State::Ground,
                _ => {
                    if self.string.len() < STRING_MAX - 1 {
                        self.string.push(c)
                    }
                }
            },
            State::StringEscape => {
                if c == b'\\' {
                    if self.string_kind == b']' {
                        self.osc()
                    }
                    self.state = State::Ground
                } else {
                    self.state = State::Escape;
                    self.start_sequence();
                    self.byte(c)
                }
            }
        }
    }

    /// Lay the main screen and its scrollback out again at a new width,
    /// joining the lines the program wrapped. Returns the new pending wrap.
    #[allow(clippy::too_many_arguments)]
    fn reflow_main(
        &mut self,
        old_cols: i32,
        old_rows: i32,
        cols: i32,
        rows: i32,
        cx: &mut i32,
        cy: &mut i32,
        pending_wrap: bool,
    ) -> bool {
        let sb_count = self.scrollback.len();
        let mut last = *cy as usize;
        for r in (last + 1..old_rows as usize).rev() {
            if !self.main[r].iter().all(Cell::is_blank) {
                last = r;
                break;
            }
        }
        let sources: Vec<Row> = self
            .scrollback
            .drain(..)
            .chain(self.main.drain(..last + 1))
            .collect();
        let src_count = sources.len();
        let cursor_src = sb_count + *cy as usize;
        let cursor_col = (*cx + i32::from(pending_wrap)) as usize;
        let cols_u = cols as usize;
        let mut new_pending = false;
        let mut out: Vec<Row> = vec![];
        let (mut out_row, mut out_col) = (0usize, 0i32);
        let mut i = 0;
        while i < src_count {
            let mut line: Vec<Cell> = vec![];
            let mut cursor_off: Option<usize> = None;
            loop {
                let cells = &sources[i];
                let width = cells.len();
                let wrapped =
                    i + 1 < src_count && width > 0 && cells[width - 1].attr & WRAPPED != 0;
                let mut take = width;
                if wrapped {
                    if cells[width - 1].ch == 0 && !cells[width - 1].wide_tail() {
                        take = width - 1
                    }
                } else {
                    while take > 0 && cells[take - 1].is_blank() {
                        take -= 1
                    }
                }
                if i == cursor_src {
                    cursor_off = Some(line.len() + cursor_col)
                }
                line.extend(cells[..take].iter().map(|c| Cell {
                    attr: c.attr & !WRAPPED,
                    ..*c
                }));
                if i == cursor_src && cursor_col > take {
                    line.resize(line.len() + cursor_col - take, Cell::default())
                }
                i += 1;
                if !wrapped {
                    break;
                }
            }
            let len = line.len();
            let cursor_after = cursor_off.is_some_and(|off| off >= len);
            out.push(vec![Cell::default(); cols_u]);
            let mut x = 0usize;
            for k in 0..len {
                let mut cell = line[k];
                if cell.wide_tail() {
                    continue;
                }
                let mut wide = k + 1 < len && line[k + 1].wide_tail() && char_width(cell.ch) == 2;
                if wide && cols < 2 {
                    wide = false;
                    cell.ch = 0xFFFD
                }
                let w = if wide { 2 } else { 1 };
                if x + w > cols_u {
                    out.last_mut().unwrap()[cols_u - 1].attr |= WRAPPED;
                    out.push(vec![Cell::default(); cols_u]);
                    x = 0
                }
                if Some(k) == cursor_off {
                    out_row = out.len() - 1;
                    out_col = x as i32
                }
                let row = out.last_mut().unwrap();
                row[x] = cell;
                if wide {
                    row[x + 1] = line[k + 1]
                }
                x += w
            }
            if cursor_after {
                out_row = out.len() - 1;
                out_col = x as i32;
                if x >= cols_u {
                    out_col = cols - 1;
                    new_pending = true
                }
            }
        }
        if out.is_empty() {
            out.push(vec![Cell::default(); cols_u])
        }
        let mut top = out.len().saturating_sub(rows as usize);
        if out_row < top {
            top = out_row
        }
        let keep_from = top.saturating_sub(self.sb_max);
        let mut out = out.into_iter();
        let kept: Vec<Row> = out.by_ref().take(top).skip(keep_from).collect();
        self.sb_pushed += kept.len() as i64 - sb_count as i64;
        self.scrollback = kept.into();
        self.main = out.take(rows as usize).collect();
        self.main
            .resize(rows as usize, vec![Cell::default(); cols_u]);
        *cy = (out_row - top) as i32;
        *cx = out_col;
        let _ = old_cols;
        new_pending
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

fn resize_screen(screen: &mut Vec<Row>, cols: i32, rows: i32) {
    let cols = cols as usize;
    for row in screen.iter_mut() {
        let old = row.len();
        if cols < old && cols > 0 && row[cols].wide_tail() {
            row[cols - 1] = Cell::default()
        }
        row.resize(cols, Cell::default())
    }
    screen.resize(rows as usize, vec![Cell::default(); cols])
}

/// The text of a line. `keep_all` keeps trailing blanks, for a line that
/// wraps into the next one.
pub fn line_text(cells: &[Cell], keep_all: bool) -> String {
    let last = if keep_all {
        let mut last = cells.len();
        if let Some(c) = cells.last()
            && c.ch == 0
            && !c.wide_tail()
            && c.attr & WRAPPED != 0
        {
            last -= 1
        }
        last
    } else {
        cells
            .iter()
            .rposition(|c| (c.ch != 0 && c.ch != u32::from(' ')) || c.wide_tail())
            .map_or(0, |i| i + 1)
    };
    cells[..last]
        .iter()
        .filter(|c| !c.wide_tail())
        .map(|c| {
            if c.ch == 0 {
                ' '
            } else {
                char::from_u32(c.ch).unwrap_or('\u{fffd}')
            }
        })
        .collect()
}

/// The word, run of blanks or run of punctuation around `col`.
pub fn word_range(cells: &[Cell], col: usize) -> (usize, usize) {
    let col = col.min(cells.len().saturating_sub(1));
    let word = cells[col].is_word();
    let blank = cells[col].is_space();
    let same = |c: &Cell| {
        c.wide_tail()
            || if word {
                c.is_word()
            } else if blank {
                c.is_space()
            } else {
                !c.is_word() && !c.is_space()
            }
    };
    let mut a = col;
    while a > 0 && same(&cells[a - 1]) {
        a -= 1
    }
    let mut b = col;
    while b + 1 < cells.len() && same(&cells[b + 1]) {
        b += 1
    }
    (a, b)
}

fn encode_key(key: &str, mods: u8, text: Option<&str>, application: bool) -> Vec<u8> {
    let (shift, alt, ctrl) = (mods & SHIFT != 0, mods & ALT != 0, mods & CONTROL != 0);
    let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let letter = match key {
        "Up" => Some('A'),
        "Down" => Some('B'),
        "Right" => Some('C'),
        "Left" => Some('D'),
        "End" => Some('F'),
        "Home" => Some('H'),
        _ => None,
    };
    if let Some(letter) = letter {
        return if m > 1 {
            format!("\x1b[1;{m}{letter}")
        } else if application {
            format!("\x1bO{letter}")
        } else {
            format!("\x1b[{letter}")
        }
        .into_bytes();
    }
    let tilde = match key {
        "Insert" => 2,
        "Delete" => 3,
        "PageUp" => 5,
        "PageDown" => 6,
        "F5" => 15,
        "F6" => 17,
        "F7" => 18,
        "F8" => 19,
        "F9" => 20,
        "F10" => 21,
        "F11" => 23,
        "F12" => 24,
        "F13" => 25,
        "F14" => 26,
        "F15" => 28,
        "F16" => 29,
        "F17" => 31,
        "F18" => 32,
        "F19" => 33,
        "F20" => 34,
        _ => 0,
    };
    if tilde != 0 {
        return if m > 1 {
            format!("\x1b[{tilde};{m}~")
        } else {
            format!("\x1b[{tilde}~")
        }
        .into_bytes();
    }
    if let Some(f) = ["F1", "F2", "F3", "F4"].iter().position(|&k| k == key) {
        let f = char::from(b'P' + f as u8);
        return if m > 1 {
            format!("\x1b[1;{m}{f}")
        } else {
            format!("\x1bO{f}")
        }
        .into_bytes();
    }
    let base = match key {
        "Return" => Some(b'\r'),
        "Escape" => Some(0x1B),
        "Backspace" => Some(if ctrl { 0x08 } else { 0x7F }),
        "Tab" if shift && !alt && !ctrl => return b"\x1b[Z".to_vec(),
        "Tab" => Some(b'\t'),
        _ => None,
    };
    let alt_prefix = |byte: u8| if alt { vec![0x1B, byte] } else { vec![byte] };
    if let Some(base) = base {
        return alt_prefix(base);
    }
    let ch = match key {
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase() => {
            let lower = key.as_bytes()[0].to_ascii_lowercase();
            Some(if shift {
                lower.to_ascii_uppercase()
            } else {
                lower
            })
        }
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => Some(key.as_bytes()[0]),
        "Space" => Some(b' '),
        "Tick" => Some(b'`'),
        "Minus" => Some(b'-'),
        "Equal" => Some(b'='),
        "LeftBracket" => Some(b'['),
        "RightBracket" => Some(b']'),
        "Semicolon" => Some(b';'),
        "Quote" => Some(b'\''),
        "Comma" => Some(b','),
        "Period" => Some(b'.'),
        "ForwardSlash" => Some(b'/'),
        "BackwardSlash" => Some(b'\\'),
        _ => None,
    };
    let Some(ch) = ch.filter(|_| ctrl || alt) else {
        return text.map(|t| t.as_bytes().to_vec()).unwrap_or_default();
    };
    if !ctrl {
        // Alt with the character the key types, so shifted symbols work.
        let typed = text.filter(|t| !t.is_empty()).map(str::as_bytes);
        let mut out = vec![0x1B];
        out.extend_from_slice(typed.unwrap_or(&[ch]));
        return out;
    }
    let control = match ch {
        b'a'..=b'z' => ch - b'a' + 1,
        b'A'..=b'Z' => ch - b'A' + 1,
        b' ' | b'2' => 0,
        b'[' | b'3' => 0x1B,
        b'\\' | b'4' => 0x1C,
        b']' | b'5' => 0x1D,
        b'6' => 0x1E,
        b'/' | b'-' | b'7' => 0x1F,
        b'8' => 0x7F,
        _ => return vec![],
    };
    alt_prefix(control)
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
