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
/// Poll, then wait for the reader thread and apply what it found.
fn settle(e: &mut Editor) {
    e.poll();
    for _ in 0..5000 {
        if !e.reading() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        e.poll_index();
    }
    panic!("disk read did not finish");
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
    e.files.push(File::new(Document::scratch(), "a", false));
    e.files.push(File::new(Document::scratch(), "b", false));
    e.show(0, 2);
    e.show(1, 3);
    e.jumps = vec![(2, 0), (3, 0)];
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
    assert_eq!(e.jumps, [(2, 0)]);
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
fn external_change_is_read_off_thread_and_applied_by_poll_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.cpp");
    std::fs::write(&path, "struct A {};\n").unwrap();
    let mut e = editor(b"");
    e.build.directory = dir.path().into();
    e.open(&path, Some(0)).unwrap();
    settle(&mut e);
    let id = e.panes[0].file;
    assert!(e.indexing() || e.files[id].indexed.is_some());
    for _ in 0..500 {
        if e.files[id].indexed == Some(e.files[id].doc.buffer.revision()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        e.poll_index();
    }
    assert!(!e.reading());
    std::fs::write(&path, "struct BB {};\n").unwrap();
    // The poll only starts the read; nothing is applied on this thread yet.
    e.poll();
    assert!(e.reading() && e.indexing());
    let mut applied = false;
    for _ in 0..5000 {
        std::thread::sleep(std::time::Duration::from_millis(1));
        if e.poll_index() {
            applied = true;
            break;
        }
    }
    assert!(applied);
    assert_eq!(e.files[id].doc.buffer.bytes().as_ref(), b"struct BB {};\n");
    assert!(!e.reading() && !e.files[id].doc.buffer.is_dirty());
    // The reload frame leaves the index snapshot for the next call.
    assert!(e.files[id].pending.is_none() && e.indexing());
    for _ in 0..500 {
        if !e.indexing() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        e.poll_index();
    }
    assert_eq!(e.files[id].syntax.symbols[0].name, b"BB");
    // A read for a file closed meanwhile is dropped.
    std::fs::write(&path, "struct CCC {};\n").unwrap();
    e.poll();
    assert!(e.reading());
    e.kill(id, false).unwrap();
    assert!(!e.reading());
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(1));
        e.poll_index();
    }
    assert!(!e.indexing());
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
    e.kill(2, false).unwrap();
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
fn splits_keep_independent_views_and_fill_the_parent() {
    use fiveed_render::Rect;
    let mut e = editor(b"one\ntwo\nthree");
    e.run(SeekEndOfLine).unwrap();
    e.run(OpenPanelHsplit).unwrap();
    e.run(ChangeActivePanel).unwrap();
    e.run(GotoEndOfFile).unwrap();
    e.run(OpenPanelVsplit).unwrap();
    let area = Rect::new(0, 43, 1001, 603);
    e.layout.arrange(&mut e.panes, area);
    assert_eq!(e.panel_at(1, 42), None);
    assert_eq!(e.panel_at(2, 43), Some(0));
    assert_eq!(e.panel_at(249, 344), Some(1));
    assert_eq!(e.panel_at(250, 344), Some(2));
    assert_eq!(e.panel_at(1000, 645), Some(3));
    assert_eq!(
        e.panes
            .iter()
            .map(|p| {
                let r = p.rect.unwrap();
                r.w * r.h
            })
            .sum::<i32>(),
        area.w * area.h
    );
    e.run(ChangeActivePanelBackwards).unwrap();
    assert_eq!(cursor(&e), 3);
    e.run(ClosePanel).unwrap();
    assert_eq!(cursor(&e), 13);
    assert_eq!(e.panes.len(), 3);
    e.layout.arrange(&mut e.panes, area);
    assert_eq!(e.panel_at(250, 43), Some(1));
    e.run(SwapPanels).unwrap();
    assert_eq!(cursor(&e), 13);
    assert_eq!(e.active, 1);
    e.run(ChangeActivePanel).unwrap();
    assert_eq!(e.file().label, "*messages*");
}
#[test]
fn split_limit_and_last_panel_are_stable() {
    let mut e = editor(b"a");
    for i in 2..layout::LIMIT {
        e.run(if i % 2 == 0 {
            OpenPanelHsplit
        } else {
            OpenPanelVsplit
        })
        .unwrap()
    }
    assert!(e.run(OpenPanelHsplit).is_err());
    for _ in 0..layout::LIMIT {
        e.run(ClosePanel).unwrap()
    }
    assert_eq!(e.panes.len(), 1);
    e.run(ViewBufferOtherPanel).unwrap();
    assert_eq!(e.panes.len(), 2);
    assert_eq!(e.panes[1].file, e.panes[0].file);
}
#[test]
fn pointer_scroll_and_click_target_the_nested_pane() {
    let mut e = editor(b"one\ntwo\nthree");
    e.run(OpenPanelHsplit).unwrap();
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 43, 1024, 640));
    e.wheel(150, 450, -1);
    assert_eq!(e.panes[0].top, 0);
    assert_eq!(e.panes[1].top, 1);
    e.click(60, 407, 10, 20);
    assert_eq!(e.active, 1);
    assert_eq!(cursor(&e), 4);
    e.input("B", ALT, None);
    assert!(e.panes[1].hide_bar);
    assert!(!e.panes[0].hide_bar)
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
fn shipped_theme_switch_and_animation_idle() {
    use std::time::Duration;
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert_eq!(e.themes.entries.len(), 15);
    assert_eq!(e.themes.current, "theme-command-deck");
    assert_eq!(e.animation_period(Duration::ZERO), None);
    e.run(ThemeLister).unwrap();
    answer(&mut e, "NaVy");
    assert_eq!(e.themes.current, "theme-navy");
    assert!(e.animation_period(Duration::ZERO).is_some());
    assert!(e.animation_period(Duration::from_secs(120)).is_none());
    e.run(ClearAllThemes).unwrap();
    assert!(e.themes.entries.is_empty());
    e.run(LoadThemesDefaultFolder).unwrap();
    assert_eq!(e.themes.entries.len(), 15);
}

#[test]
fn custom_theme_wins_and_failed_reload_keeps_colors_and_clean_messages() {
    use std::fs;
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("themes");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("theme-command-deck.5ed");
    fs::write(&file, "defcolor_back = 0xFF123456;").unwrap();
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        temp.path().to_owned(),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert_eq!(e.theme.number("defcolor_back"), Some(0xff123456));
    fs::write(&file, "version(2); defcolor_back = 0xff112233;").unwrap();
    assert!(e.poll());
    assert!(!e.poll());
    assert_eq!(e.theme.number("defcolor_back"), Some(0xff123456));
    let messages = &e.files[1].doc.buffer;
    assert!(!messages.is_dirty());
    assert!(messages.find(b"version 2", 0, false).is_some());
    fs::write(&file, "defcolor_back = 0xFFAABBCC;").unwrap();
    assert!(e.poll());
    assert_eq!(e.theme.number("defcolor_back"), Some(0xffaabbcc));
    e.close();
    assert!(e.quit)
}

