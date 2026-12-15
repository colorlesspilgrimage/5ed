use super::*;

#[test]
fn search_list_uses_word_boundaries_and_tracks_edits() {
    let mut e = editor(b"notfound found Found\nfound\n");
    e.input("F", CONTROL | SHIFT, None);
    answer(&mut e, "found");
    let list = e.session.jump_list.unwrap();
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
    let id = e
        .files
        .iter()
        .find(|f| f.doc.path() == Some(path.as_path()))
        .unwrap()
        .id;
    e.kill(id, false).unwrap();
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
    let build = e
        .files
        .push(File::new(Document::scratch(), "*build*", true));
    e.session.jump_list = Some(build);
    for (i, kind) in ["error", "note", "warning"].iter().enumerate() {
        let d = fiveed_project::Diagnostic::parse(&format!(
            "{}:{}:2: {kind}: example",
            path.display(),
            i + 1
        ))
        .unwrap();
        let h = navigation::Hit::diagnostic(i, d, &mut e.files, 4);
        e.files[build].list.hits.push(h);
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
    e.input("X", 0, Some("kill_buffer"));
    let menu = e.menu(e.query.as_ref().unwrap()).unwrap();
    assert_eq!(menu.total, Some(COMMANDS.len()));
    let row = menu.rows.iter().find(|r| r.text == "kill_buffer").unwrap();
    assert_eq!(row.key, "CTRL SHIFT K");
    assert!(!row.status.is_empty());
    e.input("Escape", 0, None);
    e.run(Search).unwrap();
    assert!(e.menu(e.query.as_ref().unwrap()).is_none());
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
    let q = e.query.as_ref().unwrap();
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
    e.query.as_ref().unwrap().text()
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
    let menu = e.menu(e.query.as_ref().unwrap()).unwrap();
    assert_eq!((menu.title, menu.total), ("Open", Some(10)));
    e.input("Escape", 0, None);
    e.insert(b"x");
    e.run(InteractiveNew).unwrap();
    assert!(rows(&e).contains(&"a.txt [LOADED *]".to_string()));
    assert_eq!(e.menu(e.query.as_ref().unwrap()).unwrap().title, "New");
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
    assert_eq!(e.query.as_ref().unwrap().selected(), 2);
    e.input("Up", 0, None);
    assert_eq!(e.query.as_ref().unwrap().selected(), 1);
    typed(&mut e, "z");
    assert_eq!(e.query.as_ref().unwrap().selected(), 0);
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
    assert!(e.query.is_none());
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
    assert!(e.query.is_none());
    assert_eq!(e.session.message, "File does not exist");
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
    assert_eq!(e.session.message, "File already exists");
    e.run(InteractiveNew).unwrap();
    typed(&mut e, "brand-new");
    e.input("Return", 0, None);
    assert_eq!(e.file().doc.path(), Some(root.join("brand-new").as_path()));
    // A selected folder is entered instead.
    e.run(InteractiveNew).unwrap();
    e.input("Return", 0, None);
    assert_eq!(field(&e), slashed(&root.join("alpha")));
    assert!(e.query.is_some());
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
    let q = e.query.as_ref().unwrap();
    assert!(e.menu(q).is_none(), "the question is a query bar");
    assert_eq!(e.query_text(q).0, "Create the folder made?");
    assert!(!root.join("made").exists());
    // Anything but Y goes back to the lister as it was.
    e.input("N", 0, None);
    assert_eq!(field(&e), format!("{}/made", root.display()));
    assert!(e.menu(e.query.as_ref().unwrap()).is_some());
    assert!(!root.join("made").exists());
    typed(&mut e, "/");
    e.input("Y", SHIFT, Some("Y"));
    assert!(root.join("made").is_dir());
    assert_eq!(field(&e), slashed(&root.join("made")));
    assert_eq!(e.build.directory, root.join("made"));
    assert!(rows(&e).is_empty());
    assert!(e.menu(e.query.as_ref().unwrap()).is_some());
}
