use super::*;

#[test]
fn cycle_clipboard_replaces_only_the_previous_paste() {
    let mut e = editor(b"");
    e.accept_selection("a".into());
    e.accept_selection("bc".into());
    e.input("V", CONTROL, None);
    check(&e, b"bc");
    e.input("V", CONTROL | SHIFT, None);
    check(&e, b"a");
    e.input("V", CONTROL | SHIFT, None);
    check(&e, b"bc");
    e.input("Left", 0, None);
    e.input("V", CONTROL | SHIFT, None);
    check(&e, b"bbcc")
}

#[test]
fn invalid_bytes_survive_the_utf8_desktop_roundtrip() {
    let mut e = editor(b"\xff");
    e.run(SelectAll).unwrap();
    e.input("X", CONTROL, None);
    check(&e, b"");
    let s = e.take_selection().unwrap();
    assert_eq!(s, "\u{fffd}");
    e.accept_selection(s);
    e.input("V", CONTROL, None);
    check(&e, b"\xff")
}

#[test]
fn dirty_close_requires_consent_and_updates_both_panes_and_jumps() {
    let mut e = editor(b"");
    let a = add_file(&mut e, "a", b"");
    let b = add_file(&mut e, "b", b"");
    e.show(0, a);
    e.show(1, b);
    set_jumps(&mut e, vec![(a, 0), (b, 0)]);
    e.input("Z", 0, Some("z"));
    e.input("K", CONTROL | SHIFT, None);
    e.input("N", 0, None);
    check(&e, b"z");
    e.input("K", CONTROL, None);
    answer(&mut e, "a");
    e.input("Y", 0, None);
    assert_eq!(file_count(&e), 3);
    assert_eq!(active_label(&e), "*scratch*");
    assert_eq!(file_label_of(&e, pane_file(&e, 1)), "b");
    assert_eq!(jumps(&e), [(b, 0)]);
}

#[test]
fn quick_swap_is_per_pane_and_preserves_positions() {
    let mut e = editor(b"some text");
    e.input("End", 0, None);
    add_file(&mut e, "test", b"");
    e.input("I", CONTROL, None);
    answer(&mut e, "TEST");
    assert_eq!(active_label(&e), "test");
    e.input("BackwardSlash", ALT, None);
    assert_eq!(cursor(&e), 9);
    e.input("BackwardSlash", ALT, None);
    assert_eq!(active_label(&e), "test");
}

#[test]
fn closing_pending_syntax_job_does_not_retarget_it() {
    let mut e = editor(b"");
    for name in ["a", "b"] {
        add_code_file(&mut e, name, format!("struct {name} {{}};").as_bytes());
    }
    e.poll();
    let first = file_id(&e, 2);
    e.kill(first, false).unwrap();
    for _ in 0..100 {
        e.poll();
        if file_indexed_of(&e, file_id(&e, 2)).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2))
    }
    assert_eq!(first_symbol_of(&e, file_id(&e, 2)), b"b")
}

#[test]
fn background_index_drains_without_waiting_for_file_checks_or_redrawing() {
    let mut e = editor(b"");
    for i in 0..24 {
        add_code_file(&mut e, "code", format!("struct Item{i} {{}};").as_bytes());
    }
    assert!(!e.poll());
    assert!(e.indexing());
    for _ in 0..500 {
        if !e.indexing() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(!e.poll_index());
    }
    assert!(!e.indexing());
    assert!(all_extra_files_indexed(&e));
    assert_eq!(first_symbol_of(&e, file_id(&e, 25)), b"Item23");
}

#[test]
fn edits_wait_for_a_quiet_period_before_reindexing() {
    let mut e = editor(b"struct A {};\n");
    mark_code(&mut e);
    let id = file_id(&e, 0);
    e.poll();
    for _ in 0..500 {
        if file_indexed_of(&e, id) == Some(file_revision_of(&e, id)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        e.poll_index();
    }
    let old = file_indexed_of(&e, id).expect("indexed");
    assert_eq!(old, file_revision_of(&e, id));
    edit_file(&mut e, 0, 0, 0..0, b"int x; ");
    let rev = file_revision_of(&e, id);
    assert_ne!(rev, old);
    e.poll_index();
    assert!(e.indexing());
    assert!(e.index_wake() <= std::time::Duration::from_millis(200));
    // Immediately after an edit the worker is not handed a job, even though
    // polls run while the quiet period elapses.
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_millis(100) {
        e.poll_index();
        assert!(file_pending_of(&e, id).is_none());
        assert_eq!(file_indexed_of(&e, id), Some(old));
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    // Once the buffer has been quiet it reindexes and publishes the new revision.
    let start = std::time::Instant::now();
    while file_indexed_of(&e, id) != Some(rev) {
        e.poll_index();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
    }
    assert_eq!(first_symbol_of(&e, id), b"A");
    assert_eq!(e.files[id].syntax.tokens.first().unwrap().at(), 0);
    assert!(!e.indexing());
}
