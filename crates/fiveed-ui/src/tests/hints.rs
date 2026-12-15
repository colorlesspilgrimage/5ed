use super::*;
use crate::git::test_support::{confirm_prompt, stage};

fn hint(key: &str, label: &'static str, right: bool) -> (String, &'static str, bool) {
    (String::from(key), label, right)
}

fn key_hints(e: &Editor) -> (Vec<(String, &'static str, bool)>, Option<String>) {
    let (hints, note) = e.key_hints();
    (hints, note.map(str::to_owned))
}

#[test]
fn key_hints_follow_the_open_prompt() {
    let mut e = editor(b"");
    let editor_hints = key_hints(&e);
    e.run(CommandLister).unwrap();
    assert_eq!(
        key_hints(&e).0,
        [
            hint("ENTER", "CHOOSE", false),
            hint("UP DOWN", "MOVE", false),
            hint("PGUP PGDN", "PAGE", false),
            hint("BKSP", "DELETE", false),
            hint("ESC", "CLOSE", true),
        ]
    );
    e.input("X", 0, Some("kill_buffer"));
    assert_eq!(key_hints(&e).0.len(), 5, "typing keeps the lister hints");
    e.input("Escape", 0, None);
    assert!(e.prompt.is_none());
    e.run(Search).unwrap();
    assert_eq!(
        key_hints(&e).0,
        [hint("ENTER", "OK", false), hint("ESC", "CANCEL", true)]
    );
    e.input("Escape", 0, None);
    assert_eq!(key_hints(&e), editor_hints);
}

#[test]
fn key_hints_follow_the_focused_git_panel() {
    let mut e = editor(b"");
    let dir = tempfile::tempdir().unwrap();
    e.build.directory = dir.path().into();
    e.run(GitOpen).unwrap();
    assert_eq!(
        key_hints(&e),
        (
            vec![
                hint("TAB", "LISTS", false),
                hint("/", "FILTER", false),
                hint("X", "MENU", false),
                hint("L", "LOG", false),
                hint("?", "KEYS", true),
                hint("Q", "CLOSE", true),
            ],
            None
        )
    );
    stage(e.git.as_mut().unwrap(), false);
    assert_eq!(
        key_hints(&e),
        (
            vec![
                hint("SPACE", "APPLY", false),
                hint("A", "HUNK", false),
                hint("V", "RANGE", false),
                hint("TAB", "SIDE", false),
                hint("ESC", "BACK", false),
            ],
            Some("STAGE".to_owned())
        )
    );
    stage(e.git.as_mut().unwrap(), true);
    assert_eq!(key_hints(&e).1.as_deref(), Some("UNSTAGE"));
    confirm_prompt(e.git.as_mut().unwrap(), "Drop branch main?");
    let (hints, note) = key_hints(&e);
    assert_eq!(note.as_deref(), Some("Drop branch main?"));
    assert_eq!(hints, [hint("ALT G", "CLOSE", true)]);
    let editor_hints = key_hints(&editor(b""));
    e.input("Comma", CONTROL, None);
    assert!(!e.git.as_ref().unwrap().focus);
    assert_eq!(key_hints(&e), editor_hints);
}
