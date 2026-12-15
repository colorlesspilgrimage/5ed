use super::*;

fn agent_editor() -> Editor {
    let keys = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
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
    let keys = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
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
    let bindings = Config::parse(include_str!("../../../../ship_files/bindings.5ed")).unwrap();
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
    let panes: Vec<FileId> = e.panes.iter().map(|p| p.file).collect();
    std::fs::write(dir.join("made.txt"), "new file").unwrap();
    std::fs::write(dir.join("data.bin"), b"\0\0").unwrap();
    poll_until(&mut e, |e| e.files.len() == 3);
    assert_eq!(e.files[2].doc.path(), Some(dir.join("made.txt").as_path()));
    assert_eq!(e.panes.iter().map(|p| p.file).collect::<Vec<_>>(), panes);
    assert!(e.files[1].doc.buffer.find(b"opened", 0, false).is_some());
    // A closed file is not opened again, and at most 32 files open.
    let stale = e.files.iter().skip(2).map(|f| f.id).collect::<Vec<_>>();
    for id in stale {
        e.kill(id, false).unwrap();
    }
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
    let id = e
        .files
        .iter()
        .find(|f| f.doc.path() == Some(dir.join("shown.rs").as_path()))
        .unwrap()
        .id;
    assert_eq!(e.panes[dest].file, id);
    assert_eq!(e.files[id].views[dest].cursor, 0);
    assert!(e.replay.is_none());
    assert!(e.agents.session(e.active).is_some());
}
