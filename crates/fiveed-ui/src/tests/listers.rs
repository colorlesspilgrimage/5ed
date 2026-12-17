use super::*;

#[test]
fn search_list_uses_word_boundaries_and_tracks_edits() {
    let mut e = editor(b"notfound found Found\nfound\n");
    e.input("F", CONTROL | SHIFT, None);
    answer(&mut e, "found");
    let list = jump_list(&e).unwrap();
    assert_eq!(file_label_of(&e, list), "*search*");
    assert_eq!(file_hits_len_of(&e, list), 2);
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
    assert_eq!(file_hits_len_of(&e, list), 4);
    e.input("Comma", CONTROL, None);
    e.input("Down", 0, None);
    e.input("Return", 0, None);
    assert_eq!(active_pane(&e), 0);
    assert_eq!(cursor(&e), 9);
    e.input("Comma", CONTROL, None);
    e.input("Down", 0, None);
    e.input("Return", SHIFT, None);
    assert_eq!(active_pane(&e), 1);
    assert_eq!(cursor(&e), 15)
}

#[test]
fn definition_picker_distinguishes_declarations_and_types() {
    let mut e = editor(b"typedef int Score;\nvoid proto();\nvoid run(){}\n");
    mark_code(&mut e);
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
    let id = file_id_by_path(&e, &path).unwrap();
    e.kill(id, false).unwrap();
    e.run(GotoFirstJump).unwrap();
    assert_eq!(active_path(&e), Some(path.as_path()));
    assert_eq!(cursor(&e), 4);
    e.run(JumpToLastPoint).unwrap();
    assert_eq!(active_label(&e), "*scratch*")
}

#[test]
fn compiler_jump_follows_inserted_text_and_ignores_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.c");
    std::fs::write(&path, b"one\ntwo\nthree\n").unwrap();
    let mut e = editor(b"");
    e.open(&path, Some(0)).unwrap();
    let build = add_output_file(&mut e, "*build*", b"");
    set_jump_list(&mut e, build);
    for (i, kind) in ["error", "note", "warning"].iter().enumerate() {
        let d = fiveed_project::Diagnostic::parse(&format!(
            "{}:{}:2: {kind}: example",
            path.display(),
            i + 1
        ))
        .unwrap();
        add_diagnostic_hit(&mut e, build, i, d);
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
fn listers_show_keycaps_matches_and_counts() {
    use crate::chrome::keycap;
    use menus::matched_runs;
    assert_eq!(keycap("K", CONTROL | SHIFT), "CTRL SHIFT K");
    assert_eq!(keycap("Comma", CONTROL), "CTRL ,");
    assert_eq!(keycap("Backspace", 0), "BKSP");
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
    let q = e.query.as_ref().unwrap();
    let menu = e.menu(q).unwrap();
    assert_eq!(menu.total, Some(COMMANDS.len()));
    assert!(menu.help);
    // Every bound command gets its chord as the right-hand badge; the
    // description stays off the row for the description line below.
    let bound = menu.rows.iter().find(|r| r.text == "kill_buffer").unwrap();
    assert_eq!(bound.key, "CTRL SHIFT K");
    assert_eq!(menus::row_badge(bound), "CTRL SHIFT K");
    assert_eq!(menus::row_detail(bound, menu.help), "");
    let (desc, id) = menus::description_line(bound);
    assert_eq!(id, "kill_buffer");
    assert_eq!(desc, bound.status);
    assert!(!desc.is_empty());
    // A command without a binding has no chord badge.
    let unbound = menu.rows.iter().find(|r| r.text == "theme_lister").unwrap();
    assert_eq!(unbound.key, "");
    assert_eq!(menus::row_badge(unbound), "");
    assert_eq!(menus::row_detail(unbound, menu.help), "");
    // Other listers keep their status inline.
    let plain = Choice {
        text: "a.txt".into(),
        status: "LOADED".into(),
        ..Choice::default()
    };
    assert_eq!(menus::row_detail(&plain, false), "LOADED");
    assert_eq!(menus::row_badge(&plain), "");

    e.input("X", 0, Some("kill_buffer"));
    let menu = query_menu(&e).unwrap();
    assert_eq!(menu.total, Some(COMMANDS.len()));
    let row = menu.rows.iter().find(|r| r.text == "kill_buffer").unwrap();
    assert_eq!(row.key, "CTRL SHIFT K");
    assert!(!row.status.is_empty());
    e.input("Escape", 0, None);
    e.run(Search).unwrap();
    assert!(query_menu(&e).is_none());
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
    set_directory(&mut e, dir);
    e.run(cmd).unwrap();
    e
}

/// The input, the names of the rows and the statuses that are not empty.
fn rows(e: &Editor) -> Vec<String> {
    query_menu(e)
        .unwrap()
        .rows
        .into_iter()
        .map(|r| {
            if r.status.is_empty() {
                r.text
            } else {
                format!("{} [{}]", r.text, r.status)
            }
        })
        .collect()
}

/// A lister editor on the framed Command Deck theme, with pane 0 arranged.
fn framed_lister(cmd: Command) -> Editor {
    let mut e = editor(b"");
    e.load_themes(&fiveed_config::Paths(vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files"),
    ]));
    assert!(e.chrome_style().is_framed());
    e.run(cmd).unwrap();
    arrange(&mut e, fiveed_render::Rect::new(0, 43, 1024, 640));
    e
}

