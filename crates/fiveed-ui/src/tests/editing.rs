use super::*;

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

#[test]
fn notepad_selection_replacement_and_deletion_are_single_edits() {
    let mut e = editor(b"hello");
    e.run(SetModeToNotepadLike).unwrap();
    e.input("Right", SHIFT, None);
    e.input("Right", SHIFT, None);
    assert_eq!(e.file().views[0].selection(), Some(0..2));
    e.input("X", SHIFT, Some("X"));
    check(&e, b"Xllo");
    e.input("Z", CONTROL, None);
    check(&e, b"hello");
    e.input("Home", 0, None);
    e.input("End", SHIFT, None);
    e.input("Backspace", 0, None);
    check(&e, b"");
    e.input("Z", CONTROL, None);
    check(&e, b"hello");
    e.input("End", 0, None);
    e.input("Home", SHIFT, None);
    e.accept_selection("paste".into());
    e.input("V", CONTROL, None);
    check(&e, b"paste");
    e.input("Left", 0, None);
    assert!(e.file().views[0].selection().is_none())
}

#[test]
fn mouse_drag_selects_until_release() {
    let mut e = editor(b"abcde");
    e.run(SetModeToNotepadLike).unwrap();
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 43, 1024, 640));
    e.click(55, 90, 10, 20);
    assert!(e.drag(85, 90, 10, 20));
    e.end_drag();
    assert!(!e.drag(95, 90, 10, 20));
    e.input("C", CONTROL, None);
    assert_eq!(e.take_selection().unwrap(), "abc");
    e.run(SetModeToOriginal).unwrap();
    e.input("Space", CONTROL, None);
    e.input("Right", 0, None);
    e.input("X", 0, Some("x"));
    check(&e, b"abcdxe");
}

#[test]
fn scope_selection_uses_the_lexer_and_deletes_only_matched_braces() {
    let initial = br#"void f(){ if(a){x();} /* } */ const char* s="{"; }"#;
    let mut e = editor(initial);
    e.files[0].code = true;
    e.files[0].views[0].cursor = initial.iter().position(|&c| c == b'x').unwrap();
    e.input("LeftBracket", ALT, None);
    let range = e.file().views[0].selection().unwrap();
    assert_eq!(&initial[range], b"{x();}");
    e.input("Minus", ALT, None);
    check(&e, br#"void f(){ if(a)x(); /* } */ const char* s="{"; }"#);
    e.input("Z", CONTROL, None);
    check(&e, initial);
    e.input("LeftBracket", ALT | SHIFT, None);
    assert_eq!(e.file().views[0].selection(), Some(8..initial.len()))
}

#[test]
fn indentation_ignores_literal_and_comment_delimiters() {
    let original = b"int f(){\r\n// }\r\nif(x){\r\nputs(\"}\");\r\n}\r\n}\r\n";
    let mut e = editor(original);
    e.files[0].code = true;
    e.run(SelectAll).unwrap();
    e.input("Tab", CONTROL, None);
    check(
        &e,
        b"int f(){\r\n    // }\r\n    if(x){\r\n        puts(\"}\");\r\n    }\r\n}\r\n",
    );
    e.run(Undo).unwrap();
    check(&e, original)
}

#[test]
fn completion_cycles_nearest_first_before_visiting_other_buffers() {
    let mut e = editor(b"alpha alpine al");
    e.files[0].code = true;
    let mut extra = File::new(Document::scratch(), "test", false);
    extra.doc.buffer = Buffer::new(b"alpha algebra".to_vec());
    e.files.push(extra);
    e.run(GotoEndOfFile).unwrap();
    for word in ["alpine", "alpha", "algebra", "al"] {
        e.input("Tab", 0, None);
        check(&e, format!("alpha alpine {word}").as_bytes())
    }
    e.input("Tab", CONTROL | SHIFT, None);
    answer(&mut e, "geb");
    check(&e, b"alpha alpine algebra")
}

#[test]
fn snippets_obey_the_buffers_line_endings_and_undo_as_one_edit() {
    let mut e = editor(b"\r\n");
    e.input("J", CONTROL, None);
    answer(&mut e, "if");
    check(&e, b"if (){\r\n    \r\n}\r\n\r\n");
    assert_eq!(cursor(&e), 4);
    assert_eq!(e.file().views[0].mark, Some(12));
    e.input("Z", CONTROL, None);
    check(&e, b"\r\n")
}

#[test]
fn global_history_orders_independent_edits_and_groups_replacements() {
    let mut e = editor(b"x");
    e.files.push(File::new(Document::scratch(), "other", false));
    e.files[2].change(0, 0..0, b"x");
    e.files[0].change(0, 1..1, b"!");
    e.run(ReplaceInAllBuffers).unwrap();
    answer(&mut e, "x");
    answer(&mut e, "new");
    let pair = |e: &Editor, left: &[u8], right: &[u8]| {
        assert_eq!(e.files[0].doc.buffer.bytes().as_ref(), left);
        assert_eq!(e.files[2].doc.buffer.bytes().as_ref(), right);
    };
    pair(&e, b"new!", b"new");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x!", b"x");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x", b"x");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x", b"");
    assert_eq!(e.file().label, "other");
    for _ in 0..3 {
        e.run(RedoAllBuffers).unwrap();
    }
    pair(&e, b"new!", b"new");
}