#[test]
fn search_list_uses_word_boundaries_and_tracks_edits() {
    let mut e = editor(b"notfound found Found\nfound\n");
    e.input("F", CONTROL | SHIFT, None);
    answer(&mut e, "found");
    let list = e.jump_list.unwrap();
    assert_eq!(e.files[list].label, "*search*");
    assert_eq!(e.files[list].list.hits.len(), 2);
    e.input("", 0, Some("prefix\n"));
    e.input("M", ALT | SHIFT, None);
    assert_eq!(cursor(&e), 16);
    e.input("N", ALT, None);
    assert_eq!(cursor(&e), 28);
    e.input("Z", CONTROL, None);
    e.input("N", ALT | SHIFT, None);
    assert_eq!(cursor(&e), 9);
    e.input("F", ALT, None);
    answer(&mut e, "Found");
    assert_eq!(e.files[list].list.hits.len(), 4);
    e.input("Comma", CONTROL, None);
    e.input("Down", 0, None);
    e.input("Return", 0, None);
    assert_eq!(e.active, 0);
    assert_eq!(cursor(&e), 9);
    e.input("Comma", CONTROL, None);
    e.input("Down", 0, None);
    e.input("Return", SHIFT, None);
    assert_eq!(e.active, 1);
    assert_eq!(cursor(&e), 15)
}
#[test]
fn definition_picker_distinguishes_declarations_and_types() {
    let mut e = editor(b"typedef int Score;\nvoid proto();\nvoid run(){}\n");
    e.files[0].code = true;
    e.input("I", CONTROL | SHIFT, None);
    assert_eq!(e.jump_choices("").len(), 2);
    answer(&mut e, "declaration");
    assert_eq!(cursor(&e), 24);
    e.run(JumpToDefinition).unwrap();
    assert_eq!(e.jump_choices("").len(), 2);
    answer(&mut e, "Score");
    assert_eq!(cursor(&e), 12);
    e.run(JumpToLastPoint).unwrap();
    assert_eq!(cursor(&e), 24)
}
#[test]
fn search_opens_other_file_again_after_close() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.c");
    std::fs::write(&path, b"int thing;").unwrap();
    let mut e = editor(b"");
    e.open(&path, None).unwrap();
    e.run(ListAllLocations).unwrap();
    answer(&mut e, "thing");
    e.kill(2, false).unwrap();
    e.run(GotoFirstJump).unwrap();
    assert_eq!(e.file().doc.path(), Some(path.as_path()));
    assert_eq!(cursor(&e), 4);
    e.run(JumpToLastPoint).unwrap();
    assert_eq!(e.file().label, "*scratch*")
}
#[test]
fn compiler_jump_follows_inserted_text_and_ignores_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.c");
    std::fs::write(&path, b"one\ntwo\nthree\n").unwrap();
    let mut e = editor(b"");
    e.open(&path, Some(0)).unwrap();
    e.files
        .push(File::new(Document::scratch(), "*build*", true));
    e.jump_list = Some(3);
    for (i, kind) in ["error", "note", "warning"].iter().enumerate() {
        let d = fiveed_project::Diagnostic::parse(&format!(
            "{}:{}:2: {kind}: example",
            path.display(),
            i + 1
        ))
        .unwrap();
        let h = navigation::Hit::diagnostic(i, d, &mut e.files, 4);
        e.files[3].list.hits.push(h);
    }
    e.input("", 0, Some("new\n"));
    e.run(GotoFirstJump).unwrap();
    assert_eq!(cursor(&e), 5);
    e.run(GotoNextJump).unwrap();
    assert_eq!(cursor(&e), 13);
    e.run(GotoPrevJumpNoSkips).unwrap();
    assert_eq!(cursor(&e), 9);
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
fn code_commands_obey_extensions_skip_directory_links_and_keep_dirty_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = editor(b"");
    e.user_directory = Some(dir.path().join("cfg"));
    e.run(GoToUserDirectory).unwrap();
    e.run(MakeDirectoryQuery).unwrap();
    answer(&mut e, "sub");
    let root = dir.path().join("cfg");
    for name in ["test.rs", "other.cpp", ".hidden.rs", "sub/more.rs"] {
        std::fs::write(root.join(name), "x").unwrap();
    }
    std::os::unix::fs::symlink(&root, root.join("sub/link")).unwrap();
    e.extensions = ".rs".into();
    e.run(OpenAllCode).unwrap();
    assert_eq!(e.files.len(), 3);
    assert_eq!(e.files[2].label, "test.rs");
    e.files[2].change(0, 0..1, b"mine");
    e.run(OpenAllCodeRecursive).unwrap();
    assert_eq!(e.files.len(), 4);
    assert_eq!(e.files[3].label, "more.rs");
    e.run(CloseAllCode).unwrap();
    assert_eq!(e.files.len(), 3);
    assert_eq!(e.files[2].doc.buffer.bytes().as_ref(), b"mine");
}
#[test]
fn scratch_save_rename_and_delete_require_a_fresh_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut e = editor(b"data");
    e.build.directory = root.into();
    e.run(SaveToQuery).unwrap();
    answer(&mut e, "one");
    assert_eq!(e.panes[0].file, 2);
    assert!(e.files[0].doc.path().is_none());
    std::fs::write(root.join("taken"), "safe").unwrap();
    e.run(RenameFileQuery).unwrap();
    answer(&mut e, "taken");
    assert_eq!(std::fs::read(root.join("taken")).unwrap(), b"safe");
    assert_eq!(e.file().label, "one");
    e.insert(b"new ");
    e.run(RenameFileQuery).unwrap();
    answer(&mut e, "two.cpp");
    assert!(!root.join("one").exists());
    assert!(e.file().code);
    assert_eq!(std::fs::read(root.join("two.cpp")).unwrap(), b"new data");
    e.run(DeleteFileQuery).unwrap();
    e.input("Y", CONTROL, None);
    assert!(root.join("two.cpp").is_file());
    e.run(DeleteFileQuery).unwrap();
    std::fs::write(root.join("two.cpp"), "external change").unwrap();
    e.poll();
    e.input("Y", 0, None);
    assert_eq!(
        std::fs::read(root.join("two.cpp")).unwrap(),
        b"external change"
    );
    settle(&mut e);
    check(&e, b"external change");
    e.run(DeleteFileQuery).unwrap();
    e.input("Y", 0, None);
    assert!(!root.join("two.cpp").exists());
    assert_eq!(e.files.len(), 2);
}
#[test]
fn macros_cannot_confirm_file_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    std::fs::write(&path, b"abc").unwrap();
    let mut e = editor(b"");
    e.open(&path, Some(0)).unwrap();
    e.run(KeyboardMacroStartRecording).unwrap();
    e.input("X", ALT, None);
    answer(&mut e, "delete_file_query");
    e.input("N", 0, None);
    e.input("Y", 0, Some("y"));
    e.run(KeyboardMacroFinishRecording).unwrap();
    e.run(KeyboardMacroReplay).unwrap();
    assert_eq!(e.prompt.as_ref().unwrap().cmd, DeleteFileQuery);
    assert!(path.exists());
}