/// The fold flap of the framed lister in the active pane, from the shared
/// drawing/hit-test geometry.
fn lister_flap(e: &Editor, ui_h: i32) -> fiveed_render::Rect {
    let area = pane_rect(e, 0).unwrap();
    let region = fiveed_render::Rect::new(area.x, area.y, area.w - 1, area.h - 1);
    menus::deck_geometry(region, ui_h, lister_folded(e))
        .expect("framed lister geometry")
        .flap
}

#[test]
fn deck_geometry_folds_the_card_to_the_flap_band() {
    use fiveed_render::Rect;
    let region = Rect::new(10, 54, 1000, 600);
    let ui_h = 16;
    let open = menus::deck_geometry(region, ui_h, false).unwrap();
    let folded = menus::deck_geometry(region, ui_h, true).unwrap();
    assert_eq!(open.card.x, region.x + menus::DECK_MARGIN);
    assert_eq!(open.card.y, region.y + menus::DECK_MARGIN);
    assert_eq!(open.card.w, region.w - 2 * menus::DECK_MARGIN);
    assert_eq!(open.card.h, region.h - menus::DECK_MARGIN - (ui_h + 12));
    assert_eq!(folded.card.h, menus::FLAP_H + 2);
    assert_eq!(folded.card.x, open.card.x);
    assert_eq!(folded.card.y, open.card.y);
    assert_eq!(folded.card.w, open.card.w);
    assert_eq!(folded.flap.x, open.flap.x);
    assert_eq!(folded.flap.y, open.flap.y);
    assert_eq!(folded.flap.w, open.flap.w);
    assert_eq!(
        folded.flap.h, open.flap.h,
        "the click band does not move with the fold"
    );
    assert_eq!(folded.flap.h, menus::FLAP_H);
    assert_eq!(folded.flap.x, folded.card.x + 1);
    assert_eq!(folded.flap.y, folded.card.y + 1);
    assert_eq!(folded.flap.w, folded.card.w - 2);
    // No card when the region cannot hold the flap and its captions.
    assert!(menus::deck_geometry(Rect::new(0, 0, 300, 79), ui_h, true).is_none());
    assert!(menus::deck_geometry(Rect::new(0, 0, 300, 100), 40, true).is_none());
}

