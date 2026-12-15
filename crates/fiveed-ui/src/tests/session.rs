//! Long headless sessions through the editor's public input path: random
//! keys, commands, panes, files and external changes. Every step checks that
//! panes, views and buffers stay consistent.
use super::*;

struct Rng(u64);
impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit.max(1)
    }
}

fn invariants(e: &Editor) {
    assert!(!e.panes.is_empty() && e.panes.len() <= layout::LIMIT);
    assert!(e.active < e.panes.len());
    assert!(e.files.len() >= 2);
    for p in &e.panes {
        assert!(e.files.get(p.file).is_some());
        assert!(p.previous.is_none_or(|f| e.files.get(f).is_some()));
    }
    for (file, _) in &e.session.jumps {
        assert!(e.files.get(*file).is_some());
    }
    if let Some(list) = e.session.jump_list {
        assert!(e.files.get(list).is_some());
    }
    for f in e.files.iter() {
        let len = f.doc.buffer.len();
        for v in &f.views {
            assert!(v.cursor <= len, "{}: cursor {} > {len}", f.label, v.cursor);
            assert!(v.mark.is_none_or(|m| m <= len));
        }
        assert!(f.list.hits.len() <= 50_000);
    }
}

const KEYS: &[(&str, u8)] = &[
    ("Left", 0),
    ("Right", 0),
    ("Up", 0),
    ("Down", 0),
    ("Home", 0),
    ("End", 0),
    ("Backspace", 0),
    ("Delete", 0),
    ("Return", 0),
    ("Tab", 0),
    ("Right", CONTROL),
    ("Left", CONTROL),
    ("Backspace", CONTROL),
    ("Space", CONTROL),
    ("Z", CONTROL),
    ("Y", CONTROL),
    ("C", CONTROL),
    ("X", CONTROL),
    ("V", CONTROL),
    ("V", CONTROL | SHIFT),
    ("L", CONTROL),
    ("D", CONTROL | SHIFT),
    ("Up", ALT),
    ("Down", ALT),
    ("Semicolon", CONTROL),
    ("Comma", CONTROL),
    ("Comma", CONTROL | SHIFT),
];
const COMMANDS: &[Command] = &[
    Undo,
    Redo,
    UndoAllBuffers,
    RedoAllBuffers,
    OpenPanelVsplit,
    OpenPanelHsplit,
    ClosePanel,
    ChangeActivePanel,
    SelectAll,
    Copy,
    Cut,
    Paste,
    CleanTrailingWhitespace,
    Save,
    SaveAllDirtyBuffers,
    GotoEndOfFile,
];
const TEXT: &[&str] = &[
    "a", "{", "}", " ", "x_y", "\u{e9}", "//", "int n;", "\u{20ac}",
];

fn session(seed: u64, steps: usize) {
    let dir = tempfile::tempdir().unwrap();
    let names = ["a.c", "b.h", "notes.txt", "crlf.c"];
    for (i, name) in names.iter().enumerate() {
        let body: &[u8] = if i == 3 {
            b"int x;\r\nint y;\r\n"
        } else {
            b"void f() {\n  return;\n}\n"
        };
        std::fs::write(dir.path().join(name), body).unwrap();
    }
    let mut e = editor(b"scratch\n");
    e.build.directory = dir.path().into();
    e.open(&dir.path().join(names[0]), Some(0)).unwrap();
    let mut rng = Rng(seed);
    for step in 0..steps {
        match rng.below(100) {
            0..=44 => {
                let (key, mods) = KEYS[rng.below(KEYS.len())];
                e.input(key, mods, None);
            }
            45..=64 => {
                let text = TEXT[rng.below(TEXT.len())];
                e.input("", 0, Some(text));
            }
            65..=79 => {
                let _ = e.run(COMMANDS[rng.below(COMMANDS.len())]);
            }
            80..=84 => {
                let name = names[rng.below(names.len())];
                let pane = rng.below(e.panes.len());
                e.open(&dir.path().join(name), Some(pane)).unwrap();
            }
            85..=87 => {
                // Close a clean file buffer; dirty ones need consent.
                let count = e.files.len().saturating_sub(2).max(1);
                let target = e.files.iter().skip(2).nth(rng.below(count)).map(|f| f.id);
                if let Some(id) = target
                    && !e.files[id].doc.buffer.is_dirty()
                {
                    e.kill(id, false).unwrap();
                }
            }
            88..=91 => {
                // Another program rewrites a file; clean buffers follow it.
                let name = names[rng.below(names.len())];
                let path = dir.path().join(name);
                let mut data = std::fs::read(&path).unwrap_or_default();
                data.extend_from_slice(format!("// external {step}\n").as_bytes());
                std::fs::write(&path, &data).unwrap();
                settle(&mut e);
                if let Some(f) = e.files.iter().find(|f| f.doc.path() == Some(&path))
                    && !f.doc.buffer.is_dirty()
                {
                    assert_eq!(f.doc.buffer.bytes().as_ref(), data);
                }
            }
            92..=94 => {
                e.input("F", CONTROL | SHIFT, None);
                if e.query.is_some() {
                    answer(&mut e, ["int", "f", "x", "return"][rng.below(4)]);
                }
            }
            _ => {
                e.input("N", ALT, None);
            }
        }
        // Leave any prompt a random key opened, so the session keeps editing.
        if e.query.is_some() && rng.below(3) != 0 {
            e.input("Escape", 0, None);
        }
        invariants(&e);
    }
    // Every clean buffer with a file matches its file on disk.
    e.input("Escape", 0, None);
    let _ = e.run(SaveAllDirtyBuffers);
    for f in e.files.iter() {
        if let Some(path) = f.doc.path()
            && !f.doc.buffer.is_dirty()
            && path.exists()
        {
            assert_eq!(std::fs::read(path).unwrap(), f.doc.buffer.bytes().as_ref());
        }
    }
    let temporary = std::fs::read_dir(dir.path())
        .unwrap()
        .filter(|d| {
            d.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".5ed-save.")
        })
        .count();
    assert_eq!(temporary, 0);
}

