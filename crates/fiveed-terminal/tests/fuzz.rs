//! Deterministic seeded hostile-input tests for the terminal parser and emulator.
use fiveed_terminal::{Emulator, Mouse, line_text};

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
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }
}

const ALPHABET: &[u8] = b"\x1b[0123456789;:?><=!@ABCDEFGHIJKLMPSTXYZabcdfghlmnprstuvx~$\"\\]P_^()#087\r\n\t\x07\x18\x1a\x7f\x80\x9b\xc2\xe0\xf0\xff #`";

fn random_stream(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        if rng.below(8) == 0 {
            out.push((rng.next() & 0xff) as u8);
        } else {
            out.push(ALPHABET[rng.below(ALPHABET.len() as u32) as usize]);
        }
    }
    out
}

#[test]
fn random_escape_streams_never_panic() {
    for seed in 1..=16u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let rows = (rng.below(30) + 2) as u16;
        let cols = (rng.below(70) + 2) as u16;
        let history = [0usize, 3, 40][rng.below(3) as usize];
        let mut term = Emulator::new(rows, cols, history);
        for _ in 0..30 {
            let stream = random_stream(&mut rng, 256);
            for chunk in stream.chunks(7) {
                term.process(chunk);
            }
            // Exercise the read-only views the pane uses.
            let _ = term.contents();
            let _ = term.title();
            for r in 0..rows as usize {
                let line = term.view_line(r, 0);
                let _ = line_text(line, false);
            }
            let _ = term.take_reply();
            if rng.below(4) == 0 {
                term.resize((rng.below(40) + 2) as u16, (rng.below(80) + 2) as u16);
            }
        }
    }
}

#[test]
fn huge_graphics_params_are_bounded_work() {
    let mut term = Emulator::new(24, 80, 10);
    let start = std::time::Instant::now();
    // Insert, delete, erase, scroll and repeat with the largest accepted params.
    for seq in [
        b"\x1b[999999@".as_slice(),
        b"\x1b[999999P",
        b"\x1b[999999X",
        b"\x1b[999999L",
        b"\x1b[999999M",
        b"\x1b[999999S",
        b"\x1b[999999T",
        b"\x1b[999999b",
        b"\x1b[999999I",
        b"\x1b[999999Z",
        b"\x1b[999999C",
        b"\x1b[999999D",
        b"\x1b[999999;999999H",
        b"\x1b[999999;999999r",
        b"\x1b[999999;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1m",
    ] {
        for _ in 0..20 {
            term.process(seq);
        }
    }
    assert!(
        start.elapsed() < std::time::Duration::from_secs(2),
        "hostile CSI parameters took {:?}",
        start.elapsed()
    );
}

#[test]
fn overlong_utf8_cannot_store_control_characters() {
    let mut term = Emulator::new(2, 10, 0);
    // Overlong encodings of ESC (U+001B), BEL (U+0007) and NUL.
    term.process(b"\xe0\x80\x9b\xe0\x80\x87\xc0\x80");
    let text = term.contents();
    assert!(
        !text.chars().any(|c| c.is_control()),
        "control character stored in cells: {text:?}"
    );
    assert!(!term.take_reply().contains(&0x1b));
}

#[test]
fn title_and_osc_strings_drop_control_characters() {
    let mut term = Emulator::new(2, 10, 0);
    term.process(b"\x1b]2;ok\xc2\x9b\x7f\x07");
    let title = term.title().to_string();
    assert!(title.contains("ok"));
    assert!(!title.chars().any(|c| c.is_control()), "title {title:?}");
    // OSC 52 (clipboard) and OSC 8 (hyperlinks) must not alter the title.
    term.process(b"\x1b]52;c;YWJj\x07\x1b]8;;https://example.invalid\x07x\x1b]8;;\x07");
    assert!(!term.title().contains("YWJj"));
    assert!(!term.title().contains("example"));
}

#[test]
fn extreme_resize_is_clamped() {
    let mut term = Emulator::new(2, 2, 4);
    term.resize(u16::MAX, u16::MAX);
    let (rows, cols) = term.size();
    assert!(rows <= 512 && cols <= 1024, "{rows}x{cols}");
    term.resize(0, 0);
    let (rows, cols) = term.size();
    assert!(rows >= 1 && cols >= 1);
}