#[test]
fn framed_lister_flap_click_toggles_the_fold_and_keeps_keyboard_working() {
    let mut e = framed_lister(CommandLister);
    let ui_h = 16;
    let flap = lister_flap(&e, ui_h);
    let (fx, fy) = (flap.x + 20, flap.y + 20);
    let before = cursor(&e);
    assert!(!lister_folded(&e));
    e.click(fx, fy, 10, 20, ui_h);
    assert!(lister_folded(&e), "a click inside the flap folds the card");
    assert_eq!(
        cursor(&e),
        before,
        "the toggle does not move the editor cursor"
    );
    let same = lister_flap(&e, ui_h);
    assert_eq!(
        (same.x, same.y, same.w, same.h),
        (flap.x, flap.y, flap.w, flap.h),
        "the folded band stays in place"
    );
    typed(&mut e, "theme");
    assert!(lister_folded(&e), "typing keeps the folded card");
    assert_eq!(field(&e), "theme");
    e.click(fx, fy, 10, 20, ui_h);
    assert!(!lister_folded(&e), "clicking the flap again unfolds it");
    // Clicks outside the flap keep the lister's old behaviour: nothing folds.
    e.click(flap.x - 1, fy, 10, 20, ui_h);
    assert!(!lister_folded(&e), "the card border is not the flap");
    e.click(fx, flap.y + flap.h + 40, 10, 20, ui_h);
    assert!(!lister_folded(&e), "the card body is not the flap");
    e.click(fx, flap.y - 5, 10, 20, ui_h);
    assert!(!lister_folded(&e), "above the card is not the flap");
    assert_eq!(field(&e), "theme");
    assert_eq!(cursor(&e), before);
}

#[test]
fn framed_query_bar_click_does_not_fold() {
    let mut e = framed_lister(Search);
    let ui_h = 16;
    let flap = lister_flap(&e, ui_h);
    assert!(!lister_folded(&e));
    e.click(flap.x + 20, flap.y + 20, 10, 20, ui_h);
    assert!(!lister_folded(&e));
}

#[test]
fn lister_fold_resets_on_open_close_and_lister_change() {
    let mut e = framed_lister(CommandLister);
    let ui_h = 16;
    let flap = lister_flap(&e, ui_h);
    let (fx, fy) = (flap.x + 20, flap.y + 20);
    e.click(fx, fy, 10, 20, ui_h);
    assert!(lister_folded(&e));
    // Closing the lister clears the fold.
    e.input("Escape", 0, None);
    assert!(!query_open(&e));
    assert!(!lister_folded(&e));
    // Reopening the same lister starts unfolded.
    e.run(CommandLister).unwrap();
    assert!(!lister_folded(&e));
    e.click(fx, fy, 10, 20, ui_h);
    assert!(lister_folded(&e));
    // Replacing it with another lister clears the fold.
    e.ask(ThemeLister);
    assert!(query_open(&e));
    assert!(!lister_folded(&e));
    e.click(fx, fy, 10, 20, ui_h);
    assert!(lister_folded(&e));
    // Opening a query bar in its place clears the fold too.
    e.ask(Search);
    assert!(!lister_folded(&e));
}

fn field(e: &Editor) -> &str {
    query_field(e)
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
    set_directory(&mut e, dir.path());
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
    let menu = query_menu(&e).unwrap();
    assert_eq!((menu.title.as_str(), menu.total), ("Open", Some(10)));
    e.input("Escape", 0, None);
    e.input("", 0, Some("x"));
    e.run(InteractiveNew).unwrap();
    assert!(rows(&e).contains(&"a.txt [LOADED *]".to_string()));
    assert_eq!(query_menu(&e).unwrap().title, "New");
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
    assert_eq!(query_selected(&e), 2);
    e.input("Up", 0, None);
    assert_eq!(query_selected(&e), 1);
    typed(&mut e, "z");
    assert_eq!(query_selected(&e), 0);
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
    assert_eq!(directory(&e), root.join("alpha").as_path());
    assert_eq!(rows(&e), ["inner.txt"]);
    typed(&mut e, "../");
    assert_eq!(field(&e), slashed(root));
    assert_eq!(directory(&e), root);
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
    assert_eq!(directory(&e), root.join("beta").as_path());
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
    assert_eq!(directory(&e), root);
    assert_eq!(rows(&e), ["alpha/"], "the parent filtered by what is left");
    typed(&mut e, "/");
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    e.input("Backspace", CONTROL, None);
    assert_eq!(field(&e), slashed(root), "Ctrl cuts back to the parent");
    assert_eq!(directory(&e), root);
    assert_eq!(rows(&e).len(), 10);
    // With the setting off the keys swap roles.
    set_build_settings(
        &mut e,
        Config::parse("lister_whole_word_backspace_when_modified = false;").unwrap(),
    );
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
    assert_eq!(directory(&e), Path::new("/"));
    typed(&mut e, "../../");
    assert_eq!(field(&e), "/");
}

