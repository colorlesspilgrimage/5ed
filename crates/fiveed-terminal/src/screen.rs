//! Screen rows, scrolling, erasing, cursor movement, resize and reflow.

use crate::cell::{Cell, Row, WIDE_TAIL, WRAPPED, char_width, clear_range, fix_row};
use crate::emulator::{Emulator, MAX_COLS, MAX_ROWS};
use std::collections::VecDeque;

const DEC_GRAPHICS: [u32; 32] = [
    0x00A0, 0x25C6, 0x2592, 0x2409, 0x240C, 0x240D, 0x240A, 0x00B0, 0x00B1, 0x2424, 0x240B, 0x2518,
    0x2510, 0x250C, 0x2514, 0x253C, 0x23BA, 0x23BB, 0x2500, 0x23BC, 0x23BD, 0x251C, 0x2524, 0x2534,
    0x252C, 0x2502, 0x2264, 0x2265, 0x03C0, 0x2260, 0x00A3, 0x00B7,
];

#[derive(Clone, Copy, Default)]
pub(crate) struct Saved {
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
    pub(crate) fn reset() -> Self {
        Self {
            charset: [b'B'; 2],
            ..Self::default()
        }
    }
}

impl Emulator {
    pub(crate) fn screen(&self) -> &Vec<Row> {
        if self.using_alt {
            &self.alt
        } else {
            &self.main
        }
    }
    pub(crate) fn screen_mut(&mut self) -> &mut Vec<Row> {
        if self.using_alt {
            &mut self.alt
        } else {
            &mut self.main
        }
    }
    pub(crate) fn blank(&self) -> Cell {
        Cell {
            bg: self.cur_bg,
            ..Cell::default()
        }
    }
    pub(crate) fn reset_modes(&mut self) {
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
    pub(crate) fn scroll_up(&mut self, top: i32, bot: i32, n: i32, save: bool) {
        self.scroll_rows(top, bot, n, true, save)
    }
    pub(crate) fn scroll_down(&mut self, top: i32, bot: i32, n: i32) {
        self.scroll_rows(top, bot, n, false, false)
    }
    /// Shared scroll implementation. The work charge and its ordering are
    /// identical for both directions, so a failed charge leaves the screen
    /// untouched before any rotation or clearing.
    fn scroll_rows(&mut self, top: i32, bot: i32, n: i32, up: bool, save: bool) {
        let n = n.min(bot - top + 1);
        if n <= 0 {
            return;
        }
        let cols = self.cols;
        let cost = n as u64 * (cols as u64 + 4) + (bot - top + 1) as u64;
        if !self.charge(cost) {
            return;
        }
        let n = n as usize;
        let blank = self.blank();
        let (top, bot) = (top as usize, bot as usize);
        if up && save && !self.using_alt && top == 0 {
            let cols = cols as usize;
            let old: Vec<Row> = {
                let rows = self.screen_mut();
                rows[top..=bot].rotate_left(n);
                rows[bot + 1 - n..=bot]
                    .iter_mut()
                    .map(std::mem::take)
                    .collect()
            };
            let mut blanks = Vec::with_capacity(n);
            for row in old {
                let mut recycled = self.sb_push(row).unwrap_or_default();
                recycled.resize(cols, blank);
                recycled.fill(blank);
                blanks.push(recycled);
            }
            let rows = self.screen_mut();
            for (dst, row) in rows[bot + 1 - n..=bot].iter_mut().zip(blanks) {
                *dst = row
            }
        } else if up {
            let rows = self.screen_mut();
            if n > bot - top {
                for row in &mut rows[top..=bot] {
                    row.fill(blank)
                }
            } else {
                rows[top..=bot].rotate_left(n);
                for row in &mut rows[bot + 1 - n..=bot] {
                    row.fill(blank)
                }
            }
        } else {
            let rows = self.screen_mut();
            if n > bot - top {
                for row in &mut rows[top..=bot] {
                    clear_range(row, 0, cols, blank);
                }
            } else {
                rows[top..=bot].rotate_right(n);
                for row in &mut rows[top..top + n] {
                    clear_range(row, 0, cols, blank);
                }
            }
        }
    }
    pub(crate) fn index(&mut self) {
        if self.cur_y == self.scroll_bot {
            self.scroll_up(self.scroll_top, self.scroll_bot, 1, true)
        } else if self.cur_y < self.rows - 1 {
            self.cur_y += 1
        }
    }
    pub(crate) fn reverse_index(&mut self) {
        if self.cur_y == self.scroll_top {
            self.scroll_down(self.scroll_top, self.scroll_bot, 1)
        } else if self.cur_y > 0 {
            self.cur_y -= 1
        }
    }
    pub(crate) fn put(&mut self, mut c: u32) {
        if self.charset[self.gl] == b'0' && (0x5F..=0x7E).contains(&c) {
            c = DEC_GRAPHICS[(c - 0x5F) as usize]
        }
        let mut w = char_width(c);
        if w == 0 {
            return;
        }
        let insert_cost = if self.mode_insert {
            self.cols as u64 * 2
        } else {
            1
        };
        if !self.charge(insert_cost) {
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
    pub(crate) fn move_to(&mut self, x: i32, y: i32) {
        self.cur_x = x.clamp(0, self.cols - 1);
        self.cur_y = y.clamp(0, self.rows - 1);
        self.pending_wrap = false
    }
    pub(crate) fn move_row(&mut self, mut y: i32) {
        if self.mode_origin {
            y = (y + self.scroll_top).clamp(self.scroll_top, self.scroll_bot)
        }
        self.cur_y = y.clamp(0, self.rows - 1);
        self.pending_wrap = false
    }
    pub(crate) fn save_cursor(&mut self) {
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
    pub(crate) fn restore_cursor(&mut self) {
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
    pub(crate) fn erase_display(&mut self, mode: i32) {
        let (x, y, cols) = (self.cur_x, self.cur_y as usize, self.cols);
        let cost = match mode {
            0 => (self.rows as usize - y) as u64 * cols as u64 - x as u64,
            1 => y as u64 * cols as u64 + x as u64 + 1,
            2 => self.rows as u64 * cols as u64,
            3 => self.scrollback.len() as u64 + 1,
            _ => 0,
        };
        if cost > 0 && !self.charge(cost) {
            return;
        }
        let blank = self.blank();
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
    pub(crate) fn erase_line(&mut self, mode: i32) {
        if matches!(mode, 0..=2) && !self.charge(self.cols as u64) {
            return;
        }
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
    pub(crate) fn set_alt(&mut self, on: bool, save_cursor: bool, clear: bool) {
        if on == self.using_alt {
            return;
        }
        if on {
            if clear && !self.charge(self.rows as u64 * self.cols as u64) {
                return;
            }
            if save_cursor {
                self.save_cursor()
            }
            self.using_alt = true;
            if clear {
                clear_screen(&mut self.alt, self.cols, self.rows)
            }
        } else {
            self.using_alt = false;
            if save_cursor {
                self.restore_cursor()
            }
        }
    }
    pub(crate) fn set_mode(&mut self, mode: i32, private: bool, on: bool) {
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
    pub(crate) fn mode_state(&self, mode: i32, private: bool) -> i32 {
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
    pub(crate) fn tab_forward(&mut self) {
        let mut x = self.cur_x + 1;
        while x < self.cols - 1 && !self.tabs[x as usize] {
            x += 1
        }
        self.cur_x = x.min(self.cols - 1)
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let (cols, rows) = (
            i32::from(cols.max(1)).min(MAX_COLS),
            i32::from(rows.max(1)).min(MAX_ROWS),
        );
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
            let new_pending = self.reflow_main(old_rows, cols, rows, &mut x, &mut y, pending);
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

    /// Lay the main screen and its scrollback out again at a new width,
    /// joining the lines the program wrapped. Returns the new pending wrap.
    ///
    /// Reflow can expand many wrapped rows (for example when narrowing a
    /// full-width scrollback to two columns). Output rows are streamed through
    /// a bounded rolling window around the cursor instead of materialising
    /// every row before trimming, and discarded rows are recycled.
    fn reflow_main(
        &mut self,
        old_rows: i32,
        cols: i32,
        rows: i32,
        cx: &mut i32,
        cy: &mut i32,
        pending_wrap: bool,
    ) -> bool {
        let sb_count = self.scrollback.len();
        let sb_max = self.sb_max;
        let main_len = self.main.len();
        let mut last = (*cy as usize).min(main_len.saturating_sub(1));
        for r in (last + 1..main_len).rev() {
            if !self.main[r].iter().all(Cell::is_blank) {
                last = r;
                break;
            }
        }
        let main_take = if main_len == 0 { 0 } else { last + 1 };
        let mut sources: Vec<Row> = self
            .scrollback
            .drain(..)
            .chain(self.main.drain(..main_take))
            .collect();
        let _ = old_rows;
        let src_count = sources.len();
        let cursor_src = sb_count.saturating_add((*cy).max(0) as usize);
        let cursor_col = (*cx + i32::from(pending_wrap)).max(0) as usize;
        let cols_u = cols as usize;
        let mut new_pending = false;
        let mut out = ReflowOut::new(Vec::new(), cols_u, rows as usize, sb_max);
        let mut chunks: Vec<ReflowChunk> = Vec::new();
        let (mut out_row, mut out_col) = (0usize, 0i32);
        let mut i = 0usize;
        'lines: while i < src_count {
            chunks.clear();
            let first_i = i;
            let mut line_len = 0usize;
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
                    cursor_off = Some(line_len.saturating_add(cursor_col));
                }
                if take > 0 {
                    chunks.push(ReflowChunk::Cells { row: i, take });
                    line_len = line_len.saturating_add(take);
                }
                if i == cursor_src && cursor_col > take {
                    let pad = cursor_col - take;
                    chunks.push(ReflowChunk::Blanks(pad));
                    line_len = line_len.saturating_add(pad);
                }
                i += 1;
                if !wrapped {
                    break;
                }
            }
            let cursor_after = cursor_off.is_some_and(|off| off >= line_len);
            if !out.push_row() {
                break 'lines;
            }
            let mut x = 0usize;
            let mut stream = ReflowCells {
                sources: &sources,
                chunks: &chunks,
                chunk: 0,
                offset: 0,
            };
            let mut k = 0usize;
            let mut current = stream.next();
            while let Some(cell) = current {
                let following = stream.next();
                if cell.wide_tail() {
                    current = following;
                    k += 1;
                    continue;
                }
                let mut cell = cell;
                let mut wide = following.is_some_and(|n| n.wide_tail()) && char_width(cell.ch) == 2;
                if wide && cols < 2 {
                    wide = false;
                    cell.ch = 0xFFFD
                }
                let w = if wide { 2 } else { 1 };
                if x + w > cols_u {
                    if let Some(row) = out.last_mut()
                        && cols_u > 0
                        && cols_u - 1 < row.len()
                    {
                        row[cols_u - 1].attr |= WRAPPED;
                    }
                    if !out.push_row() {
                        break;
                    }
                    x = 0
                }
                if Some(k) == cursor_off {
                    if let Some(row) = out.current_index() {
                        out_row = row;
                        out.set_cursor(row);
                    }
                    out_col = x as i32
                }
                if let Some(row) = out.last_mut()
                    && x < row.len()
                {
                    row[x] = cell;
                    if wide
                        && x + 1 < row.len()
                        && let Some(tail) = following
                    {
                        row[x + 1] = tail;
                    }
                }
                x += w;
                current = following;
                k += 1;
            }
            if out.stopped {
                break 'lines;
            }
            if cursor_after {
                if let Some(row) = out.current_index() {
                    out_row = row;
                    out.set_cursor(row);
                }
                out_col = x as i32;
                if x >= cols_u {
                    out_col = cols - 1;
                    new_pending = true
                }
            }
            for row in sources.iter_mut().take(i).skip(first_i) {
                let used = std::mem::take(row);
                out.pool.push(used);
            }
        }
        if out.next == 0 {
            out.push_row();
        }
        let total = out.next;
        let mut top = total.saturating_sub(rows as usize);
        if out_row < top {
            top = out_row
        }
        let keep_from = top.saturating_sub(sb_max);
        while out.base < keep_from {
            if let Some(row) = out.rows.pop_front() {
                out.pool.push(row);
            }
            out.base += 1;
        }
        let mut kept: Vec<Row> = Vec::with_capacity(top.saturating_sub(keep_from));
        for abs in keep_from..top {
            if out.base == abs
                && let Some(row) = out.rows.pop_front()
            {
                out.base += 1;
                kept.push(row);
                continue;
            }
            kept.push(take_row(&mut out.pool, cols_u));
        }
        let mut main_rows: Vec<Row> = Vec::with_capacity(rows as usize);
        for abs in top..top.saturating_add(rows as usize) {
            if abs < total
                && out.base == abs
                && let Some(row) = out.rows.pop_front()
            {
                out.base += 1;
                main_rows.push(row);
                continue;
            }
            main_rows.push(take_row(&mut out.pool, cols_u));
        }
        self.sb_pushed += kept.len() as i64 - sb_count as i64;
        self.scrollback = kept.into();
        self.main = main_rows;
        *cy = out_row.saturating_sub(top) as i32;
        *cx = out_col;
        new_pending
    }
}

enum ReflowChunk {
    Cells { row: usize, take: usize },
    Blanks(usize),
}

struct ReflowCells<'a> {
    sources: &'a [Row],
    chunks: &'a [ReflowChunk],
    chunk: usize,
    offset: usize,
}

impl Iterator for ReflowCells<'_> {
    type Item = Cell;
    fn next(&mut self) -> Option<Cell> {
        loop {
            match self.chunks.get(self.chunk)? {
                ReflowChunk::Cells { row, take } => {
                    if self.offset < *take {
                        let cell = self
                            .sources
                            .get(*row)
                            .and_then(|r| r.get(self.offset))
                            .copied();
                        self.offset += 1;
                        if let Some(mut cell) = cell {
                            cell.attr &= !WRAPPED;
                            return Some(cell);
                        }
                    } else {
                        self.chunk += 1;
                        self.offset = 0;
                    }
                }
                ReflowChunk::Blanks(count) => {
                    if self.offset < *count {
                        self.offset += 1;
                        return Some(Cell::default());
                    }
                    self.chunk += 1;
                    self.offset = 0;
                }
            }
        }
    }
}

/// Bounded output for reflow: keep only the rows that can survive trimming.
/// Before the cursor row is known, retain the last `sb_max + rows` rows; once
/// it is known, retain the window around it and stop emitting past the last
/// main-screen row. Recycled rows go back to `pool`.
struct ReflowOut {
    rows: VecDeque<Row>,
    base: usize,
    next: usize,
    max_needed: Option<usize>,
    cap_before_cursor: usize,
    terminal_rows: usize,
    cols: usize,
    pool: Vec<Row>,
    stopped: bool,
}

impl ReflowOut {
    fn new(pool: Vec<Row>, cols: usize, terminal_rows: usize, sb_max: usize) -> Self {
        Self {
            rows: VecDeque::new(),
            base: 0,
            next: 0,
            max_needed: None,
            cap_before_cursor: sb_max.saturating_add(terminal_rows).max(1),
            terminal_rows,
            cols,
            pool,
            stopped: false,
        }
    }
    fn cursor_known(&self) -> bool {
        self.max_needed.is_some()
    }
    fn current_index(&self) -> Option<usize> {
        self.next.checked_sub(1)
    }
    fn last_mut(&mut self) -> Option<&mut Row> {
        self.rows.back_mut()
    }
    fn set_cursor(&mut self, row: usize) {
        if self.max_needed.is_none() {
            self.max_needed = Some(row.saturating_add(self.terminal_rows));
        }
    }
    fn push_row(&mut self) -> bool {
        if self.max_needed.is_some_and(|limit| self.next >= limit) {
            self.stopped = true;
            return false;
        }
        let cols = self.cols;
        let row = take_row(&mut self.pool, cols);
        self.rows.push_back(row);
        self.next += 1;
        if !self.cursor_known()
            && self.rows.len() > self.cap_before_cursor
            && let Some(old) = self.rows.pop_front()
        {
            self.pool.push(old);
            self.base += 1;
        }
        true
    }
}
/// Clear a screen in place, keeping its row allocations.
pub(crate) fn clear_screen(screen: &mut Vec<Row>, cols: i32, rows: i32) {
    let cols = cols.max(0) as usize;
    let rows = rows.max(0) as usize;
    screen.resize_with(rows, Vec::new);
    for row in screen.iter_mut() {
        row.clear();
        row.resize(cols, Cell::default());
    }
}

fn take_row(pool: &mut Vec<Row>, cols: usize) -> Row {
    let limit = cols.saturating_mul(4).max(64);
    while let Some(mut row) = pool.pop() {
        if row.capacity() > limit {
            continue;
        }
        row.clear();
        row.resize(cols, Cell::default());
        return row;
    }
    vec![Cell::default(); cols]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflow_output_window_stays_bounded() {
        let mut out = ReflowOut::new(Vec::new(), 2, 3, 2);
        for _ in 0..10 {
            assert!(out.push_row());
        }
        assert_eq!(out.next, 10);
        assert_eq!(out.rows.len(), 5);
        assert_eq!(out.base, 5);
        out.set_cursor(9);
        assert!(out.push_row());
        assert!(out.push_row());
        assert!(!out.push_row());
        assert!(out.stopped);
        assert_eq!(out.next, 12);
        assert!(out.rows.len() <= 8);
    }

    #[test]
    fn reflow_stream_clears_old_wrapped_flags() {
        let mut cell = Cell::default();
        cell.attr |= WRAPPED | WIDE_TAIL;
        let sources = vec![vec![cell]];
        let chunks = [ReflowChunk::Cells { row: 0, take: 1 }];
        let mut stream = ReflowCells {
            sources: &sources,
            chunks: &chunks,
            chunk: 0,
            offset: 0,
        };
        let got = stream.next().unwrap();
        assert_eq!(got.attr & WRAPPED, 0);
        assert!(got.wide_tail());
        assert!(stream.next().is_none());
    }
}
