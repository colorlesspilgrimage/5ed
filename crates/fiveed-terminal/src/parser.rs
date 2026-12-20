//! Parser state machine and CSI/ESC/OSC control-sequence handlers.

use crate::cell::{
    BLINK, BOLD, Cell, DIM, HIDDEN, INDEX, INVERSE, ITALIC, RGB, STRIKE, UNDERLINE, clear_range,
    fix_row,
};
use crate::emulator::Emulator;
use crate::screen::clear_screen;

pub(crate) const MAX_PARAMS: usize = 16;
const REPLY_MAX: usize = 1024;
const TITLE_MAX: usize = 256;
const STRING_MAX: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum State {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    Csi,
    String,
    StringEscape,
}

impl Emulator {
    fn answer(&mut self, text: &str) {
        if self.reply.len() + text.len() <= REPLY_MAX {
            self.reply.extend_from_slice(text.as_bytes())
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
                if !self.charge(cols as u64 * 2) {
                    return;
                }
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
                let step = n.min(cols);
                if !self.charge(step as u64 * cols as u64) {
                    return;
                }
                for _ in 0..step {
                    self.tab_forward()
                }
                self.pending_wrap = false
            }
            b'Z' => {
                let step = n.min(cols);
                if !self.charge(step as u64 * cols as u64) {
                    return;
                }
                for _ in 0..step {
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
                if !self.charge(cols as u64 * 2) {
                    return;
                }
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
                if !self.charge(cols as u64) {
                    return;
                }
                clear_range(&mut self.screen_mut()[y as usize], x, x + n, blank)
            }
            b'b' if self.last_printed != 0 => {
                let limit = cols.saturating_mul(rows).clamp(1, 65536);
                for _ in 0..n.min(limit) {
                    if self.exhausted {
                        break;
                    }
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
            // Drop C0/C1 control characters so an untrusted program cannot
            // inject terminal controls into the editor's title display.
            let text = String::from_utf8_lossy(&title);
            self.title = text
                .chars()
                .filter(|c| !c.is_control())
                .take(TITLE_MAX - 1)
                .collect()
        }
    }
    fn esc(&mut self, c: u8) {
        if let Some(&inter) = self.inter.first() {
            if inter == b'(' || inter == b')' {
                self.charset[usize::from(inter == b')')] = if c == b'0' { b'0' } else { b'B' }
            } else if inter == b'#' && c == b'8' {
                if !self.charge(self.rows as u64 * self.cols as u64) {
                    return;
                }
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
                if !self.charge(2 * self.rows as u64 * self.cols as u64) {
                    return;
                }
                self.set_alt(false, false, false);
                self.cur_bg = 0;
                self.reset_modes();
                self.move_to(0, 0);
                clear_screen(&mut self.main, self.cols, self.rows);
                clear_screen(&mut self.alt, self.cols, self.rows)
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
    /// Return the parser to a neutral ground state, dropping an unfinished
    /// sequence after the work budget ran out.
    pub(crate) fn abandon_input(&mut self) {
        self.state = State::Ground;
        self.utf8_left = 0;
        self.string.clear();
        self.start_sequence();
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
    pub(crate) fn byte(&mut self, c: u8) {
        match self.state {
            State::Ground => {
                if self.utf8_left > 0 {
                    if c & 0xC0 == 0x80 {
                        self.utf8_code = self.utf8_code << 6 | u32::from(c & 0x3F);
                        self.utf8_left -= 1;
                        if self.utf8_left == 0 {
                            let code = self.utf8_code;
                            let code = if code < self.utf8_min
                                || code > 0x10FFFF
                                || (0xD800..=0xDFFF).contains(&code)
                                || code < 0x20
                                || (0x7F..=0x9F).contains(&code)
                            {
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
                        self.utf8_left = 1;
                        self.utf8_min = 0x80
                    }
                    0xE0..=0xEF => {
                        self.utf8_code = u32::from(c & 0x0F);
                        self.utf8_left = 2;
                        self.utf8_min = 0x800
                    }
                    0xF0..=0xF4 => {
                        self.utf8_code = u32::from(c & 0x07);
                        self.utf8_left = 3;
                        self.utf8_min = 0x10000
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
}