#[test]
fn ending_commands_apply_on_save_and_control_newlines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed");
    std::fs::write(&path, b"first\nsecond\r\n").unwrap();
    let mut e = editor(b"");
    e.open(&path, Some(0)).unwrap();
    e.run(SetEolModeToCrlf).unwrap();
    check(&e, b"first\nsecond\r\n");
    e.run(Save).unwrap();
    check(&e, b"first\r\nsecond\r\n");
    assert_eq!(std::fs::read(&path).unwrap(), b"first\r\nsecond\r\n");
    e.run(Undo).unwrap();
    check(&e, b"first\nsecond\r\n");
    e.run(SetEolModeToBinary).unwrap();
    e.run(SaveAllDirtyBuffers).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"first\nsecond\r\n");
    e.run(SetEolModeFromContents).unwrap();
    e.run(Save).unwrap();
    check(&e, b"first\nsecond\n");
    e.run(SetEolModeToCrlf).unwrap();
    e.input("Return", 0, None);
    check(&e, b"\r\nfirst\nsecond\n");
    e.run(SetEolModeToLf).unwrap();
    e.run(SaveAllDirtyBuffers).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"\nfirst\nsecond\n");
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
        e.files[2..]
            .iter()
            .all(|f| f.indexed == Some(f.doc.buffer.revision()))
    );
    assert_eq!(e.files[25].syntax.symbols[0].name, b"Item23");
}

#[test]
fn drag_nested_dividers_without_changing_focus_or_text() {
    let mut e = editor(b"abcdef");
    e.run(OpenPanelHsplit).unwrap();
    let rect = fiveed_render::Rect::new(0, 40, 1000, 600);
    e.layout.arrange(&mut e.panes, rect);
    assert_eq!(e.divider_direction(222, 339), Some(false));
    e.click(222, 339, 10, 20);
    assert!(e.drag(222, 189, 10, 20));
    e.end_drag();
    e.layout.arrange(&mut e.panes, rect);
    assert_eq!(e.panes[1].rect.unwrap().y, 190);
    assert_eq!(e.divider_direction(500, 350), Some(true));
    e.click(500, 350, 10, 20);
    e.drag(750, 350, 10, 20);
    e.end_drag();
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 40, 800, 400));
    assert_eq!(e.panes[0].rect.unwrap().w, 600);
    assert_eq!(e.panes[1].rect.unwrap().h, 300);
    assert_eq!(e.active, 0);
    assert_eq!(cursor(&e), 0);
    assert!(e.file().views[0].mark.is_none());
    assert!(!e.drag(0, 0, 10, 20));
    e.run(CommandLister).unwrap();
    assert_eq!(e.divider_direction(600, 60), None);
}

#[test]
fn scrollbar_tracks_the_visible_range_and_releases() {
    let mut e = editor(&b"test\n".repeat(99));
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 0, 1000, 471));
    e.panes[0].metrics = Some((10, 20));
    e.run(ShowScrollbar).unwrap();
    e.click(490, 50, 10, 20);
    assert!(e.drag(490, 500, 10, 20));
    assert_eq!(e.panes[0].top, 80);
    assert_eq!(cursor(&e), 0);
    e.end_drag();
    assert!(!e.drag(490, 60, 10, 20));
    e.run(HideScrollbar).unwrap();
    assert!(e.panes[0].scrollbar(100).is_none());
}
#[test]
fn file_zoom_is_independent_and_pointer_hits_use_pane_metrics() {
    let mut e = editor(b"abcdef");
    e.run(SetFaceSize).unwrap();
    answer(&mut e, "16");
    e.run(SetFaceSizeThisBuffer).unwrap();
    answer(&mut e, "24");
    e.run(IncreaseFaceSize).unwrap();
    assert_eq!(e.file().font_size, Some(25));
    assert_eq!(e.font_size, 16);
    e.layout
        .arrange(&mut e.panes, fiveed_render::Rect::new(0, 0, 800, 480));
    e.panes[0].metrics = Some((16, 24));
    e.click(98, 55, 8, 12);
    assert_eq!(cursor(&e), 2);
    e.end_drag();
    e.run(ChangeActivePanel).unwrap();
    e.run(DecreaseFaceSize).unwrap();
    assert_eq!(e.font_size, 15);
    assert_eq!(e.files[0].font_size, Some(25));
    e.run(ToggleFpsMeter).unwrap();
    assert!(e.animation_period(std::time::Duration::ZERO).is_some());
    e.run(ToggleFpsMeter).unwrap();
    assert!(e.animation_period(std::time::Duration::ZERO).is_none());
}
mod session;

#[test]
fn deck_labels() {
    assert_eq!(super::deck::counts(1, 1), "1 PANEL · 1 FILE");
    assert_eq!(super::deck::counts(2, 0), "2 PANELS · 0 FILES");
    assert_eq!(super::deck::tilde("/home/a/x", Some("/home/a/")), "~/x");
    assert_eq!(super::deck::tilde("/home/ab", Some("/home/a")), "/home/ab");
    assert_eq!(
        super::deck::file_kind(std::path::Path::new("a/b.cpp")).as_deref(),
        Some("C++")
    );
    assert_eq!(
        super::deck::file_kind(std::path::Path::new("Makefile")).as_deref(),
        Some("Make")
    );
    assert_eq!(
        super::hints::keycap("Comma", fiveed_config::CONTROL),
        "CTRL ,"
    );
    assert_eq!(
        super::hints::keycap("K", fiveed_config::CONTROL | fiveed_config::SHIFT),
        "CTRL SHIFT K"
    );
}

#[test]
fn cursor_animation_eases_like_5ed() {
    use cursor::ease;
    // Ease out (cubic), even, ease in and out (quadratic), as theme_ease in 5ed_draw.cpp.
    for curve in 0..3 {
        assert_eq!(ease(curve, -1.), 0.);
        assert_eq!(ease(curve, 0.), 0.);
        assert_eq!(ease(curve, 1.), 1.);
        assert_eq!(ease(curve, 2.), 1.);
    }
    assert!((ease(0, 0.5) - 0.875).abs() < 1e-6);
    assert!((ease(1, 0.25) - 0.25).abs() < 1e-6);
    assert!((ease(2, 0.25) - 0.125).abs() < 1e-6);
    assert!((ease(2, 0.75) - 0.875).abs() < 1e-6);
    // Out of range curves fall back to ease out after the theme clamps them.
    assert_eq!(ease(7, 0.5), ease(0, 0.5));
}
#[test]
fn cursor_glides_from_drawn_place_and_stops() {
    use fiveed_render::Rect;
    use std::time::{Duration, Instant};
    let ms = |n| Duration::from_millis(n);
    let at = |x| Rect::new(x, 20, 10, 20);
    let x = |r: Rect| (r.x, r.y, r.w, r.h);
    let mut c = cursor::Cursors::default();
    let t0 = Instant::now();
    c.frame(1);
    // The first frame and a still cursor rest at the target.
    assert_eq!(x(c.place(0, 5, at(100), 100, 1, t0)), x(at(100)));
    c.frame(1);
    assert_eq!(x(c.place(0, 5, at(100), 100, 1, t0 + ms(10))), x(at(100)));
    // A new position glides evenly over 100 ms and asks for more frames meanwhile.
    c.frame(1);
    assert_eq!(x(c.place(0, 9, at(200), 100, 1, t0 + ms(20))), x(at(100)));
    c.frame(1);
    assert_eq!(x(c.place(0, 9, at(200), 100, 1, t0 + ms(70))), x(at(150)));
    assert!(c.running());
    // A move mid-way starts again from where the cursor was drawn.
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(70))), x(at(150)));
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(120))), x(at(75)));
    c.frame(1);
    assert_eq!(x(c.place(0, 3, at(0), 100, 1, t0 + ms(170))), x(at(0)));
    assert!(!c.running());
    // 0 ms jumps.
    c.frame(1);
    assert_eq!(x(c.place(0, 4, at(300), 0, 0, t0 + ms(171))), x(at(300)));
    assert!(!c.running());
    // Shapes: bar at the left, line under the character.
    let cell = Rect::new(10, 20, 9, 18);
    assert_eq!(x(cursor::shaped(cell, 0, 3)), (10, 20, 9, 18));
    assert_eq!(x(cursor::shaped(cell, 1, 3)), (10, 20, 3, 18));
    assert_eq!(x(cursor::shaped(cell, 2, 3)), (10, 35, 9, 3));
}

