//! Mouse text selection over the screen and its scrollback, by line id.
use crate::{Cell, Emulator, word_range};
use std::time::{Duration, Instant};

/// Clicks closer together than this, on the same line, make a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// A line id and a column.
pub type Pos = (i64, usize);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Mode {
    #[default]
    Char,
    Word,
    Line,
}

#[derive(Default)]
pub struct Selection {
    active: bool,
    dragging: bool,
    /// The alternate screen was showing when it was made.
    alt: bool,
    mode: Mode,
    a: Pos,
    b: Pos,
    /// The word or line a double or triple click chose: id, first, last.
    anchor: (i64, usize, usize),
    click: Option<(Instant, i64, usize)>,
    count: u8,
}

impl Selection {
    pub fn dragging(&self) -> bool {
        self.dragging
    }
    pub fn clear(&mut self) {
        self.active = false;
        self.dragging = false
    }
    /// A press at a cell of the picture `offset` lines back. Clicks that
    /// follow quickly on the same line cycle character, word and line.
    pub fn start(&mut self, emu: &Emulator, offset: usize, row: usize, col: usize, now: Instant) {
        let id = emu.line_id(row, offset);
        let again = self.click.is_some_and(|(at, line, at_col)| {
            now.duration_since(at) < DOUBLE_CLICK && line == id && at_col.abs_diff(col) <= 1
        });
        self.count = if again { self.count % 3 + 1 } else { 1 };
        self.click = Some((now, id, col));
        self.active = true;
        self.dragging = true;
        self.alt = emu.alternate_screen();
        self.mode = Mode::Char;
        self.a = (id, col);
        self.b = self.a;
        self.anchor = (id, col, col);
        let Some(cells) = emu.line_by_id(id).filter(|c| !c.is_empty()) else {
            return;
        };
        if self.count == 2 {
            self.mode = Mode::Word;
            let (first, last) = word_range(cells, col);
            self.anchor = (id, first, last)
        } else if self.count == 3 {
            self.mode = Mode::Line;
            self.anchor = (id, 0, cells.len() - 1)
        }
        self.a.1 = self.anchor.1;
        self.b.1 = self.anchor.2
    }
    /// The pointer moved to a cell while the button is down.
    pub fn extend(&mut self, emu: &Emulator, offset: usize, row: usize, col: usize) {
        let id = emu.line_id(row, offset);
        let cells = emu.line_by_id(id).filter(|c| !c.is_empty());
        let Some(cells) = cells.filter(|_| self.mode != Mode::Char) else {
            self.b = (id, col);
            return;
        };
        let (anchor, first, last) = self.anchor;
        let before = id < anchor || (id == anchor && col < first);
        if self.mode == Mode::Word {
            let (from, to) = word_range(cells, col);
            self.a = (anchor, if before { last } else { first });
            self.b = (id, if before { from } else { to })
        } else if before {
            self.a = (anchor, last);
            self.b = (id, 0)
        } else {
            self.a = (anchor, 0);
            self.b = (id, cells.len() - 1)
        }
    }
    /// The button went up. A click without a drag selects nothing.
    pub fn finish(&mut self) {
        if self.dragging {
            self.dragging = false;
            if self.mode == Mode::Char && self.a == self.b {
                self.active = false
            }
        }
    }
    /// The first and last selected cell, unless it belongs to the other
    /// screen than `alt`.
    pub fn ends(&self, alt: bool) -> Option<(Pos, Pos)> {
        (self.active && self.alt == alt).then(|| {
            if self.a <= self.b {
                (self.a, self.b)
            } else {
                (self.b, self.a)
            }
        })
    }
    pub fn text(&self, emu: &Emulator) -> Option<String> {
        let (a, b) = self.ends(emu.alternate_screen())?;
        Some(emu.select_text(a, b))
    }
}

/// The selected columns of the line `id`, widened over wide characters.
pub fn selection_span(ends: (Pos, Pos), id: i64, cells: &[Cell]) -> Option<(usize, usize)> {
    let ((lo, lo_col), (hi, hi_col)) = ends;
    let width = cells.len();
    if width == 0 || id < lo || id > hi {
        return None;
    }
    let mut first = if id == lo { lo_col } else { 0 }.min(width - 1);
    let mut last = if id == hi { hi_col } else { width - 1 }.min(width - 1);
    widen(cells, &mut first, &mut last);
    (first <= last).then_some((first, last))
}

