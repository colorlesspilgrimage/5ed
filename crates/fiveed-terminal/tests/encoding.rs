//! Keys, mouse reports, selection and replies, ported from the C++ test.
use fiveed_config::{ALT, CONTROL, SHIFT};
use fiveed_terminal::{Emulator, Mouse, word_range};

fn feed(t: &mut Emulator, s: &str) {
    t.process(s.as_bytes())
}
fn esc(b: &[u8]) -> String {
    b.iter()
        .map(|&c| match c {
            0x1b => "\\e".into(),
            0x20..0x7f if c != b'\\' => (c as char).to_string(),
            _ => format!("\\x{c:02x}"),
        })
        .collect()
}

#[test]
fn keys() {
    let mut t = Emulator::new(3, 10, 0);
    let k = |t: &Emulator, key, mods| esc(&t.encode_key(key, mods, None));
    let cases: &[(&str, u8, &str)] = &[
        ("Return", 0, "\\x0d"),
        ("Escape", 0, "\\e"),
        ("Backspace", 0, "\\x7f"),
        ("Backspace", CONTROL, "\\x08"),
        ("Backspace", ALT, "\\e\\x7f"),
        ("Tab", 0, "\\x09"),
        ("Tab", SHIFT, "\\e[Z"),
        ("Up", 0, "\\e[A"),
        ("Down", 0, "\\e[B"),
        ("Right", 0, "\\e[C"),
        ("Left", 0, "\\e[D"),
        ("Home", 0, "\\e[H"),
        ("End", 0, "\\e[F"),
        ("Up", CONTROL, "\\e[1;5A"),
        ("Left", SHIFT | ALT, "\\e[1;4D"),
        ("Insert", 0, "\\e[2~"),
        ("Delete", 0, "\\e[3~"),
        ("Delete", CONTROL, "\\e[3;5~"),
        ("PageUp", 0, "\\e[5~"),
        ("PageDown", 0, "\\e[6~"),
        ("F1", 0, "\\eOP"),
        ("F4", 0, "\\eOS"),
        ("F1", SHIFT, "\\e[1;2P"),
        ("F5", 0, "\\e[15~"),
        ("F12", 0, "\\e[24~"),
        ("F5", CONTROL, "\\e[15;5~"),
        ("A", CONTROL, "\\x01"),
        ("C", CONTROL, "\\x03"),
        ("Z", CONTROL | SHIFT, "\\x1a"),
        ("Space", CONTROL, "\\x00"),
        ("LeftBracket", CONTROL, "\\e"),
        ("BackwardSlash", CONTROL, "\\x1c"),
        ("ForwardSlash", CONTROL, "\\x1f"),
        ("X", ALT, "\\ex"),
        ("X", ALT | SHIFT, "\\eX"),
        ("1", ALT, "\\e1"),
        ("Period", ALT, "\\e."),
        ("X", CONTROL | ALT, "\\e\\x18"),
        ("A", 0, ""),
        ("A", SHIFT, ""),
        ("Shift", 0, ""),
        ("Control", 0, ""),
    ];
    for &(key, mods, want) in cases {
        assert_eq!(k(&t, key, mods), want, "{key} {mods}");
    }
    feed(&mut t, "\x1b[?1h");
    assert_eq!(k(&t, "Up", 0), "\\eOA");
    assert_eq!(k(&t, "Home", 0), "\\eOH");
    assert_eq!(k(&t, "Up", CONTROL), "\\e[1;5A");
    assert!(t.paste_markers().is_none());
    feed(&mut t, "\x1b[?2004h");
    assert!(t.paste_markers().is_some());
}

