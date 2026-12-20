//! Deterministic seeded hostile-input tests for layout, wrapping, indentation
//! and search/replace paths.
use super::*;
use crate::command;
use std::time::{Duration, Instant};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 16) as u32
    }
    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n.max(1)
    }
}

const PIECES: &[&[u8]] = &[
    b"a",
    b"word",
    b" ",
    b"\t",
    b"\n",
    b"\r\n",
    b"{",
    b"}",
    b"(",
    b")",
    b"\"",
    b"'",
    b"/*",
    b"*/",
    b"//",
    b"\\",
    b";",
    b",",
    b"\xff",
    b"\xc3\xa9",
    b"\xe4\xb8\xad",
    b"e\xcc\x81",
    b"\0",
];

fn random_text(rng: &mut Rng, pieces: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..pieces {
        if rng.below(8) == 0 {
            out.push((rng.next() & 0xff) as u8);
        } else {
            out.extend_from_slice(PIECES[rng.below(PIECES.len())]);
        }
    }
    out
}

#[test]
fn wrapping_and_cursor_motion_on_pathological_lines() {
    let mut cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        vec![b'x'; 60_000],
        vec![b' '; 40_000],
        vec![b'\t'; 20_000],
        b"e\xcc\x81".repeat(20_000),
        vec![0xff; 20_000],
        {
            let mut line = vec![b'a'; 15_000];
            line.extend(vec![b' '; 15_000]);
            line
        },
    ];
    let mut rng = Rng(0x5eed_cafe_f00d_1234);
    for _ in 0..8 {
        cases.push(random_text(&mut rng, 200));
    }
    for bytes in cases {
        let mut e = editor(&bytes);
        let id = e.panes[0].file;
        e.files[id].wrap = Some(true);
        set_pane_cols(&mut e, 0, 32);
        let shape = e.shape(0);
        let len = bytes.len();
        let started = Instant::now();
        for pos in [0, len / 2, len] {
            let (line, sub, col) = shape.locate(pos);
            let rows = shape.rows(line);
            assert!(!rows.is_empty());
            assert!(sub < rows.len(), "sub {sub} rows {}", rows.len());
            let _ = shape.position_in(&rows[sub], col);
            let _ = shape.vertical(pos, 3, true, col);
            let mut top = (0, 0);
            shape.keep_visible(&mut top, line, sub, 5);
        }
        let rows = shape.rows(0);
        assert!(!rows.is_empty());
        // Every row range must stay inside the line.
        let mut last = 0;
        for row in &rows {
            assert!(row.start <= row.skip && row.skip <= row.end && row.end <= len);
            assert!(row.start >= last, "rows must advance");
            last = row.end;
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "pathological wrap took {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn giant_single_line_wrap_is_capped_and_bounded() {
    // With a narrow column count the row list is capped, and the remainder
    // stays reachable as the final row without scanning the whole line.
    let bytes = vec![b'x'; 1 << 20];
    let mut e = editor(&bytes);
    let id = e.panes[0].file;
    e.files[id].wrap = Some(true);
    set_pane_cols(&mut e, 0, 4);
    let shape = e.shape(0);
    let started = Instant::now();
    let rows = shape.rows(0);
    assert!(rows.len() <= 8193, "{} rows", rows.len());
    assert_eq!(rows.last().unwrap().end, bytes.len());
    let (line, sub, col) = shape.locate(bytes.len());
    assert_eq!(line, 0);
    assert!(sub < rows.len());
    assert!(col > 0);
    let _ = shape.position_in(&rows[sub], col);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "giant line wrap took {:?}",
        started.elapsed()
    );
}

