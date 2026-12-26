#![forbid(unsafe_code)]
mod agents;
mod buffers;
mod build;
mod chrome;
mod clipboard;
mod code;
mod command;
mod commands;
mod completion;
mod cursor;
mod deck;
mod draw;
mod editing;
mod editor;
mod faces;
mod files;
mod follow;
mod git;
mod hints;
mod ident;
mod input;
mod layout;
mod macros;
mod menus;
mod metrics;
mod navigation;
mod open;
mod palette;
mod pointer;
mod query;
mod reader;
mod replace;
mod start;
mod themes;
mod window_chrome;
mod worker_bridge;
mod wrap;
use Command::*;
use editing::{advance_column, column, position};
pub use editor::Editor;
pub(crate) use editor::ViewContext;
use files::{File, FileId, Files};
use fiveed_config::{Bindings, COMMANDS, Command, Config, SHIFT};
use fiveed_core::{Buffer, Document, Edit, Endings, View};
use fiveed_syntax::index::{Index, Snapshot, Worker};
use input::Focus;
use layout::Pane;
use query::{Choice, ChoiceAction, CommandQuery, Query};
use std::{
    collections::HashMap,
    io,
    ops::{Index as IndexOps, IndexMut, Range},
    path::Path,
};
pub use window_chrome::WindowChrome;

/// Replace control characters in text that came from an untrusted source
/// (file names, commit subjects, paths) before it is drawn in the UI.
pub(crate) fn clean_controls(s: &str) -> String {
    fiveed_git::clean(s)
}

/// The largest char-boundary prefix of `s` within `max` bytes, and whether
/// input bytes remain after it.
fn raw_prefix(s: &str, max: usize) -> (&str, bool) {
    let mut end = s.len().min(max);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], end < s.len())
}

/// Byte cap on single-line query and prompt fields (filters, paths, search
/// and replacement terms).
const MAX_QUERY_INPUT: usize = 8192;

/// Append `text` to a query field, keeping the total within `MAX_QUERY_INPUT`
/// bytes on a UTF-8 character boundary.
fn append_query_input(field: &mut String, text: &str) {
    if field.len() >= MAX_QUERY_INPUT {
        return;
    }
    let (prefix, _) = raw_prefix(text, MAX_QUERY_INPUT - field.len());
    field.push_str(prefix);
}

fn finish_limited(mut cleaned: String, raw_truncated: bool, max: usize) -> String {
    if cleaned.len() > max {
        let end = {
            let mut end = max;
            while end > 0 && !cleaned.is_char_boundary(end) {
                end -= 1;
            }
            end
        };
        cleaned.truncate(end);
        cleaned.push('…');
    } else if raw_truncated {
        cleaned.push('…');
    }
    cleaned
}

/// Shared bounded sanitizer between [`clean_limited`] and [`clean_lines`].
///
/// Control characters expand to U+FFFD (at least as many bytes as before), so a
/// raw prefix of `max` bytes contains every character that can appear in the
/// cleaned `max`-byte prefix; avoid cleaning the discarded tail. `needs_clean`
/// and `clean` must describe the same replacement rule.
fn bounded_clean(
    s: &str,
    max: usize,
    needs_clean: impl Fn(char) -> bool,
    clean: impl FnOnce(&str) -> String,
) -> String {
    let (raw, truncated) = raw_prefix(s, max);
    if !raw.chars().any(needs_clean) {
        if !truncated {
            return raw.to_owned();
        }
        let mut out = String::with_capacity(raw.len() + 3);
        out.push_str(raw);
        out.push('…');
        return out;
    }
    let cleaned = clean(raw);
    finish_limited(cleaned, truncated, max)
}

/// Sanitize and bound a display string from untrusted input.
pub(crate) fn clean_limited(s: &str, max: usize) -> String {
    if s.is_empty() {
        return String::new();
    }
    bounded_clean(s, max, char::is_control, fiveed_git::clean)
}

