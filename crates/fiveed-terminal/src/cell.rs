//! Cell, color and character-width primitives for the terminal screen.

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

pub(crate) const INDEX: u32 = 0x0100_0000;
pub(crate) const RGB: u32 = 0x0200_0000;

pub(crate) type Row = Vec<Cell>;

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
    pub(crate) fg: u32,
    pub(crate) bg: u32,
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
    pub(crate) fn is_blank(&self) -> bool {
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

pub(crate) fn char_width(c: u32) -> i32 {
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

/// Clear a wide-character partner when an overwrite starts or ends on half of
/// it, so no orphaned half survives outside the overwritten range.
pub(crate) fn clear_wide_edges(row: &mut [Cell], start: usize, end: usize, blank: Cell) {
    if start > 0 && row[start].wide_tail() {
        row[start - 1] = blank;
    }
    if end < row.len() && row[end].wide_tail() {
        row[end] = blank;
    }
}

pub(crate) fn fix_row(row: &mut [Cell], blank: Cell) {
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
pub(crate) fn clear_range(row: &mut [Cell], first: i32, opl: i32, blank: Cell) {
    let (first, opl) = (first.max(0) as usize, (opl.max(0) as usize).min(row.len()));
    for cell in row.iter_mut().take(opl).skip(first) {
        *cell = blank
    }
    if first > 0 || opl < row.len() {
        fix_row(row, blank)
    }
}
pub(crate) fn blank_rows(cols: i32, rows: i32) -> Vec<Row> {
    vec![vec![Cell::default(); cols as usize]; rows as usize]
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
    if cells.is_empty() {
        return (0, 0);
    }
    let col = col.min(cells.len() - 1);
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
