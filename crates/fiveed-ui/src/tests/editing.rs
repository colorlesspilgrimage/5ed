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
    mark_code(&mut e);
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
    mark_code(&mut e);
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
    assert_eq!(selection(&e), Some(0..2));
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
    assert!(selection(&e).is_none())
}

#[test]
fn mouse_drag_selects_until_release() {
    let mut e = editor(b"abcde");
    e.run(SetModeToNotepadLike).unwrap();
    arrange(&mut e, fiveed_render::Rect::new(0, 43, 1024, 640));
    e.click(55, 95, 10, 20, 16);
    assert!(e.drag(85, 95, 10, 20));
    e.end_drag();
    assert!(!e.drag(95, 95, 10, 20));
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
    mark_code(&mut e);
    let at = initial.iter().position(|&c| c == b'x').unwrap();
    set_view(&mut e, at, None);
    e.input("LeftBracket", ALT, None);
    let range = selection(&e).unwrap();
    assert_eq!(&initial[range], b"{x();}");
    e.input("Minus", ALT, None);
    check(&e, br#"void f(){ if(a)x(); /* } */ const char* s="{"; }"#);
    e.input("Z", CONTROL, None);
    check(&e, initial);
    e.input("LeftBracket", ALT | SHIFT, None);
    assert_eq!(selection(&e), Some(8..initial.len()))
}

#[test]
fn indentation_ignores_literal_and_comment_delimiters() {
    let original = b"int f(){\r\n// }\r\nif(x){\r\nputs(\"}\");\r\n}\r\n}\r\n";
    let mut e = editor(original);
    mark_code(&mut e);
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
    mark_code(&mut e);
    add_file(&mut e, "test", b"alpha algebra");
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
    assert_eq!(mark(&e), Some(12));
    e.input("Z", CONTROL, None);
    check(&e, b"\r\n")
}

#[test]
fn global_history_orders_independent_edits_and_groups_replacements() {
    let mut e = editor(b"x");
    add_file(&mut e, "other", b"");
    edit_file(&mut e, 2, 0, 0..0, b"x");
    edit_file(&mut e, 0, 0, 1..1, b"!");
    e.run(ReplaceInAllBuffers).unwrap();
    answer(&mut e, "x");
    answer(&mut e, "new");
    let pair = |e: &Editor, left: &[u8], right: &[u8]| {
        assert_eq!(file_bytes(e, 0).as_ref(), left);
        assert_eq!(file_bytes(e, 2).as_ref(), right);
    };
    pair(&e, b"new!", b"new");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x!", b"x");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x", b"x");
    e.run(UndoAllBuffers).unwrap();
    pair(&e, b"x", b"");
    assert_eq!(active_label(&e), "other");
    for _ in 0..3 {
        e.run(RedoAllBuffers).unwrap();
    }
    pair(&e, b"new!", b"new");
}

#[test]
fn layout_punctuation_reindents_typed_code() {
    let mut e = editor(b"int f() {\n        x");
    mark_code(&mut e);
    e.run(GotoEndOfFile).unwrap();
    e.input("Semicolon", 0, Some(";"));
    check(&e, b"int f() {\n    x;");
    assert_eq!(cursor(&e), e.buffer().len());
    e.input("Return", 0, None);
    e.input("BraceRight", SHIFT, Some("}"));
    check(&e, b"int f() {\n    x;\n}");
    // Plain words leave the indentation alone.
    let mut e = editor(b"{\n        x");
    mark_code(&mut e);
    e.run(GotoEndOfFile).unwrap();
    e.input("Y", 0, Some("y"));
    check(&e, b"{\n        xy");
}

#[test]
fn toggled_wrap_moves_by_visual_rows() {
    let mut e = editor(b"alpha beta gamma delta\nnext");
    set_pane_cols(&mut e, 0, 12);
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
    assert_eq!(active_indent_cols(&e).unwrap(), [0, 4, 0, 0]);
    e.run(Save).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"int f() {\n    return 1;\n}\n"
    );
    e.run(ToggleVirtualWhitespace).unwrap();
    assert!(active_indent_cols(&e).is_none());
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
    let id = pane_file(&e, 0);
    let exact = |e: &Editor| {
        let b = file_buffer_of(e, id);
        let tokens = fiveed_syntax::Lexer::new(&b.bytes()).collect::<Vec<_>>();
        code::indent_columns(
            b,
            &tokens,
            b.line_count() - 1,
            regular_indent(e).max(1),
            tab_width(e),
        )
        .into_iter()
        .map(|(cols, _)| cols)
        .collect::<Vec<_>>()
    };
    let wait = |e: &mut Editor| {
        for _ in 0..5000 {
            e.refresh_indents();
            e.poll_index();
            if !indents_stale_of(e, id) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("no indents from the worker");
    };
    // The first drawing leaves the columns to the worker.
    e.refresh_indents();
    assert!(indent_cols_of(&e, id).is_none() && e.indexing());
    wait(&mut e);
    assert_eq!(indent_cols_of(&e, id).unwrap(), exact(&e));
    // An edit keeps the old columns until the worker catches up.
    e.input("", 0, Some("// new line\n"));
    let old = indent_revision_of(&e, id).unwrap();
    e.refresh_indents();
    assert_eq!(indent_revision_of(&e, id).unwrap(), old);
    assert!(e.indexing());
    wait(&mut e);
    assert_eq!(indent_cols_of(&e, id).unwrap(), exact(&e));
    // New settings are computed with the new width.
    set_regular_indent(&mut e, 2);
    e.refresh_indents();
    assert!(e.indexing());
    wait(&mut e);
    assert_eq!(indents_width_of(&e, id), 2);
    assert_eq!(indent_cols_of(&e, id).unwrap(), exact(&e));
    assert!(indent_cols_of(&e, id).unwrap().contains(&2));
}

#[test]
fn replacing_a_long_selection_does_not_reindent_unselected_lines() {
    let mut e = editor(b"{\n    long_identifier\n        untouched();\n}");
    e.run(SetModeToNotepadLike).unwrap();
    mark_code(&mut e);
    set_view(&mut e, 21, Some(6));
    e.input("Semicolon", 0, Some(";"));
    check(&e, b"{\n    ;\n        untouched();\n}");
}

#[test]
fn nested_alignment_counts_tabs_and_utf8_from_the_same_origin() {
    let mut e = editor("f(\tπ[\t(\nx".as_bytes());
    mark_code(&mut e);
    e.run(AutoIndentWholeFile).unwrap();
    check(&e, "f(\tπ[\t(\n         x".as_bytes());
}