#[test]
fn open_lister_paste_follows_the_field() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "zz");
    set_clipboard(&mut e, format!("{}/alpha/in", root.display()));
    e.input("V", CONTROL, None);
    assert_eq!(field(&e), format!("{}/alpha/in", root.display()));
    assert_eq!(rows(&e), ["inner.txt"]);
    assert_eq!(directory(&e), root.join("alpha").as_path());
    set_clipboard(&mut e, b"/no/such/folder/x");
    e.input("V", CONTROL, None);
    assert_eq!(field(&e), "/no/such/folder/x");
    assert!(rows(&e).is_empty());
    set_clipboard(&mut e, b"inn");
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
    assert!(!query_open(&e));
    assert_eq!(active_path(&e), Some(root.join("a.txt").as_path()));
    // Tab opens too, and a name nothing matches is a new file.
    e.run(InteractiveOpenOrNew).unwrap();
    typed(&mut e, "b.t");
    e.input("Tab", 0, None);
    assert_eq!(active_path(&e), Some(root.join("b.txt").as_path()));
    e.run(InteractiveOpenOrNew).unwrap();
    typed(&mut e, "fresh.rs");
    e.input("Return", 0, None);
    assert_eq!(active_path(&e), Some(root.join("fresh.rs").as_path()));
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
    assert!(!query_open(&e));
    assert_eq!(message(&e), "File does not exist");
    e.run(InteractiveOpen).unwrap();
    typed(&mut e, "b.");
    e.input("Return", 0, None);
    assert_eq!(active_path(&e), Some(root.join("b.txt").as_path()));

    // New ignores a selected file and complains when the typed name exists.
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "a.t");
    assert_eq!(rows(&e)[0], "a.txt");
    e.input("Return", 0, None);
    assert_eq!(active_path(&e), Some(root.join("a.t").as_path()));
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "b.txt");
    e.input("Return", 0, None);
    assert_eq!(message(&e), "File already exists");
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "brand-new");
    e.input("Return", 0, None);
    assert_eq!(active_path(&e), Some(root.join("brand-new").as_path()));
    // A selected folder is entered instead.
    e.run(InteractiveNew).unwrap();
    e.input("Return", 0, None);
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    assert!(query_open(&e));
}

#[test]
fn open_lister_open_in_other_uses_the_other_panel() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, OpenInOther);
    typed(&mut e, "a.t");
    e.input("Return", 0, None);
    let other = e.neighbor(false);
    assert_ne!(other, active_pane(&e));
    assert_eq!(
        file_path_of(&e, pane_file(&e, other)),
        Some(root.join("a.txt").as_path())
    );
}

#[test]
fn open_lister_offers_to_create_a_missing_folder() {
    let dir = lister_dir();
    let root = dir.path();
    let mut e = lister(root, InteractiveOpenOrNew);
    typed(&mut e, "made/");
    assert!(query_menu(&e).is_none(), "the question is a query bar");
    assert_eq!(query_text(&e).0, "Create the folder made?");
    assert!(!root.join("made").exists());
    // Anything but Y goes back to the lister as it was.
    e.input("N", 0, None);
    assert_eq!(field(&e), format!("{}/made", root.display()));
    assert!(query_menu(&e).is_some());
    assert!(!root.join("made").exists());
    typed(&mut e, "/");
    e.input("Y", SHIFT, Some("Y"));
    assert!(root.join("made").is_dir());
    assert_eq!(field(&e), slashed(&root.join("made")));
    assert_eq!(directory(&e), root.join("made").as_path());
    assert!(rows(&e).is_empty());
    assert!(query_menu(&e).is_some());
}
