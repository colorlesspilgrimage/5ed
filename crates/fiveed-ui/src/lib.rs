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
    if !s.chars().any(char::is_control) {
        return s.to_owned();
    }
    s.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// Sanitize and bound a display string from untrusted input.
pub(crate) fn clean_limited(s: &str, max: usize) -> String {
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

#[cfg(test)]
mod tests;