#[test]
fn long_editor_session_keeps_panes_views_and_files_consistent() {
    for seed in 1..=3 {
        session(seed, 2500);
    }
}

#[test]
#[ignore = "heavy: run with --ignored"]
fn very_long_editor_session() {
    for seed in 100..110 {
        session(seed, 30_000);
    }
}

#[test]
fn clipboard_history_keeps_64_entries_and_16_mib() {
    let mut e = editor(b"");
    for i in 0..100 {
        e.accept_selection(format!("<{i}>"));
    }
    e.input("V", CONTROL, None);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..130 {
        seen.insert(e.buffer().bytes().into_owned());
        e.input("V", CONTROL | SHIFT, None);
    }
    assert_eq!(seen.len(), 64);
    assert!(seen.contains(b"<99>".as_slice()) && seen.contains(b"<36>".as_slice()));
    assert!(!seen.contains(b"<35>".as_slice()));

    // Large entries: the newest always stays, older ones fit in 16 MiB.
    let mut e = editor(b"");
    for c in ["a", "b", "c"] {
        e.accept_selection(c.repeat(7 << 20));
    }
    e.input("V", CONTROL, None);
    let mut lens = std::collections::HashSet::new();
    for _ in 0..4 {
        lens.insert(e.buffer().bytes()[0]);
        e.input("V", CONTROL | SHIFT, None);
    }
    assert_eq!(lens.len(), 2, "only the two newest 7 MiB entries fit");
    let mut e = editor(b"");
    e.accept_selection("big".repeat(8 << 20));
    e.input("V", CONTROL, None);
    assert_eq!(
        e.buffer().len(),
        24 << 20,
        "the newest entry is never dropped"
    );
}

#[test]
fn search_results_stop_at_the_documented_limit() {
    let mut e = editor(&b"hit ".repeat(60_000));
    e.input("F", CONTROL | SHIFT, None);
    answer(&mut e, "hit");
    let list = e.session.jump_list.unwrap();
    assert_eq!(e.files[list].list.hits.len(), 50_000);
    assert!(e.files[list].doc.buffer.len() <= 32 << 20);
    // Visiting results past the end keeps positions in bounds.
    e.input("M", ALT | SHIFT, None);
    for _ in 0..10 {
        e.input("N", ALT | SHIFT, None);
    }
    invariants(&e);
}

#[test]
fn many_open_close_cycles_release_buffers() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = editor(b"");
    e.build.directory = dir.path().into();
    for i in 0..300 {
        let path = dir.path().join(format!("f{}.c", i % 7));
        std::fs::write(&path, format!("int v{i};\n")).unwrap();
        e.open(&path, Some(0)).unwrap();
        e.poll();
        if e.files.len() > 6 {
            let id = e.files[2].id;
            e.kill(id, false).unwrap();
        }
        invariants(&e);
    }
    assert!(e.files.len() <= 6);
}
