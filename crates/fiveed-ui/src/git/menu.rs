//! The x menu: the commands of the current list, as in the C++ panel's
//! `git_menu_items`. Each item is a key and its label; choosing it runs the
//! key, so a new command needs only a row here.
use fiveed_config::SHIFT;
use fiveed_git::{BRANCHES, COMMITS, FILES, LISTS, REMOTES, STASH, TAGS, WORKTREES};

type Items = &'static [(&'static str, &'static str)];

/// Rows per list, indexed like `Snapshot::lists`.
const LIST: [Items; LISTS] = {
    let mut t: [Items; LISTS] = [&[]; LISTS];
    t[FILES] = &[
        ("space", "Stage or unstage the file"),
        ("a", "Stage everything, or unstage everything"),
        ("Enter", "Stage by hunk and by line"),
        ("c", "Commit what is staged"),
        ("A", "Amend the last commit"),
        ("d", "Discard the changes of the file"),
        ("i", "Add the file to .gitignore"),
        ("s", "Stash all changes"),
        ("e", "Open the file in the editor"),
    ];
    t[BRANCHES] = &[
        ("space", "Check out"),
        ("n", "New branch"),
        ("R", "Rename the branch"),
        ("d", "Delete the branch"),
        ("[", "Previous list (branches, remotes, tags, worktrees)"),
        ("]", "Next list"),
    ];
    t[REMOTES] = &[("[", "Previous list"), ("]", "Next list")];
    t[TAGS] = &[("[", "Previous list"), ("]", "Next list")];
    t[WORKTREES] = &[("[", "Previous list"), ("]", "Next list")];
    t[COMMITS] = &[("n", "New branch from the commit"), ("t", "Revert")];
    t[STASH] = &[
        ("space", "Apply the stash"),
        ("g", "Pop the stash"),
        ("d", "Drop the stash"),
    ];
    t
};
/// Rows of every list, after the list's own.
const GENERAL: Items = &[
    ("/", "Filter this box"),
    ("f", "Fetch"),
    ("p", "Pull"),
    ("P", "Push"),
    ("m", "Continue or abort a merge or rebase"),
    ("L", "Command log"),
    ("R", "Read the repository again"),
];

pub(super) fn items(list: usize) -> Vec<(&'static str, &'static str)> {
    LIST[list].iter().chain(GENERAL).copied().collect()
}

/// The menu name of a key press: "space", "Enter" or the character.
pub(super) fn pressed(key: &str, mods: u8, text: Option<&str>) -> String {
    match key {
        "Space" | " " => return "space".into(),
        "Return" => return "Enter".into(),
        "ForwardSlash" => return "/".into(),
        "LeftBracket" => return "[".into(),
        "RightBracket" => return "]".into(),
        _ => (),
    }
    if let Some(t) = text.filter(|t| t.chars().count() == 1) {
        return t.into();
    }
    if mods & SHIFT == 0 {
        key.to_lowercase()
    } else {
        key.into()
    }
}

/// The key press that runs a menu item: key name, modifiers and text.
pub(super) fn replay(name: &str) -> (String, u8, Option<String>) {
    let key = match name {
        "space" => return ("Space".into(), 0, Some(" ".into())),
        "Enter" => return ("Return".into(), 0, None),
        "/" => "ForwardSlash",
        "[" => "LeftBracket",
        "]" => "RightBracket",
        _ => name,
    };
    let upper = name.chars().any(|c| c.is_ascii_uppercase());
    (
        key.to_ascii_uppercase(),
        if upper { SHIFT } else { 0 },
        Some(name.into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_item_round_trips() {
        for list in 0..LISTS {
            for (name, _) in items(list) {
                let (key, mods, text) = replay(name);
                assert_eq!(pressed(&key, mods, text.as_deref()), name);
            }
        }
    }
}
