use super::*;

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