/// Pull a selection span out by one cell when either edge lands on the tail
/// of a wide character, so both halves of the character are selected.
pub(crate) fn widen(cells: &[Cell], first: &mut usize, last: &mut usize) {
    if *first > 0 && cells[*first].wide_tail() {
        *first -= 1
    }
    if *last + 1 < cells.len() && cells[*last + 1].wide_tail() {
        *last += 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Emulator {
        let mut e = Emulator::new(4, 20, 50);
        e.process(b"alpha beta gamma\r\nsecond line\r\nthird\r\n\xe4\xb8\xadx tail");
        e
    }
    fn text(s: &Selection, e: &Emulator) -> String {
        s.text(e).unwrap_or_default()
    }

    #[test]
    fn drag_selects_characters_in_either_direction() {
        let e = screen();
        let t = Instant::now();
        let mut s = Selection::default();
        s.start(&e, 0, 0, 6, t);
        assert!(s.dragging());
        s.extend(&e, 0, 1, 2);
        s.finish();
        assert_eq!(text(&s, &e), "beta gamma\nsec");
        s.start(&e, 0, 1, 2, t + Duration::from_secs(5));
        s.extend(&e, 0, 0, 6);
        assert_eq!(text(&s, &e), "beta gamma\nsec");
    }

    #[test]
    fn a_click_without_a_drag_clears() {
        let e = screen();
        let mut s = Selection::default();
        s.start(&e, 0, 0, 3, Instant::now());
        s.finish();
        assert!(s.text(&e).is_none() && !s.dragging());
    }

    #[test]
    fn clicks_cycle_character_word_and_line() {
        let e = screen();
        let t = Instant::now();
        let mut s = Selection::default();
        s.start(&e, 0, 0, 7, t);
        s.finish();
        s.start(&e, 0, 0, 8, t + Duration::from_millis(100));
        assert_eq!(text(&s, &e), "beta");
        s.finish();
        // One column away still counts; the third click takes the line.
        s.start(&e, 0, 0, 7, t + Duration::from_millis(200));
        s.finish();
        assert_eq!(text(&s, &e), "alpha beta gamma");
        s.start(&e, 0, 0, 7, t + Duration::from_millis(300));
        // The fourth click starts over with a plain click.
        s.finish();
        assert!(s.text(&e).is_none());
        // Too slow, another line or too far away restarts at one.
        s.start(&e, 0, 0, 7, t + Duration::from_millis(900));
        s.finish();
        assert!(s.text(&e).is_none());
        s.start(&e, 0, 1, 7, t + Duration::from_millis(1000));
        s.start(&e, 0, 1, 12, t + Duration::from_millis(1100));
        s.finish();
        assert!(s.text(&e).is_none());
    }

    #[test]
    fn dragging_after_a_double_click_goes_by_word() {
        let e = screen();
        let t = Instant::now();
        let mut s = Selection::default();
        s.start(&e, 0, 0, 7, t);
        s.finish();
        s.start(&e, 0, 0, 7, t + Duration::from_millis(50));
        s.extend(&e, 0, 0, 13);
        assert_eq!(text(&s, &e), "beta gamma");
        s.extend(&e, 0, 0, 2);
        assert_eq!(text(&s, &e), "alpha beta");
        s.extend(&e, 0, 1, 1);
        assert_eq!(text(&s, &e), "beta gamma\nsecond");
    }

    #[test]
    fn dragging_after_a_triple_click_goes_by_line() {
        let e = screen();
        let t = Instant::now();
        let mut s = Selection::default();
        for i in 0..3 {
            s.start(&e, 0, 1, 2, t + Duration::from_millis(i * 50));
            s.finish();
        }
        assert_eq!(text(&s, &e), "second line");
        s.extend(&e, 0, 2, 0);
        assert_eq!(text(&s, &e), "second line\nthird");
        s.extend(&e, 0, 0, 19);
        assert_eq!(text(&s, &e), "alpha beta gamma\nsecond line");
    }

    #[test]
    fn it_follows_lines_into_scrollback_and_drops_on_the_other_screen() {
        let mut e = screen();
        let mut s = Selection::default();
        s.start(&e, 0, 1, 0, Instant::now());
        s.extend(&e, 0, 1, 5);
        s.finish();
        assert_eq!(text(&s, &e), "second");
        e.process(b"\r\nmore\r\nmore");
        assert!(e.scrollback_count() > 0);
        assert_eq!(text(&s, &e), "second");
        e.process(b"\x1b[?1049h");
        assert!(s.text(&e).is_none());
        e.process(b"\x1b[?1049l");
        assert_eq!(text(&s, &e), "second");
    }

    #[test]
    fn spans_cover_wide_characters() {
        let e = screen();
        let cells = e.line_by_id(3).unwrap();
        let ends = ((3, 1), (3, 1));
        assert_eq!(selection_span(ends, 3, cells), Some((0, 1)));
        assert_eq!(selection_span(((2, 4), (4, 2)), 3, cells), Some((0, 19)));
        assert_eq!(selection_span(((2, 4), (4, 2)), 5, cells), None);
        assert_eq!(selection_span(((3, 5), (3, 2)), 3, cells), None);
    }
}
