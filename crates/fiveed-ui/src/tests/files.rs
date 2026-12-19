use super::*;

#[test]
fn external_change_is_read_off_thread_and_applied_by_poll_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.cpp");
    std::fs::write(&path, "struct A {};\n").unwrap();
    let mut e = editor(b"");
    set_directory(&mut e, dir.path());
    e.open(&path, Some(0)).unwrap();
    settle(&mut e);
    let id = pane_file(&e, 0);
    assert!(e.indexing() || file_indexed_of(&e, id).is_some());
    for _ in 0..500 {
        if file_indexed_of(&e, id) == Some(file_revision_of(&e, id)) {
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
    assert_eq!(file_bytes_of(&e, id).as_ref(), b"struct BB {};\n");
    assert!(!e.reading() && !file_dirty_of(&e, id));
    // The reload frame leaves the index snapshot for the next call.
    assert!(file_pending_of(&e, id).is_none() && e.indexing());
    for _ in 0..500 {
        if !e.indexing() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        e.poll_index();
    }
    assert_eq!(first_symbol_of(&e, id), b"BB");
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
fn hostile_file_names_are_sanitized_in_labels_and_buffer_lister() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("evil\x1b[31m.rs");
    std::fs::write(&path, "x").unwrap();
    let mut e = editor(b"");
    e.open(&path, Some(0)).unwrap();
    let id = pane_file(&e, 0);
    assert!(
        !e.files[id].label.chars().any(char::is_control),
        "label {:?}",
        e.files[id].label
    );
    e.run(InteractiveSwitchBuffer).unwrap();
    let q = e.query.as_ref().unwrap();
    let menu = e.menu(q).unwrap();
    assert!(menu.rows.iter().any(|r| r.text.contains("evil")));
    for row in &menu.rows {
        assert!(!row.text.chars().any(char::is_control), "{:?}", row.text);
        assert!(
            !row.status.chars().any(char::is_control),
            "{:?}",
            row.status
        );
    }
    e.input("Escape", 0, None);
}

#[test]
fn code_scan_is_bounded_by_entries_and_files() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..6 {
        std::fs::write(dir.path().join(format!("f{i}.rs")), "x").unwrap();
    }
    let root = dir.path().to_path_buf();
    let err = crate::files::collect_code_files(root.clone(), true, ".rs", (100, 2))
        .expect_err("file limit");
    assert!(err.to_string().contains("code files"), "{err}");
    let err = crate::files::collect_code_files(root.clone(), true, ".rs", (2, 100))
        .expect_err("entry limit");
    assert!(err.to_string().contains("directory entries"), "{err}");
    assert_eq!(
        crate::files::collect_code_files(root, true, ".rs", (100, 100))
            .unwrap()
            .len(),
        6
    );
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
    set_extensions(&mut e, ".rs");
    e.run(OpenAllCode).unwrap();
    assert_eq!(file_count(&e), 3);
    assert_eq!(file_label(&e, 2), "test.rs");
    edit_file(&mut e, 2, 0, 0..1, b"mine");
    e.run(OpenAllCodeRecursive).unwrap();
    assert_eq!(file_count(&e), 4);
    assert_eq!(file_label(&e, 3), "more.rs");
    e.run(CloseAllCode).unwrap();
    assert_eq!(file_count(&e), 3);
    assert_eq!(file_bytes(&e, 2).as_ref(), b"mine");
}

#[test]
fn scratch_save_rename_and_delete_require_a_fresh_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut e = editor(b"data");
    set_directory(&mut e, root);
    e.run(SaveToQuery).unwrap();
    answer(&mut e, "one");
    assert_eq!(active_path(&e), Some(root.join("one").as_path()));
    assert!(file_path_of(&e, scratch_id(&e)).is_none());
    std::fs::write(root.join("taken"), "safe").unwrap();
    e.run(RenameFileQuery).unwrap();
    answer(&mut e, "taken");
    assert_eq!(std::fs::read(root.join("taken")).unwrap(), b"safe");
    assert_eq!(active_label(&e), "one");
    e.input("", 0, Some("new "));
    e.run(RenameFileQuery).unwrap();
    answer(&mut e, "two.cpp");
    assert!(!root.join("one").exists());
    assert!(active_code(&e));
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
    assert_eq!(file_count(&e), 2);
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
    assert_eq!(
        file_bytes_by_path(&e, &path).unwrap().as_ref(),
        text.as_bytes()
    );
    // Commands still run after the rewrite without a reload.
    assert!(project_allows_command(&mut e, "hi"));
    // A second rewrite is a no-op and an external edit is never overwritten.
    e.run(ProjectReprint).unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), text);
    fs::write(&real, "version(2);\n// mine\n").unwrap();
    let err = e.run(ProjectReprint).unwrap_err();
    assert_eq!(err.to_string(), "Project file changed. Reload the project.");
    assert_eq!(fs::read_to_string(&real).unwrap(), "version(2);\n// mine\n");
}