#[test]
fn mouse() {
    let mut t = Emulator::new(24, 80, 100);
    let m = |t: &Emulator, kind, button, mods, x, y| esc(&t.encode_mouse(kind, button, mods, x, y));
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 0, 0), "");
    feed(&mut t, "\x1b[?1000h");
    assert_eq!(t.mouse_mode(), 1000);
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 0, 0), "\\e[M !!");
    assert_eq!(m(&t, Mouse::Press, Some(2), 0, 9, 4), "\\e[M\"*%");
    assert_eq!(m(&t, Mouse::Release, Some(0), 0, 9, 4), "\\e[M#*%");
    assert_eq!(m(&t, Mouse::WheelUp, None, 0, 1, 1), "\\e[M`\"\"");
    assert_eq!(m(&t, Mouse::WheelDown, None, 0, 1, 1), "\\e[Ma\"\"");
    assert_eq!(
        m(&t, Mouse::Press, Some(0), SHIFT | CONTROL, 0, 0),
        "\\e[M4!!"
    );
    assert_eq!(m(&t, Mouse::Motion, Some(0), 0, 3, 3), "");
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 300, 2), "");
    feed(&mut t, "\x1b[?1002h");
    assert_eq!(m(&t, Mouse::Motion, Some(0), 0, 3, 3), "\\e[M@$$");
    assert_eq!(m(&t, Mouse::Motion, None, 0, 3, 3), "");
    feed(&mut t, "\x1b[?1003h");
    assert_eq!(m(&t, Mouse::Motion, None, 0, 3, 3), "\\e[MC$$");
    feed(&mut t, "\x1b[?1006h");
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 0, 0), "\\e[<0;1;1M");
    assert_eq!(m(&t, Mouse::Release, Some(0), 0, 0, 0), "\\e[<0;1;1m");
    assert_eq!(
        m(&t, Mouse::Press, Some(2), ALT, 299, 49),
        "\\e[<10;300;50M"
    );
    assert_eq!(m(&t, Mouse::Motion, Some(0), 0, 5, 6), "\\e[<32;6;7M");
    assert_eq!(m(&t, Mouse::WheelUp, None, 0, 5, 6), "\\e[<64;6;7M");
    assert_eq!(m(&t, Mouse::WheelDown, None, CONTROL, 5, 6), "\\e[<81;6;7M");
    feed(&mut t, "\x1b[?1006l\x1b[?1015h");
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 0, 0), "\\e[32;1;1M");
    feed(&mut t, "\x1b[?1015l\x1b[?1005h");
    assert_eq!(m(&t, Mouse::Press, Some(0), 0, 200, 0), "\\e[M \\xc3\\xa9!");
    feed(&mut t, "\x1b[?1003l");
    assert_eq!(t.mouse_mode(), 0);
    feed(&mut t, "\x1b[?1000h\x1b[?1000$p");
    assert_eq!(esc(&t.take_reply()), "\\e[?1000;1$y");
}

#[test]
fn selection() {
    let mut t = Emulator::new(3, 10, 5);
    feed(&mut t, "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
    assert_eq!((t.line_id(0, 0), t.line_id(1, 1)), (3, 3));
    assert_eq!(t.line_by_id(0).unwrap()[0].ch, u32::from('o'));
    assert!(t.line_by_id(-1).is_none() && t.line_by_id(6).is_none());
    assert_eq!(t.select_text((1, 1), (4, 1)), "wo\nthree\nfour\nfi");
    assert_eq!(t.select_text((4, 1), (1, 1)), "wo\nthree\nfour\nfi");
    feed(&mut t, "\r\nseven\r\neight\r\nnine\r\nten\r\neleven");
    assert!(t.line_by_id(0).is_none());
    feed(&mut t, "\x1b[?1049h\x1b[Halt");
    assert_eq!(t.line_id(2, 0), 2);
    assert_eq!(t.line_by_id(0).unwrap()[0].ch, u32::from('a'));

    let mut t = Emulator::new(4, 6, 0);
    feed(&mut t, "ab cdef  ghij\r\nnext");
    assert_eq!(t.select_text((0, 0), (3, 3)), "ab cdef  ghij\nnext");
    assert_eq!(t.select_text((0, 3), (1, 3)), "cdef  g");

    let mut t = Emulator::new(2, 12, 0);
    feed(&mut t, "ab \u{4e2d} cd/ef g");
    assert_eq!(t.select_text((0, 4), (0, 4)), "\u{4e2d}");
    let line = t.line_by_id(0).unwrap();
    assert_eq!(word_range(line, 7), (6, 10));
    assert_eq!(word_range(line, 2), (2, 2));
}

#[test]
fn replies() {
    let mut t = Emulator::new(3, 10, 0);
    for _ in 0..400 {
        feed(&mut t, "\x1b[6n");
    }
    assert!(t.take_reply().len() <= 1024);
}
