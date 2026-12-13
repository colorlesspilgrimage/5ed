//! Replay the recorded program output used by the C++ terminal test and
//! compare the screen with what tmux showed for the same bytes.
use fiveed_terminal::{Emulator, line_text};
use std::{fs, path::PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/base/tests/term_streams")
}

fn dump(cols: u16, rows: u16, bytes: &[u8], step: usize) -> String {
    let mut term = Emulator::new(rows, cols, 0);
    for chunk in bytes.chunks(step) {
        term.process(chunk);
    }
    let mut out = String::new();
    for r in 0..rows as usize {
        out += &line_text(term.view_line(r, 0), false);
        out.push('\n');
    }
    let (y, x) = term.cursor_position();
    out + &format!("{x} {y}\n")
}

#[test]
fn recorded_streams_match_tmux() {
    let manifest = fs::read_to_string(dir().join("manifest.txt")).unwrap();
    let mut failures = vec![];
    let mut count = 0;
    for line in manifest.lines() {
        let mut f = line.split_whitespace();
        let (Some(name), Some(cols), Some(rows)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        let (cols, rows) = (cols.parse().unwrap(), rows.parse().unwrap());
        let bytes = fs::read(dir().join(format!("{name}.bin"))).unwrap();
        let want = fs::read_to_string(dir().join(format!("{name}.txt"))).unwrap();
        let whole = dump(cols, rows, &bytes, usize::MAX);
        if whole != want {
            failures.push(format!(
                "{name}: screen differs\n--- got\n{whole}--- want\n{want}"
            ));
        }
        if dump(cols, rows, &bytes, 1) != whole {
            failures.push(format!("{name}: byte-by-byte differs"));
        }
        count += 1;
    }
    assert!(count >= 8);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
