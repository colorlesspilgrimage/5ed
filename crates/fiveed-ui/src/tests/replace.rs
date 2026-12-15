use super::*;

#[test]
fn replace_in_selection_skips_other_matches_and_undo_is_atomic() {
    let mut e = editor(b"a_a_a_a");
    set_view(&mut e, 1, Some(6));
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
    assert!(!query_open(&e));
}

#[test]
fn changed_buffer_cancels_pending_replace() {
    let mut e = editor(b"old old");
    e.input("Q", CONTROL | SHIFT, None);
    answer(&mut e, "new");
    edit_file(&mut e, 0, 0, 0..7, b"x");
    e.input("Y", 0, None);
    check(&e, b"x");
    assert!(!query_open(&e));
}

#[test]
fn all_buffers_ignores_readonly_output() {
    let mut e = editor(b"abc abc");
    set_file_bytes(&mut e, 1, b"abc");
    e.run(ReplaceInAllBuffers).unwrap();
    answer(&mut e, "abc");
    answer(&mut e, "z");
    check(&e, b"z z");
    assert_eq!(file_bytes(&e, 1).as_ref(), b"abc")
}
