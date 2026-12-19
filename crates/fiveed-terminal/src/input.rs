//! Key and mouse input encoding for the terminal.

use crate::emulator::Emulator;
use fiveed_config::{ALT, CONTROL, SHIFT};

/// What a mouse event did, for [`Emulator::encode_mouse`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Press,
    Release,
    Motion,
    WheelUp,
    WheelDown,
}

impl Emulator {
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
        let (x, y) = (x.max(0).saturating_add(1), y.max(0).saturating_add(1));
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
                let c = char::from_u32(v.saturating_add(32) as u32).unwrap_or('\u{fffd}');
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes())
            }
            return out;
        }
        if x.saturating_add(32) > 255 || y.saturating_add(32) > 255 {
            return vec![];
        }
        out.extend([(x + 32) as u8, (y + 32) as u8]);
        out
    }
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