#[test]
fn listers_show_keycaps_matches_and_counts() {
    use menus::{keycap_text, matched_runs};
    assert_eq!(keycap_text("K", CONTROL | SHIFT), "CTRL SHIFT K");
    assert_eq!(keycap_text("Comma", CONTROL), "CTRL ,");
    assert_eq!(keycap_text("Backspace", 0), "BKSP");
    assert_eq!(
        matched_runs("list_all_buffers", "all*buf"),
        [
            ("list_", false),
            ("all", true),
            ("_", false),
            ("buf", true),
            ("fers", false)
        ]
    );
    assert_eq!(matched_runs("Kill", "x"), [("Kill", false)]);
    let mut e = editor(b"");
    e.run(CommandLister).unwrap();
    e.input("X", 0, Some("kill_buffer"));
    let menu = e.menu(e.prompt.as_ref().unwrap()).unwrap();
    assert_eq!(menu.total, Some(COMMANDS.len()));
    let row = menu.rows.iter().find(|r| r.text == "kill_buffer").unwrap();
    assert_eq!(row.key, "CTRL SHIFT K");
    assert!(!row.status.is_empty());
    e.input("Escape", 0, None);
    e.run(Search).unwrap();
    assert!(e.menu(e.prompt.as_ref().unwrap()).is_none());
}

#[test]
fn key_hints_follow_the_open_prompt() {
    let mut e = editor(b"");
    let editor_hints = e.key_hints();
    e.run(CommandLister).unwrap();
    let hint = |key: &str, label: &'static str, right: bool| (String::from(key), label, right);
    assert_eq!(
        e.key_hints().0,
        [
            hint("ENTER", "CHOOSE", false),
            hint("UP DOWN", "MOVE", false),
            hint("PGUP PGDN", "PAGE", false),
            hint("BKSP", "DELETE", false),
            hint("ESC", "CLOSE", true),
        ]
    );
    e.input("X", 0, Some("kill_buffer"));
    assert_eq!(e.key_hints().0.len(), 5, "typing keeps the lister hints");
    e.input("Escape", 0, None);
    assert!(e.prompt.is_none());
    e.run(Search).unwrap();
    assert_eq!(
        e.key_hints().0,
        [hint("ENTER", "OK", false), hint("ESC", "CANCEL", true)]
    );
    e.input("Escape", 0, None);
    assert_eq!(e.key_hints(), editor_hints);
}

#[test]
fn key_hints_parse_the_git_footer() {
    use super::hints::parse_git_footer;
    let hint = |key: &str, label: &'static str, right: bool| (String::from(key), label, right);
    assert_eq!(
        parse_git_footer("Tab lists   / filter   x menu   L log   ? keys   q close"),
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
    assert_eq!(
        parse_git_footer("STAGE   Space apply   a hunk   v range   Tab side   Esc back"),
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
    let (hints, note) =
        parse_git_footer("UNSTAGE   Space apply   a hunk   v range   Tab side   Esc back");
    assert_eq!(note.as_deref(), Some("UNSTAGE"));
    assert_eq!(hints.len(), 5);
}

#[test]
fn key_hints_follow_the_focused_git_panel() {
    let mut e = editor(b"");
    let dir = tempfile::tempdir().unwrap();
    e.build.directory = dir.path().into();
    e.run(GitOpen).unwrap();
    let hint = |key: &str, label: &'static str, right: bool| (String::from(key), label, right);
    assert_eq!(
        e.key_hints(),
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
    e.git.as_mut().unwrap().test_stage(false);
    assert_eq!(e.key_hints().1.as_deref(), Some("STAGE"));
    e.git.as_mut().unwrap().test_stage(true);
    assert_eq!(e.key_hints().1.as_deref(), Some("UNSTAGE"));
    e.git
        .as_mut()
        .unwrap()
        .test_confirm_prompt("Drop branch main?");
    let (hints, note) = e.key_hints();
    assert_eq!(note.as_deref(), Some("Drop branch main?"));
    assert_eq!(hints, [hint("ALT G", "CLOSE", true)]);
    let editor_hints = editor(b"").key_hints();
    e.input("Comma", CONTROL, None);
    assert!(!e.git.as_ref().unwrap().focus);
    assert_eq!(e.key_hints(), editor_hints);
}

#[test]
fn window_chrome_follows_the_theme() {
    let mut e = editor(b"");
    assert!(!e.window_chrome().framed);
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    let deck = e.window_chrome();
    assert!(deck.framed);
    assert_eq!(deck.ground, 0xff0d1215);
    assert_eq!(deck.ink, 0xffffb454);
    assert_eq!(deck.rule, 0x99ffb454);
    assert_eq!(deck.close, 0xffff8482);
    e.run(ThemeLister).unwrap();
    answer(&mut e, "navy");
    assert!(!e.window_chrome().framed);
}

fn agent_editor() -> Editor {
    let keys = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, _) = Bindings::load(&keys);
    let cfg = Config::parse(
        r#"agents={.one={.command="/bin/sh",.args={"-c","echo one; exec cat"}},.two={.command="/bin/sh",.args={"-c","echo two; exec cat"}}};"#,
    )
    .unwrap();
    Editor::new(&cfg, bindings, Config::default(), "")
}
fn wait_for(e: &mut Editor, pane: usize, text: &str) {
    let start = std::time::Instant::now();
    while !e
        .agents
        .session(pane)
        .unwrap()
        .screen()
        .contents()
        .contains(text)
    {
        e.poll_agents();
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{text}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5))
    }
}
#[test]
fn each_agent_session_has_its_own_pane() {
    let mut e = agent_editor();
    let n = e.panes.len();
    e.open_agent(0).unwrap();
    assert_eq!((e.panes.len(), e.active), (n + 1, 1));
    e.active = 0;
    e.open_agent(1).unwrap();
    // The second agent splits the editor pane and shows on its right.
    assert_eq!((e.panes.len(), e.active), (n + 2, 1));
    assert_eq!(e.agents.session(1).unwrap().name, "two");
    assert_eq!(e.agents.session(2).unwrap().name, "one");
    assert_eq!(e.agents.destination(e.panes.len()), Some(0));
    wait_for(&mut e, 1, "two");
    wait_for(&mut e, 2, "one");

    // Keys go to the session of the focused pane.
    e.input("A", 0, Some("typed"));
    e.input("Return", 0, None);
    wait_for(&mut e, 1, "typed");
    assert!(
        !e.agents
            .session(2)
            .unwrap()
            .screen()
            .contents()
            .contains("typed")
    );

    // Reopening a shown session focuses its pane without another split.
    e.open_agent(0).unwrap();
    assert_eq!((e.panes.len(), e.active), (n + 2, 2));

    // Closing one session closes its pane and leaves the other visible.
    e.run(AgentClose).unwrap();
    assert_eq!(e.panes.len(), n + 1);
    assert_eq!(e.agents.session(1).unwrap().name, "two");
    assert!(!e.agent_focused());
}
#[test]
fn a_hidden_session_returns_in_a_new_pane() {
    let mut e = agent_editor();
    while e.panes.len() > 1 {
        e.close_panel()
    }
    e.open_agent(0).unwrap();
    e.run(ChangeActivePanel).unwrap();
    assert!(!e.agent_focused());
    // Closing the agent's pane keeps the session running out of sight.
    e.active = 1;
    e.close_panel();
    assert_eq!(e.panes.len(), 1);
    assert!(e.agents.session(0).is_none());
    assert!(e.running_agent());
    e.open_agent(0).unwrap();
    assert_eq!((e.panes.len(), e.active), (2, 1));
    wait_for(&mut e, 1, "one");
    assert_eq!(e.agents.destination(2), Some(0));
    // Swapping panes carries the session along.
    e.swap_panels();
    assert_eq!(e.agents.session(0).unwrap().name, "one");
    assert_eq!(e.agents.destination(e.panes.len()), Some(1));
}