#[test]
fn untrusted_labels_drop_control_characters() {
    assert_eq!(clean_controls("ok"), "ok");
    assert_eq!(
        clean_controls("a\x1b[31m\nb\u{9b}"),
        "a\u{fffd}[31m\u{fffd}b\u{fffd}"
    );
    assert_eq!(
        clean_multiline("line\x1b\x07\nnext\tok"),
        "line\u{fffd}\u{fffd}\nnext\tok"
    );
    let lines = clean_lines("a\x1b\nb", 4);
    assert_eq!(lines, "a\u{fffd}…");
    assert!(!lines.chars().any(|c| c.is_control() && c != '\n'));
    let text = crate::git::preview_line("x\x1b[31m\tlong");
    assert!(!text.chars().any(char::is_control));
    assert!(text.contains("    "));
    let huge = crate::git::preview_line(&"y".repeat(10_000));
    assert!(huge.len() <= 4099 && huge.ends_with('…'));
    let buf = Buffer::new(b"\x1b[31merr\nlong".to_vec());
    let shown = display_line(&buf, 0);
    assert!(!shown.chars().any(char::is_control));
    let cap = chrome::keycap("Bad\x1b[31m\nKey", 0);
    assert!(!cap.chars().any(char::is_control), "{cap:?}");
    assert!(chrome::keycap(&"K".repeat(5000), 0).chars().count() <= 65);
    let long = "é".repeat(2000);
    let cut = clean_limited(&long, 1024);
    assert!(cut.len() <= 1027 && cut.ends_with('…'));
    assert!(std::str::from_utf8(cut.as_bytes()).is_ok());
    let commits = crate::start::parse_log(
        "abc\tHEAD -> main\x1b[31m\tsubject\x07with\x1b[0m ctrl\t123\n",
        "repo\x1b",
        now_secs_for_test(),
    );
    assert_eq!(commits.len(), 1);
    assert!(!commits[0].branch.chars().any(char::is_control));
    assert!(!commits[0].summary.chars().any(char::is_control));
    assert!(!commits[0].repo.chars().any(char::is_control));
}

fn now_secs_for_test() -> u64 {
    200
}

#[test]
fn indentation_on_hostile_code_never_panics() {
    let mut rng = Rng(0x1234_5678_9abc_def0);
    let mut cases: Vec<Vec<u8>> = vec![
        vec![b'{'; 20_000],
        vec![b'}'; 20_000],
        vec![b'('; 20_000],
        b"{ \"unterminated\n/* open comment\n".repeat(1000),
        b"if (a) {\n\tb();\n}\n".repeat(2000),
        vec![0xff; 20_000],
    ];
    for _ in 0..8 {
        cases.push(random_text(&mut rng, 300));
    }
    for bytes in cases {
        let mut e = editor(&bytes);
        mark_code(&mut e);
        e.files[0].indent(0, command::IndentMode::WholeFile, &Config::default(), 4);
        // Every cursor position must stay inside the buffer.
        assert!(cursor(&e) <= e.buffer().len());
        let cfg = Config::parse("indent_with_tabs=true;indent_width=8;").unwrap();
        e.files[0].indent(0, command::IndentMode::WholeFile, &cfg, 8);
        assert!(cursor(&e) <= e.buffer().len());
    }
}

#[test]
fn query_and_replace_inputs_are_capped() {
    let huge = "x".repeat(MAX_QUERY_INPUT + 100);
    let mut e = editor(b"abc");
    e.run(CommandLister).unwrap();
    e.input("", 0, Some(&huge));
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);
    set_clipboard(&mut e, "y".repeat(MAX_QUERY_INPUT + 100));
    e.input("V", CONTROL, None);
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);
    e.input("Escape", 0, None);

    // Multi-byte text is cut on a character boundary.
    let mut e = editor(b"abc");
    e.run(CommandLister).unwrap();
    e.input("", 0, Some(&"é".repeat(MAX_QUERY_INPUT)));
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);
    assert!(std::str::from_utf8(query_field(&e).as_bytes()).is_ok());
    e.input("", 0, Some("x"));
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);

    let mut e = editor(b"abc");
    e.run(ReplaceInBuffer).unwrap();
    set_clipboard(&mut e, "z".repeat(MAX_QUERY_INPUT + 100));
    e.input("V", CONTROL, None);
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);
    e.input("", 0, Some(&huge));
    assert_eq!(query_field(&e).len(), MAX_QUERY_INPUT);
}

#[test]
fn search_and_replace_on_binary_and_pathological_buffers() {
    let cases: Vec<Vec<u8>> = vec![
        vec![0; 50_000],
        vec![b'a'; 50_000],
        b"a\0b\xffa\xc3\xa9a".repeat(1000),
        b"e\xcc\x81".repeat(10_000),
    ];
    for bytes in cases {
        let mut e = editor(&bytes);
        e.run(ReplaceInBuffer).unwrap();
        answer(&mut e, "a");
        answer(&mut e, "xy");
        assert!(!query_open(&e));
        // Search forwards and backwards at the end of the buffer.
        e.run(GotoEndOfFile).unwrap();
        answer(&mut e, "xy");
        e.run(ReverseSearch).unwrap();
        answer(&mut e, "xy");
        assert!(cursor(&e) <= e.buffer().len());
    }
    // Overlapping matches and a replacement containing the needle terminate.
    let mut e = editor(b"aaaa");
    e.run(ReplaceInBuffer).unwrap();
    answer(&mut e, "aa");
    answer(&mut e, "aaa");
    check(&e, b"aaaaaa");
}
