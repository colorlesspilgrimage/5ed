//! The Juice 1 start surface: hero, recent projects, primary actions and the
//! recent commits table, plus the small `recent-projects.txt` state file.
mod commits;
mod draw;
mod recents;
mod state;

use crate::{chrome, clean_limited};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
pub(crate) use commits::{
    Commit, branch_from_decorations, collect_commits, parse_log, read_git_log, relative_age,
};
pub(crate) use draw::draw;
#[cfg(test)]
pub(crate) use recents::{
    RECENTS_CAP, Recent, format_recents, load_recents, parse_recents, recents_path, save_recents,
};
pub(crate) use state::Start;

/// File name of the recent-projects state inside the user directory.
pub(crate) const RECENTS_FILE: &str = "recent-projects.txt";

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `Ctrl O`, `Alt G`, `Ctrl Shift K` for the action rows.
pub(crate) fn chord_label(key: &str, mods: u8) -> String {
    use fiveed_config::{ALT, CONTROL, SHIFT, SUPER};
    let mut parts: Vec<String> = [
        (CONTROL, "Ctrl"),
        (ALT, "Alt"),
        (SUPER, "Cmd"),
        (SHIFT, "Shift"),
    ]
    .into_iter()
    .filter(|(bit, _)| mods & bit != 0)
    .map(|(_, name)| name.to_string())
    .collect();
    let name = match chrome::key_symbol(key) {
        Some(symbol) => symbol.to_string(),
        None => match key {
            "Return" => "Enter".into(),
            "Escape" => "Esc".into(),
            "PageUp" => "PgUp".into(),
            "PageDown" => "PgDn".into(),
            "Delete" => "Del".into(),
            "Backspace" => "Bksp".into(),
            other => clean_limited(other, 64).to_uppercase(),
        },
    };
    parts.push(clean_limited(&name, 128));
    clean_limited(&parts.join(" "), 160)
}