fn wait_active(e: &mut Editor, text: &str) {
    let pane = e.active;
    wait_for(e, pane, text)
}
const CELL: (i32, i32) = (10, 20);
/// A session that printed text and then waits, shown in a pane whose grid
/// starts at (100, 100).
fn select_editor(program: &str) -> Editor {
    let keys = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
    let (bindings, _) = Bindings::load(&keys);
    let cfg = Config::parse(&format!(
        r#"agents={{.s={{.command="/bin/sh",.args={{"-c","{program}; echo done; exec cat"}}}}}};"#
    ))
    .unwrap();
    let mut e = Editor::new(&cfg, bindings, Config::default(), "");
    e.open_agent(0).unwrap();
    wait_active(&mut e, "done");
    e.panes[e.active].rect = Some(fiveed_render::Rect::new(100, 100, 3000, 3000));
    e.agents.grid.push((e.active, [100, 100, CELL.0, CELL.1]));
    e
}
const TEXT: &str = "printf 'alpha beta gamma\\\\nsecond line\\\\nthird\\\\n'";
/// The pixel at the middle of a cell of the session grid.
fn at(col: i32, row: i32) -> (i32, i32) {
    (100 + col * CELL.0 + 3, 100 + row * CELL.1 + 3)
}
fn press(e: &mut Editor, cell: (i32, i32), now: std::time::Instant) -> bool {
    let (x, y) = at(cell.0, cell.1);
    e.agent_button_at(x, y, 0, true, now)
}
fn release(e: &mut Editor, cell: (i32, i32)) -> bool {
    let (x, y) = at(cell.0, cell.1);
    e.agent_button_at(x, y, 0, false, std::time::Instant::now())
}
fn drag_to(e: &mut Editor, cell: (i32, i32)) -> bool {
    let (x, y) = at(cell.0, cell.1);
    e.agent_motion(x, y)
}
fn copied(e: &mut Editor) -> String {
    e.run(AgentCopyScreen).unwrap();
    String::from_utf8(e.clipboard.top().to_vec()).unwrap()
}
fn after(t: std::time::Instant, ms: u64) -> std::time::Instant {
    t + std::time::Duration::from_millis(ms)
}
#[test]
fn dragging_in_an_agent_pane_selects_and_copies_text() {
    let mut e = select_editor(TEXT);
    let t = std::time::Instant::now();
    assert!(press(&mut e, (6, 0), t));
    assert!(drag_to(&mut e, (2, 1)));
    assert!(release(&mut e, (2, 1)));
    assert_eq!(copied(&mut e), "beta gamma\nsec");
    // Dragging backwards selects the same text.
    assert!(press(&mut e, (2, 1), after(t, 5000)));
    drag_to(&mut e, (6, 0));
    release(&mut e, (6, 0));
    assert_eq!(copied(&mut e), "beta gamma\nsec");
    // Motion past the last row and column stays inside the grid.
    press(&mut e, (6, 0), after(t, 9000));
    drag_to(&mut e, (500, 2));
    release(&mut e, (500, 2));
    assert_eq!(copied(&mut e), "beta gamma\nsecond line\nthird");
    // Motion without a selection goes nowhere.
    assert!(!drag_to(&mut e, (1, 1)));
    assert!(!release(&mut e, (1, 1)));
}
#[test]
fn double_click_selects_a_word_and_triple_click_the_line() {
    let mut e = select_editor(TEXT);
    let t = std::time::Instant::now();
    press(&mut e, (8, 0), t);
    release(&mut e, (8, 0));
    assert!(e.agents.session(e.active).unwrap().selection().is_none());
    press(&mut e, (8, 0), after(t, 100));
    release(&mut e, (8, 0));
    assert_eq!(copied(&mut e), "beta");
    press(&mut e, (8, 0), after(t, 200));
    release(&mut e, (8, 0));
    assert_eq!(copied(&mut e), "alpha beta gamma");
    // A slow click starts over, and a drag after the second goes by word.
    press(&mut e, (8, 0), after(t, 2000));
    release(&mut e, (8, 0));
    press(&mut e, (8, 0), after(t, 2100));
    drag_to(&mut e, (13, 0));
    release(&mut e, (13, 0));
    assert_eq!(copied(&mut e), "beta gamma");
}
#[test]
fn a_click_without_a_drag_and_typing_clear_the_selection() {
    let mut e = select_editor(TEXT);
    let t = std::time::Instant::now();
    let selection = |e: &Editor| e.agents.session(e.active).unwrap().selection();
    press(&mut e, (1, 0), t);
    release(&mut e, (1, 0));
    assert!(selection(&e).is_none());
    press(&mut e, (1, 0), after(t, 5000));
    drag_to(&mut e, (4, 0));
    release(&mut e, (4, 0));
    assert!(selection(&e).is_some());
    // A click elsewhere replaces it, and it then selects nothing.
    press(&mut e, (3, 2), after(t, 9000));
    release(&mut e, (3, 2));
    assert!(selection(&e).is_none());
    press(&mut e, (1, 0), after(t, 12000));
    drag_to(&mut e, (4, 0));
    release(&mut e, (4, 0));
    e.input("A", 0, Some("x"));
    assert!(selection(&e).is_none());
    // The screen is copied instead, with what was typed.
    wait_active(&mut e, "x");
    let text = copied(&mut e);
    assert!(text.starts_with("alpha beta gamma\nsecond line\nthird\ndone"));
    // A paste clears it too.
    press(&mut e, (1, 0), after(t, 15000));
    drag_to(&mut e, (4, 0));
    release(&mut e, (4, 0));
    e.clipboard.record(b"pasted".to_vec(), false);
    e.run(AgentPaste).unwrap();
    assert!(selection(&e).is_none());
}
#[test]
fn copy_without_a_selection_copies_the_screen() {
    let mut e = select_editor(TEXT);
    let text = copied(&mut e);
    assert!(text.starts_with("alpha beta gamma\nsecond line\nthird\ndone"));
}
#[test]
fn a_selection_stays_on_its_lines_while_the_view_scrolls() {
    let mut e = select_editor("i=1; while [ $i -le 60 ]; do echo line$i; i=$((i+1)); done");
    wait_active(&mut e, "line60");
    let rows = i32::from(e.agents.session(e.active).unwrap().screen().size().0);
    let last = rows - 1;
    // The screen ends with "done" and the cursor line; "line60" is above.
    let text = e.agents.session(e.active).unwrap().screen().contents();
    let row = text.lines().position(|l| l == "line60").unwrap() as i32;
    let t = std::time::Instant::now();
    press(&mut e, (0, row), t);
    drag_to(&mut e, (5, row));
    release(&mut e, (5, row));
    assert_eq!(copied(&mut e), "line60");
    let pane = e.active;
    e.scroll_agent(pane, 3);
    assert_eq!(e.agents.session(pane).unwrap().scrollback(), 3);
    assert_eq!(copied(&mut e), "line60");
    // The selected cells moved down three rows with the text.
    let term = e.agents.session(pane).unwrap();
    let ((id, _), _) = term.selection().unwrap();
    assert_eq!(id, term.screen().line_id(row as usize + 3, 3));
    // Dragging above the pane scrolls one line per motion and extends.
    press(&mut e, (0, 1), after(t, 5000));
    let (x, _) = at(0, 0);
    assert!(e.agent_motion(x, 50));
    assert!(e.agent_motion(x, 50));
    assert_eq!(e.agents.session(pane).unwrap().scrollback(), 5);
    release(&mut e, (0, 0));
    let text = copied(&mut e);
    assert_eq!(text.lines().count(), 4, "{text}");
    // Below the pane it scrolls toward the live screen.
    press(&mut e, (0, 1), after(t, 9000));
    let (x, y) = at(0, last + 3);
    assert!(e.agent_motion(x, y));
    assert_eq!(e.agents.session(pane).unwrap().scrollback(), 4);
    release(&mut e, (0, last));
}
#[test]
fn shift_selects_when_the_program_takes_the_mouse() {
    let mut e = select_editor(&format!("{TEXT}; printf '\\\\033[?1000h'"));
    wait_active(&mut e, "done");
    let pane = e.active;
    while e.agents.session(pane).unwrap().screen().mouse_mode() == 0 {
        e.poll_agents();
    }
    let t = std::time::Instant::now();
    // Without Shift the press goes to the program and selects nothing.
    assert!(press(&mut e, (1, 0), t));
    assert!(release(&mut e, (1, 0)));
    assert!(e.agents.session(pane).unwrap().selection().is_none());
    e.set_modifiers(SHIFT);
    assert!(press(&mut e, (1, 0), after(t, 5000)));
    drag_to(&mut e, (4, 0));
    release(&mut e, (4, 0));
    assert_eq!(copied(&mut e), "lpha");
    // A press the program takes clears the selection again.
    e.set_modifiers(0);
    assert!(press(&mut e, (1, 0), after(t, 9000)));
    release(&mut e, (1, 0));
    assert!(e.agents.session(pane).unwrap().selection().is_none());
}

