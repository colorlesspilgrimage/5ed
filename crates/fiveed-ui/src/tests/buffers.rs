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
    let a = e.files.push(File::new(Document::scratch(), "a", false));
    let b = e.files.push(File::new(Document::scratch(), "b", false));
    e.show(0, a);
    e.show(1, b);
    e.session.jumps = vec![(a, 0), (b, 0)];
    e.input("Z", 0, Some("z"));
    e.input("K", CONTROL | SHIFT, None);
    e.input("N", 0, None);
    check(&e, b"z");
    e.input("K", CONTROL, None);
    answer(&mut e, "a");
    e.input("Y", 0, None);
    assert_eq!(e.files.len(), 3);
    assert_eq!(e.file().label, "*scratch*");
    assert_eq!(e.files[e.panes[1].file].label, "b");
    assert_eq!(e.session.jumps, [(b, 0)]);
}

#[test]
fn quick_swap_is_per_pane_and_preserves_positions() {
    let mut e = editor(b"some text");
    e.input("End", 0, None);
    e.files.push(File::new(Document::scratch(), "test", false));
    e.input("I", CONTROL, None);
    answer(&mut e, "TEST");
    assert_eq!(e.file().label, "test");
    e.input("BackwardSlash", ALT, None);
    assert_eq!(cursor(&e), 9);
    e.input("BackwardSlash", ALT, None);
    assert_eq!(e.file().label, "test");
}

#[test]
fn closing_pending_syntax_job_does_not_retarget_it() {
    let mut e = editor(b"");
    for name in ["a", "b"] {
        let mut f = File::new(Document::scratch(), name, false);
        f.code = true;
        f.doc.buffer = Buffer::new(format!("struct {name} {{}};").into_bytes());
        e.files.push(f);
    }
    e.poll();
    let first = e.files[2].id;
    e.kill(first, false).unwrap();
    for _ in 0..100 {
        e.poll();
        if e.files[2].indexed.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2))
    }
    assert_eq!(e.files[2].syntax.symbols[0].name, b"b")
}

#[test]
fn background_index_drains_without_waiting_for_file_checks_or_redrawing() {
    let mut e = editor(b"");
    for i in 0..24 {
        let mut f = File::new(Document::scratch(), "code", false);
        f.doc.buffer = Buffer::new(format!("struct Item{i} {{}};").into_bytes());
        f.code = true;
        e.files.push(f);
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
    assert!(
        e.files
            .iter()
            .skip(2)
            .all(|f| f.indexed == Some(f.doc.buffer.revision()))
    );
    assert_eq!(e.files[25].syntax.symbols[0].name, b"Item23");
}