#[test]
fn layout_punctuation_reindents_typed_code() {
    let mut e = editor(b"int f() {\n        x");
    e.files[0].code = true;
    e.run(GotoEndOfFile).unwrap();
    e.input("Semicolon", 0, Some(";"));
    check(&e, b"int f() {\n    x;");
    assert_eq!(cursor(&e), e.buffer().len());
    e.input("Return", 0, None);
    e.input("BraceRight", SHIFT, Some("}"));
    check(&e, b"int f() {\n    x;\n}");
    // Plain words leave the indentation alone.
    let mut e = editor(b"{\n        x");
    e.files[0].code = true;
    e.run(GotoEndOfFile).unwrap();
    e.input("Y", 0, Some("y"));
    check(&e, b"{\n        xy");
}

#[test]
fn toggled_wrap_moves_by_visual_rows() {
    let mut e = editor(b"alpha beta gamma delta\nnext");
    e.panes[0].cols = 12;
    // *scratch* follows enable_output_wrapping, which is off by default.
    e.input("Down", 0, None);
    assert_eq!(cursor(&e), 23);
    e.run(GotoBeginningOfFile).unwrap();
    e.run(ToggleLineWrap).unwrap();
    e.run(MoveRight).unwrap();
    e.run(MoveRight).unwrap();
    e.input("Down", 0, None);
    assert_eq!(cursor(&e), 13);
    e.input("Down", 0, None);
    assert_eq!(cursor(&e), 25);
    e.input("Up", 0, None);
    e.input("Up", 0, None);
    assert_eq!(cursor(&e), 2);
    e.run(ToggleLineWrap).unwrap();
    e.input("Down", 0, None);
    assert_eq!(cursor(&e), 25);
}

#[test]
fn virtual_whitespace_indents_code_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.cpp");
    std::fs::write(&path, b"int f() {\nreturn 1;\n}\n").unwrap();
    let cfg = Config::parse(
        "enable_virtual_whitespace = true;\nautomatically_indent_text_on_save = true;\ntreat_as_code = \".cpp\";",
    )
    .unwrap();
    let bindings = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
    let mut e = Editor::new(&cfg, Bindings::load(&bindings).0, Config::default(), "");
    e.open(&path, Some(0)).unwrap();
    e.refresh_indents();
    assert_eq!(e.file().indents.as_ref().unwrap().1, [0, 4, 0, 0]);
    e.run(Save).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"int f() {\n    return 1;\n}\n"
    );
    e.run(ToggleVirtualWhitespace).unwrap();
    assert!(e.file().indents.is_none());
}

#[test]
fn large_files_get_indents_from_the_worker_not_the_event_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.cpp");
    let text = "void f() {\nif (x) {\nint y;\n}\n}\n".repeat(6000);
    assert!(text.len() > 128 << 10);
    std::fs::write(&path, &text).unwrap();
    let cfg =
        Config::parse("enable_virtual_whitespace = true;\ntreat_as_code = \".cpp\";").unwrap();
    let bindings = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
    let mut e = Editor::new(&cfg, Bindings::load(&bindings).0, Config::default(), "");
    e.open(&path, Some(0)).unwrap();
    let id = e.panes[0].file;
    let exact = |e: &Editor| {
        let f = &e.files[id];
        let b = &f.doc.buffer;
        let tokens = fiveed_syntax::Lexer::new(&b.bytes()).collect::<Vec<_>>();
        code::indent_columns(
            b,
            &tokens,
            b.line_count() - 1,
            e.view.regular_indent.max(1),
            e.view.tab,
        )
        .into_iter()
        .map(|(cols, _)| cols)
        .collect::<Vec<_>>()
    };
    let wait = |e: &mut Editor| {
        for _ in 0..5000 {
            e.refresh_indents();
            e.poll_index();
            if !e.files[id].indents_stale((e.view.regular_indent.max(1), e.view.tab)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("no indents from the worker");
    };
    // The first drawing leaves the columns to the worker.
    e.refresh_indents();
    assert!(e.files[id].indents.is_none() && e.indexing());
    wait(&mut e);
    assert_eq!(e.files[id].indents.as_ref().unwrap().1, exact(&e));
    // An edit keeps the old columns until the worker catches up.
    e.insert(b"// new line\n");
    let old = e.files[id].indents.as_ref().unwrap().0;
    e.refresh_indents();
    assert_eq!(e.files[id].indents.as_ref().unwrap().0, old);
    assert!(e.indexing());
    wait(&mut e);
    assert_eq!(e.files[id].indents.as_ref().unwrap().1, exact(&e));
    // New settings are computed with the new width.
    e.view.regular_indent = 2;
    e.refresh_indents();
    assert!(e.indexing());
    wait(&mut e);
    assert_eq!(e.files[id].indents_for.0, 2);
    assert_eq!(e.files[id].indents.as_ref().unwrap().1, exact(&e));
    assert!(e.files[id].indents.as_ref().unwrap().1.contains(&2));
}

#[test]
fn replacing_a_long_selection_does_not_reindent_unselected_lines() {
    let mut e = editor(b"{\n    long_identifier\n        untouched();\n}");
    e.session.notepad = true;
    e.files[0].code = true;
    e.files[0].views[0] = View {
        cursor: 21,
        mark: Some(6),
    };
    e.input("Semicolon", 0, Some(";"));
    check(&e, b"{\n    ;\n        untouched();\n}");
}

#[test]
fn nested_alignment_counts_tabs_and_utf8_from_the_same_origin() {
    let mut e = editor("f(\tπ[\t(\nx".as_bytes());
    e.files[0].code = true;
    e.run(AutoIndentWholeFile).unwrap();
    check(&e, "f(\tπ[\t(\n         x".as_bytes());
}