fn touched_editor(dir: &Path, follow: bool) -> Editor {
    let cfg = Config::parse(&format!(
        r#"agent_open_touched_files = true; agent_follow_edits = {follow};
        agents = {{ .w = {{ .command = "/bin/sh", .args = {{ "-c", "exec sleep 30" }} }} }};"#
    ))
    .unwrap();
    let bindings = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
    let mut e = Editor::new(&cfg, Bindings::load(&bindings).0, Config::default(), "");
    e.build.directory = dir.to_owned();
    e.open_agent(0).unwrap();
    e.poll_agents();
    e
}
fn poll_until(e: &mut Editor, done: impl Fn(&Editor) -> bool) {
    let start = std::time::Instant::now();
    while !done(e) {
        e.poll_agents();
        assert!(start.elapsed() < std::time::Duration::from_secs(4));
        std::thread::sleep(std::time::Duration::from_millis(5))
    }
}

#[test]
fn agent_files_open_without_taking_a_pane() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::write(dir.join("old.txt"), "old").unwrap();
    let mut e = touched_editor(&dir, false);
    let panes: Vec<usize> = e.panes.iter().map(|p| p.file).collect();
    std::fs::write(dir.join("made.txt"), "new file").unwrap();
    std::fs::write(dir.join("data.bin"), b"\0\0").unwrap();
    poll_until(&mut e, |e| e.files.len() == 3);
    assert_eq!(e.files[2].doc.path(), Some(dir.join("made.txt").as_path()));
    assert_eq!(e.panes.iter().map(|p| p.file).collect::<Vec<_>>(), panes);
    assert!(e.files[1].doc.buffer.find(b"opened", 0, false).is_some());
    // A closed file is not opened again, and at most 32 files open.
    e.files.truncate(2);
    std::fs::write(dir.join("made.txt"), "again").unwrap();
    for i in 0..40 {
        std::fs::write(dir.join(format!("f{i}.txt")), "x").unwrap();
    }
    poll_until(&mut e, |e| {
        e.files[1]
            .doc
            .buffer
            .find(b"more files", 0, false)
            .is_some()
    });
    assert_eq!(e.files.len(), 2 + 31);
    assert!(
        e.files
            .iter()
            .all(|f| f.doc.path() != Some(dir.join("made.txt").as_path()))
    );
}