#[test]
fn extremal_view_and_selection_queries_stay_bounded() {
    let mut term = Emulator::new(4, 10, 5);
    term.process(b"hello\r\nworld");
    // Huge row and scrollback offsets must not overflow or panic.
    let _ = term.view_line(usize::MAX, usize::MAX);
    let _ = term.view_line(0, usize::MAX);
    let _ = term.view_line(usize::MAX, 0);
    // A selection range spanning the whole id space is clamped to real lines.
    let text = term.select_text((i64::MIN, 0), (i64::MAX, 0));
    assert!(text.len() < 1024, "{}", text.len());
    assert_eq!(fiveed_terminal::word_range(&[], 0), (0, 0));
}

#[test]
fn hostile_repeats_are_bounded_and_leave_a_usable_screen() {
    use std::time::{Duration, Instant};
    // Repeated full resets clear two grids per two-byte sequence.
    let mut term = Emulator::new(128, 256, 10);
    let start = Instant::now();
    term.process(&b"\x1bc".repeat(4000));
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "repeated ESC c took {:?}",
        start.elapsed()
    );
    term.process(b"\x1b[2J\x1b[Hok");
    assert_eq!(term.contents(), "ok");
    assert_eq!(term.cursor_position(), (0, 2));

    // Region scroll sequences with the largest accepted repeat count.
    let seq = b"\x1b[99999S\x1b[99999T\x1b[99999L\x1b[99999M".repeat(1000);
    let start = Instant::now();
    term.process(&seq);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "scroll sequences took {:?}",
        start.elapsed()
    );
    let (row, col) = term.cursor_position();
    assert!(row < 128 && col < 256);
    term.process(b"\x1b[2J\x1b[Hok");
    assert_eq!(term.contents(), "ok");

    // REP in insert mode shifts the row on every repetition.
    let mut term = Emulator::new(128, 256, 0);
    let start = Instant::now();
    term.process(b"x\x1b[4h\x1b[999999b");
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "insert-mode REP took {:?}",
        start.elapsed()
    );
    let (row, col) = term.cursor_position();
    assert!(row < 128 && col < 256);
    term.process(b"\x1b[?4l\x1b[2J\x1b[Hok");
    assert_eq!(term.contents(), "ok");
}

#[test]
fn mouse_encoding_handles_extreme_coordinates() {
    let mut term = Emulator::new(2, 2, 0);
    term.process(b"\x1b[?1000h\x1b[?1006h");
    let report = term.encode_mouse(Mouse::Press, Some(0), 0, i32::MAX, i32::MAX);
    assert!(!report.is_empty());
    let _ = term.encode_mouse(Mouse::Press, Some(0), 0, -50, -50);
}

#[test]
fn narrow_resize_does_not_amplify_retained_scrollback() {
    use std::time::{Duration, Instant};
    // Fill scrollback with full-width hard lines. Narrowing to 2 columns would
    // expand this into millions of rows if reflow materialised everything
    // before trimming.
    let mut term = Emulator::new(24, 1024, 5000);
    let line = [vec![b'x'; 1023], b"\r\n".to_vec()].concat();
    let chunk = line.repeat(64);
    for _ in 0..78 {
        term.process(&chunk);
    }
    term.process(&line.repeat(32));
    assert_eq!(term.scrollback_count(), 5000);
    let start = Instant::now();
    term.resize(24, 2);
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(2),
        "narrow resize took {elapsed:?}"
    );
    assert_eq!(term.size(), (24, 2));
    assert!(term.scrollback_count() <= 5000);
    for r in 0..24 {
        assert!(line_text(term.view_line(r, 0), false).chars().count() <= 2);
    }
    let (row, col) = term.cursor_position();
    assert!(row < 24 && col < 2);
    // The terminal stays usable after the bounded reflow.
    term.process(b"\x1b[2J\x1b[Hok");
    assert_eq!(term.contents(), "ok");
}

#[test]
fn narrow_resize_bounds_a_single_huge_wrapped_line() {
    use std::time::{Duration, Instant};
    let mut term = Emulator::new(8, 512, 5000);
    let chunk = vec![b'y'; 64 * 512];
    for _ in 0..78 {
        term.process(&chunk);
    }
    term.process(&vec![b'y'; 32 * 512]);
    let start = Instant::now();
    term.resize(8, 2);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "wrapped-line narrow resize took {:?}",
        start.elapsed()
    );
    assert_eq!(term.size(), (8, 2));
    assert!(term.scrollback_count() <= 5000);
    for r in 0..8 {
        let text = line_text(term.view_line(r, 0), false);
        assert!(text.len() <= 2, "{text:?}");
    }
    let (row, col) = term.cursor_position();
    assert!(row < 8 && col < 2);
}
