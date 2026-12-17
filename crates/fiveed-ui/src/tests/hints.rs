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
    assert!(!query_open(&e));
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
    set_directory(&mut e, dir.path());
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
    stage(git_panel_mut(&mut e), false);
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
    stage(git_panel_mut(&mut e), true);
    assert_eq!(key_hints(&e).1.as_deref(), Some("UNSTAGE"));
    confirm_prompt(git_panel_mut(&mut e), "Drop branch main?");
    let (hints, note) = key_hints(&e);
    assert_eq!(note.as_deref(), Some("Drop branch main?"));
    assert_eq!(hints, [hint("ALT G", "CLOSE", true)]);
    let editor_hints = key_hints(&editor(b""));
    e.input("Comma", CONTROL, None);
    assert!(!git_focused(&e));
    assert_eq!(key_hints(&e), editor_hints);
}

#[test]
fn key_hints_follow_the_build_panel() {
    let mut e = editor(b"");
    let out = add_output_file(&mut e, "*compilation*", b"a.cpp:1:1: error: bad\n");
    e.build.output = Some(out);
    e.panes[e.active].file = out;
    assert_eq!(
        key_hints(&e),
        (
            vec![
                hint("ALT M", "BUILD AGAIN", false),
                hint("ALT N", "NEXT ERROR", false),
                hint("ALT SHIFT N", "PREV ERROR", false),
                hint("CTRL P", "JUMP BACK", false),
                hint("CTRL ,", "NEXT PANEL", false),
                hint("ALT X", "COMMANDS", true),
                hint("ALT ,", "CLOSE PANEL", true),
            ],
            None
        )
    );
}

#[test]
fn agent_pane_hints_show_open_and_close() {
    let keys = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, errors) = Bindings::load(&keys);
    assert!(errors.is_empty());
    let cfg =
        Config::parse(r#"agents={.one={.command="/bin/sh",.args={"-c","echo one; exec cat"}}};"#)
            .unwrap();
    let mut e = Editor::new(&cfg, bindings, Config::default(), "");
    e.open_agent(0).unwrap();
    let (hints, note) = key_hints(&e);
    assert_eq!(note.as_deref(), Some("KEYS GO TO THE AGENT"));
    assert!(hints.contains(&hint("ALT A", "AGENT", true)));
    assert!(hints.contains(&hint("CTRL SHIFT W", "CLOSE", true)));
    e.run(AgentClose).unwrap();
    let (hints, note) = key_hints(&e);
    assert_eq!(note, None);
    assert!(!hints.iter().any(|h| h.1 == "AGENT" && h.2));
}