#[test]
fn follow_shows_a_file_the_agent_created() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    let mut e = touched_editor(&dir, true);
    let dest = e.agents.destination(e.panes.len()).unwrap();
    std::fs::write(dir.join("shown.rs"), "fn main() {}\n").unwrap();
    poll_until(&mut e, |e| e.files.len() == 3);
    assert_eq!(e.panes[dest].file, 2);
    assert_eq!(e.files[2].views[dest].cursor, 0);
    assert!(e.replay.is_none());
    assert!(e.agents.session(e.active).is_some());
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
    let bindings = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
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
    let bindings = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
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
            e.regular_indent.max(1),
            e.tab,
        )
        .into_iter()
        .map(|(cols, _)| cols)
        .collect::<Vec<_>>()
    };
    let wait = |e: &mut Editor| {
        for _ in 0..5000 {
            e.refresh_indents();
            e.poll_index();
            if !e.files[id].indents_stale((e.regular_indent.max(1), e.tab)) {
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
    e.regular_indent = 2;
    e.refresh_indents();
    assert!(e.indexing());
    wait(&mut e);
    assert_eq!(e.files[id].indents_for.0, 2);
    assert_eq!(e.files[id].indents.as_ref().unwrap().1, exact(&e));
    assert!(e.files[id].indents.as_ref().unwrap().1.contains(&2));
}
#[test]
fn project_reprint_rewrites_through_the_open_buffer_and_keeps_links() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let real = root.join("kept.5ed");
    let path = root.join("project.5ed");
    fs::write(
        &real,
        "version(2);\n// dropped\nproject_name = \"r\";\npatterns = { \"*.5ed\" };\n\
         load_paths = { .linux = { { .path = \".\", .relative = true } } };\n\
         commands = { .hi = { .linux = \"printf hi\", .out = \"*hi*\" } };\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(&real, &path).unwrap();
    let mut e = editor(b"");
    let err = e.run(ProjectReprint).unwrap_err();
    assert_eq!(err.to_string(), "Load a project first");
    e.load_project(root).unwrap();
    e.run(ProjectReprint).unwrap();
    let text = fs::read_to_string(&real).unwrap();
    assert!(text.starts_with("version(2);\nproject_name = \"r\";\n") && !text.contains("dropped"));
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
    let open = e
        .files
        .iter()
        .find(|f| f.doc.path() == Some(&path))
        .unwrap();
    assert_eq!(open.doc.buffer.bytes().as_ref(), text.as_bytes());
    // Commands still run after the rewrite without a reload.
    let project = e.build.project.as_mut().unwrap();
    project.approve();
    assert!(project.command("hi").is_ok());
    // A second rewrite is a no-op and an external edit is never overwritten.
    e.run(ProjectReprint).unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), text);
    fs::write(&real, "version(2);\n// mine\n").unwrap();
    let err = e.run(ProjectReprint).unwrap_err();
    assert_eq!(err.to_string(), "Project file changed. Reload the project.");
    assert_eq!(fs::read_to_string(&real).unwrap(), "version(2);\n// mine\n");
}

/// A directory with folders `alpha` (holding `inner.txt`) and `beta`, `.hidden`, and files.
fn lister_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    for folder in ["beta", "alpha", ".hidden"] {
        std::fs::create_dir(p.join(folder)).unwrap();
    }
    std::fs::write(p.join("alpha/inner.txt"), "in").unwrap();
    for file in [
        "b.txt",
        "a.txt",
        ".dot",
        "main",
        "Main.cpp",
        "domain.txt",
        "my_main.c",
    ] {
        std::fs::write(p.join(file), file).unwrap();
    }
    dir
}
fn lister(dir: &Path, cmd: Command) -> Editor {
    let mut e = editor(b"");
    e.build.directory = dir.into();
    e.run(cmd).unwrap();
    e
}
/// The input, the names of the rows and the statuses that are not empty.
fn rows(e: &Editor) -> Vec<String> {
    let q = e.prompt.as_ref().unwrap();
    let menu = e.menu(q).unwrap();
    menu.rows
        .iter()
        .map(|r| {
            if r.status.is_empty() {
                r.text.clone()
            } else {
                format!("{} [{}]", r.text, r.status)
            }
        })
        .collect()
}
fn field(e: &Editor) -> &str {
    &e.prompt.as_ref().unwrap().input
}
fn typed(e: &mut Editor, text: &str) {
    for c in text.chars() {
        e.input("", 0, Some(&c.to_string()));
    }
}
fn slashed(path: &Path) -> String {
    format!("{}/", path.display())
}

#[test]
fn open_lister_lists_folders_first_and_hidden_last_with_loaded_status() {
    let dir = lister_dir();
    let mut e = editor(b"");
    e.build.directory = dir.path().into();
    e.open(&dir.path().join("a.txt"), Some(0)).unwrap();
    e.run(InteractiveOpenOrNew).unwrap();
    assert_eq!(field(&e), slashed(dir.path()));
    assert_eq!(
        rows(&e),
        [
            "alpha/",
            "beta/",
            ".hidden/",
            "Main.cpp",
            "a.txt [LOADED]",
            "b.txt",
            "domain.txt",
            "main",
            "my_main.c",
            ".dot"
        ]
    );
    let menu = e.menu(e.prompt.as_ref().unwrap()).unwrap();
    assert_eq!((menu.title, menu.total), ("Open", Some(10)));
    e.input("Escape", 0, None);
    e.insert(b"x");
    e.run(InteractiveNew).unwrap();
    assert!(rows(&e).contains(&"a.txt [LOADED *]".to_string()));
    assert_eq!(e.menu(e.prompt.as_ref().unwrap()).unwrap().title, "New");
}

#[test]
fn open_lister_ranks_exact_then_before_extension_then_the_rest() {
    let dir = lister_dir();
    let mut e = lister(dir.path(), InteractiveOpenOrNew);
    typed(&mut e, "main");
    assert_eq!(
        rows(&e),
        ["main", "Main.cpp", "domain.txt", "my_main.c"],
        "exact, then before the extension, then anywhere"
    );
    for _ in 0..4 {
        e.input("Backspace", 0, None);
    }
    typed(&mut e, "m c");
    assert_eq!(rows(&e), ["Main.cpp", "my_main.c"], "a space is a wildcard");
    for _ in 0..3 {
        e.input("Backspace", 0, None);
    }
    typed(&mut e, "MY_M");
    assert_eq!(rows(&e), ["my_main.c"], "underscore too, ignoring case");
    e.input("Backspace", 0, None);
    e.input("Backspace", 0, None);
    e.input("Backspace", 0, None);
    e.input("Backspace", 0, None);
    typed(&mut e, "qq");
    assert!(rows(&e).is_empty());
}

#[test]
fn open_lister_selection_stays_inside_the_filtered_rows() {
    let dir = lister_dir();
    let mut e = lister(dir.path(), InteractiveOpenOrNew);
    typed(&mut e, "txt");
    assert_eq!(rows(&e), ["a.txt", "b.txt", "domain.txt"]);
    for _ in 0..5 {
        e.input("Down", 0, None);
    }
    assert_eq!(e.prompt.as_ref().unwrap().selected, 2);
    e.input("Up", 0, None);
    assert_eq!(e.prompt.as_ref().unwrap().selected, 1);
    typed(&mut e, "z");
    assert_eq!(e.prompt.as_ref().unwrap().selected, 0);
}

#[test]
fn open_lister_slash_enters_the_named_folder_and_dot_dot_goes_up() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    e.input("", 0, Some("/"));
    assert_eq!(field(&e), slashed(root), "a slash after a slash is ignored");
    typed(&mut e, "alpha/");
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    assert_eq!(e.build.directory, root.join("alpha"));
    assert_eq!(rows(&e), ["inner.txt"]);
    typed(&mut e, "../");
    assert_eq!(field(&e), slashed(root));
    assert_eq!(e.build.directory, root);
    assert_eq!(rows(&e).len(), 10);
    typed(&mut e, "./");
    assert_eq!(field(&e), slashed(root));
}