/// Sanitize multi-line text (error logs, diff previews): newlines and tabs
/// stay, other control characters are replaced.
pub(crate) fn clean_multiline(s: &str) -> String {
    if !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return s.to_owned();
    }
    s.chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

/// [`clean_lines`] with a byte cap on the displayed text.
pub(crate) fn clean_lines(s: &str, max: usize) -> String {
    if s.is_empty() {
        return String::new();
    }
    bounded_clean(
        s,
        max,
        |c| c.is_control() && c != '\n' && c != '\t',
        clean_multiline,
    )
}

/// One line of untrusted output (build log, diagnostics) clipped to its
/// visible prefix with control characters removed.
pub(crate) fn display_line(b: &fiveed_core::Buffer, row: usize) -> String {
    let range = b.line(row);
    let end = range.start + (range.end - range.start).min(4096);
    clean_controls(&String::from_utf8_lossy(&b.slice(range.start..end)))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clean_tests {
    use super::*;

    #[test]
    fn clean_limited_truncates_and_sanitizes_like_full_cleaning() {
        assert_eq!(clean_limited("", 0), "");
        assert_eq!(clean_limited("abc", 0), "…");
        assert_eq!(clean_limited("abc", 3), "abc");
        assert_eq!(clean_limited("abcdef", 3), "abc…");
        assert_eq!(clean_limited("abcdef", 4), "abcd…");
        assert_eq!(clean_limited("aébc", 2), "a…");
        assert_eq!(clean_limited("aébc", 3), "aé…");
        assert_eq!(clean_limited("a\x1b[31m", 10), "a\u{fffd}[31m");
        assert_eq!(clean_limited("\x1b\x1b", 3), "\u{fffd}…");
        let long_controls = "\u{9b}".repeat(20);
        let cut = clean_limited(&long_controls, 6);
        assert!(cut.len() <= 9 && cut.ends_with('…'));
        assert!(std::str::from_utf8(cut.as_bytes()).is_ok());
    }

    fn old_clean_limited(s: &str, max: usize) -> String {
        let cleaned = clean_controls(s);
        if cleaned.len() <= max {
            return cleaned;
        }
        let mut end = max;
        while end > 0 && !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &cleaned[..end])
    }

    fn old_clean_lines(s: &str, max: usize) -> String {
        let cleaned = clean_multiline(s);
        if cleaned.len() <= max {
            return cleaned;
        }
        let mut end = max;
        while end > 0 && !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &cleaned[..end])
    }

    #[test]
    fn optimized_cleaners_match_the_full_cleaning_reference() {
        let alphabet = ['a', 'é', '中', '\n', '\t', '\x1b', '\u{9b}', ' ', '\x07'];
        let mut state = 0x1234_5678u32;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        for _ in 0..500 {
            let len = (next() as usize) % 20;
            let mut s = String::new();
            for _ in 0..len {
                s.push(alphabet[(next() as usize) % alphabet.len()]);
            }
            for max in 0..=24 {
                assert_eq!(
                    clean_limited(&s, max),
                    old_clean_limited(&s, max),
                    "limited {s:?} max {max}"
                );
                assert_eq!(
                    clean_lines(&s, max),
                    old_clean_lines(&s, max),
                    "lines {s:?} max {max}"
                );
            }
        }
    }

    #[test]
    fn clean_lines_truncates_and_sanitizes_like_full_cleaning() {
        assert_eq!(clean_lines("", 0), "");
        assert_eq!(clean_lines("a\nb\tc", 10), "a\nb\tc");
        assert_eq!(clean_lines("abcdef", 3), "abc…");
        assert_eq!(clean_lines("a\x1b\nb", 4), "a\u{fffd}…");
        assert_eq!(clean_lines("a\nb", 3), "a\nb");
        assert_eq!(clean_lines("a\nbcd", 3), "a\nb…");
        let long = "x\x07".repeat(10);
        let cut = clean_lines(&long, 5);
        assert!(cut.len() <= 8 && cut.ends_with('…'));
        assert!(!cut.chars().any(|c| c.is_control() && c != '\n'));
    }
}
