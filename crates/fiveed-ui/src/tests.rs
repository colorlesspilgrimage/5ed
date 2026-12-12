use super::*;
use fiveed_config::{ALT, CONTROL};

fn editor(bytes: &[u8]) -> Editor {
    let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty());
    let mut e = Editor::new(&Config::default(), bindings, Config::default(), "");
    e.files[0].doc.buffer = Buffer::new(bytes.to_vec());
    e
}
fn cursor(e: &Editor) -> usize {
    e.file().views[e.active].cursor
}
fn check(e: &Editor, bytes: &[u8]) {
    assert_eq!(e.buffer().bytes().as_ref(), bytes);
    assert!(cursor(e) <= bytes.len());
}
#[test]
fn line_edits_preserve_line_endings_and_unterminated_tail() {
    let mut e = editor(b"short\r\nlonger");
    e.run(GotoEndOfFile).unwrap();
    e.input("L", CONTROL, None);
    check(&e, b"short\r\nlonger\r\nlonger");
    assert_eq!(cursor(&e), e.buffer().len());
    e.input("D", CONTROL | SHIFT, None);
    check(&e, b"short\r\nlonger");
    e.input("Up", ALT, None);
    check(&e, b"longer\r\nshort");
    e.input("Down", ALT, None);
    check(&e, b"short\r\nlonger");
    e.run(Undo).unwrap();
    check(&e, b"longer\r\nshort");
}
#[test]
fn code_navigation_and_commenting_use_code_bindings() {
    let mut e = editor(b"  firstWord_next();\n   \nother");
    e.files[0].code = true;
    e.input("Right", ALT, None);
    assert_eq!(cursor(&e), 7);
    e.input("Right", CONTROL, None);
    assert_eq!(cursor(&e), 11);
    e.input("Semicolon", CONTROL, None);
    check(&e, b"  //firstWord_next();\n   \nother");
    e.input("Semicolon", CONTROL, None);
    e.input("Down", CONTROL, None);
    assert_eq!(cursor(&e), e.buffer().line(1).end);
    e.input("Down", CONTROL, None);
    assert_eq!(cursor(&e), e.buffer().len());
    e.input("Backspace", CONTROL, None);
    check(&e, b"  firstWord_next();\n   \n");
}
#[test]
fn whitespace_cleanup_is_one_undoable_edit() {
    let initial = b" a  \r\n  \r\nb \t\r\n\xff  ";
    let mut e = editor(initial);
    e.run(CleanTrailingWhitespace).unwrap();
    check(&e, b" a\r\n  \r\nb\r\n\xff");
    e.run(Undo).unwrap();
    check(&e, initial);
    e.run(CleanAllLines).unwrap();
    check(&e, b" a\r\n\r\nb\r\n\xff");
    e.run(Undo).unwrap();
    check(&e, initial)
}
#[test]
fn record_and_replay_do_not_record_the_control_keys() {
    let mut e = editor(b"");
    e.input("U", CONTROL, None);
    e.input("A", 0, Some("a"));
    e.input("Return", 0, None);
    e.input("U", CONTROL | SHIFT, None);
    for _ in 0..2 {
        e.input("U", ALT, None)
    }
    check(&e, b"a\na\na\n");
}
#[test]
fn braces_keep_indentation_and_carriage_returns() {
    let mut e = editor(b"  if (ok) \r\n");
    e.files[0].code = true;
    e.input("End", 0, None);
    e.input("LeftBracket", CONTROL | SHIFT, None);
    check(&e, b"  if (ok) {\r\n      \r\n  };\r\n");
    assert_eq!(cursor(&e), e.buffer().line(1).end);
    e.run(Undo).unwrap();
    check(&e, b"  if (ok) \r\n")
}

fn answer(e: &mut Editor, text: &str) {
    e.input("", 0, Some(text));
    e.input("Return", 0, None);
}
#[test]
fn replace_in_selection_skips_other_matches_and_undo_is_atomic() {
    let mut e = editor(b"a_a_a_a");
    e.files[0].views[0] = View {
        cursor: 1,
        mark: Some(6),
    };
    e.input("A", CONTROL, None);
    answer(&mut e, "a");
    answer(&mut e, "xy");
    check(&e, b"a_xy_xy_a");
    e.run(Undo).unwrap();
    check(&e, b"a_a_a_a")
}
#[test]
fn incremental_replace_can_skip_delete_adjacent_matches_and_cancel() {
    let mut e = editor(b"xxxx");
    e.input("Q", CONTROL, None);
    answer(&mut e, "x");
    answer(&mut e, "");
    e.input("N", 0, None);
    e.input("Y", 0, None);
    e.input("Return", 0, None);
    e.input("Escape", 0, None);
    check(&e, b"xx");
    assert!(e.prompt.is_none() && e.replace.is_none());
}
#[test]
fn changed_buffer_cancels_pending_replace() {
    let mut e = editor(b"old old");
    e.input("Q", CONTROL | SHIFT, None);
    answer(&mut e, "new");
    e.files[0].change(0, 0..7, b"x");
    e.input("Y", 0, None);
    check(&e, b"x");
    assert!(e.prompt.is_none() && e.replace.is_none());
}
#[test]
fn all_buffers_ignores_readonly_output() {
    let mut e = editor(b"abc abc");
    e.files[1].doc.buffer = Buffer::new(b"abc".to_vec());
    e.run(ReplaceInAllBuffers).unwrap();
    answer(&mut e, "abc");
    answer(&mut e, "z");
    check(&e, b"z z");
    assert_eq!(e.files[1].doc.buffer.bytes().as_ref(), b"abc")
}