#[test]
fn open_lister_follows_symlinks_to_folders() {
    let dir = lister_dir();
    let root = dir.path();
    std::os::unix::fs::symlink(root.join("alpha"), root.join("link")).unwrap();
    std::os::unix::fs::symlink(root.join("gone"), root.join("broken")).unwrap();
    let mut e = lister(root, InteractiveOpenOrNew);
    let names = rows(&e);
    assert!(names.contains(&"link/".to_string()));
    assert!(names.contains(&"broken".to_string()));
    typed(&mut e, "link/");
    assert_eq!(rows(&e), ["inner.txt"]);
}

#[test]
fn open_lister_return_and_tab_enter_a_selected_folder() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    e.input("Return", 0, None);
    assert_eq!(field(&e), slashed(&root.join("alpha")), "alpha/ is first");
    assert_eq!(rows(&e), ["inner.txt"]);
    e.input("Backspace", CONTROL, None);
    assert_eq!(field(&e), slashed(root));
    e.input("Down", 0, None);
    e.input("Tab", 0, None);
    assert_eq!(field(&e), slashed(&root.join("beta")));
    assert_eq!(e.build.directory, root.join("beta"));
    assert!(rows(&e).is_empty());
}

#[test]
fn open_lister_backspace_over_a_slash_lists_the_parent() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "alpha/");
    e.input("Backspace", 0, None);
    assert_eq!(field(&e), root.join("alpha").display().to_string());
    assert_eq!(e.build.directory, root);
    assert_eq!(rows(&e), ["alpha/"], "the parent filtered by what is left");
    typed(&mut e, "/");
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    e.input("Backspace", CONTROL, None);
    assert_eq!(field(&e), slashed(root), "Ctrl cuts back to the parent");
    assert_eq!(e.build.directory, root);
    assert_eq!(rows(&e).len(), 10);
    // With the setting off the keys swap roles.
    e.build.settings = Config::parse("lister_whole_word_backspace_when_modified = false;").unwrap();
    typed(&mut e, "alpha/");
    e.input("Backspace", CONTROL, None);
    assert_eq!(field(&e), root.join("alpha").display().to_string());
    typed(&mut e, "/");
    e.input("Backspace", 0, None);
    assert_eq!(field(&e), slashed(root));
}

#[test]
fn open_lister_never_goes_above_the_root() {
    let mut e = lister(Path::new("/"), InteractiveOpenOrNew);
    assert_eq!(field(&e), "/");
    e.input("Backspace", 0, None);
    e.input("Backspace", CONTROL, None);
    assert_eq!(field(&e), "/");
    assert_eq!(e.build.directory, Path::new("/"));
    typed(&mut e, "../../");
    assert_eq!(field(&e), "/");
}

#[test]
fn open_lister_paste_follows_the_field() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "zz");
    e.clipboard
        .record(format!("{}/alpha/in", root.display()).into_bytes(), false);
    e.input("V", CONTROL, None);
    assert_eq!(field(&e), format!("{}/alpha/in", root.display()));
    assert_eq!(rows(&e), ["inner.txt"]);
    assert_eq!(e.build.directory, root.join("alpha"));
    e.clipboard.record(b"/no/such/folder/x".to_vec(), false);
    e.input("V", CONTROL, None);
    assert_eq!(field(&e), "/no/such/folder/x");
    assert!(rows(&e).is_empty());
    e.clipboard.record(b"inn".to_vec(), false);
    e.input("V", CONTROL, None);
    assert_eq!(field(&e), "/no/such/folder/xinn");
}

#[test]
fn open_lister_return_opens_the_selected_file_or_the_typed_name() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "a.t");
    e.input("Return", 0, None);
    assert!(e.prompt.is_none());
    assert_eq!(e.file().doc.path(), Some(root.join("a.txt").as_path()));
    // Tab opens too, and a name nothing matches is a new file.
    e.run(InteractiveOpenOrNew).unwrap();
    typed(&mut e, "b.t");
    e.input("Tab", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("b.txt").as_path()));
    e.run(InteractiveOpenOrNew).unwrap();
    typed(&mut e, "fresh.rs");
    e.input("Return", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("fresh.rs").as_path()));
    assert!(!root.join("fresh.rs").exists());
    // The loaded files are marked when the lister opens again.
    e.run(InteractiveOpenOrNew).unwrap();
    assert!(rows(&e).contains(&"a.txt [LOADED]".to_string()));
}

#[test]
fn open_lister_open_requires_an_existing_file_and_new_takes_the_typed_name() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpen);
    typed(&mut e, "nothing");
    e.input("Return", 0, None);
    assert!(e.prompt.is_none());
    assert_eq!(e.message, "File does not exist");
    e.run(InteractiveOpen).unwrap();
    typed(&mut e, "b.");
    e.input("Return", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("b.txt").as_path()));

    // New ignores a selected file and complains when the typed name exists.
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "a.t");
    assert_eq!(rows(&e)[0], "a.txt");
    e.input("Return", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("a.t").as_path()));
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "b.txt");
    e.input("Return", 0, None);
    assert_eq!(e.message, "File already exists");
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "brand-new");
    e.input("Return", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("brand-new").as_path()));
    // A selected folder is entered instead.
    e.run(InteractiveNew).unwrap();
    e.input("Return", 0, None);
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    assert!(e.prompt.is_some());
}

#[test]
fn open_lister_open_in_other_uses_the_other_panel() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, OpenInOther);
    typed(&mut e, "a.t");
    e.input("Return", 0, None);
    let other = e.neighbor(false);
    assert_ne!(other, e.active);
    assert_eq!(
        e.files[e.panes[other].file].doc.path(),
        Some(root.join("a.txt").as_path())
    );
}

#[test]
fn open_lister_offers_to_create_a_missing_folder() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "made/");
    let q = e.prompt.as_ref().unwrap();
    assert!(e.menu(q).is_none(), "the question is a query bar");
    assert_eq!(e.query_text(q).0, "Create the folder made?");
    assert!(!root.join("made").exists());
    // Anything but Y goes back to the lister as it was.
    e.input("N", 0, None);
    assert_eq!(field(&e), format!("{}/made", root.display()));
    assert!(e.menu(e.prompt.as_ref().unwrap()).is_some());
    assert!(!root.join("made").exists());
    typed(&mut e, "/");
    e.input("Y", SHIFT, Some("Y"));
    assert!(root.join("made").is_dir());
    assert_eq!(field(&e), slashed(&root.join("made")));
    assert_eq!(e.build.directory, root.join("made"));
    assert!(rows(&e).is_empty());
    assert!(e.menu(e.prompt.as_ref().unwrap()).is_some());
}

#[test]
fn replacing_a_long_selection_does_not_reindent_unselected_lines() {
    let mut e = editor(b"{\n    long_identifier\n        untouched();\n}");
    e.notepad = true;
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
