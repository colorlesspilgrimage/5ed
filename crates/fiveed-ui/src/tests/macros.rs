use super::*;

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
    assert!(matches!(
        e.query,
        Some(Query::Confirm {
            action: command::CloseConfirm::Delete,
            ..
        })
    ));
    assert!(path.exists());
}
