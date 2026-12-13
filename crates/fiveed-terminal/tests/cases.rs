//! Run the C++ emulator's test cases through the Rust emulator and compare
//! the parts both expose (screen text, cursor, alternate screen, scrollback
//! text and replies) with the C++ golden file.
use fiveed_terminal::Emulator;
use std::{fs, path::PathBuf};

type Case = (&'static str, u16, u16, usize, &'static [&'static [u8]]);
#[rustfmt::skip]
const CASES: &[Case] = &[
    ("plain text and newlines", 10, 4, 0, &[b"hello\x0d\x0aworld\x0d\x0a!"]),
    ("lf without cr", 10, 4, 0, &[b"ab\x0acd\x0a  ef"]),
    ("autowrap", 5, 3, 0, &[b"abcdefghijkl"]),
    ("pending wrap then cr", 5, 3, 0, &[b"abcde\x0dXY"]),
    ("autowrap off", 5, 3, 0, &[b"\x1b[?7labcdefgh\x1b[?7hZ"]),
    ("scroll off the top", 6, 3, 0, &[b"one\x0d\x0atwo\x0d\x0athree\x0d\x0afour\x0d\x0afive"]),
    ("backspace and tab", 20, 3, 0, &[b"ab\x08c\x09x\x09\x09y\x0d\x0a\x09z"]),
    ("cursor movement", 12, 6, 0, &[b"\x1b[3;5Hx\x1b[2Ay\x1b[3Bz\x1b[4Dw\x1b[2Cv\x1b[Gq\x1b[2;3H\x1b[Kk"]),
    ("cursor clamps", 8, 4, 0, &[b"\x1b[99;99Hx\x1b[0;0Hy\x1b[99Dz\x1b[99Cw"]),
    ("next and previous line", 8, 5, 0, &[b"\x1b[3;4H\x1b[2Eab\x1b[1Fcd"]),
    ("cha vpa hpa", 10, 5, 0, &[b"\x1b[4;6H\x1b[3Gx\x1b[2dy\x1b[8`z"]),
    ("erase in line", 10, 3, 0, &[b"0123456789\x1b[1;5H\x1b[K\x0d\x0a0123456789\x1b[2;5H\x1b[1K\x0d\x0a0123456789\x1b[3;5H\x1b[2K"]),
    ("erase in display", 8, 4, 0, &[b"aaaaaaaa\x0d\x0abbbbbbbb\x0d\x0acccccccc\x0d\x0adddddddd\x1b[2;4H\x1b[J"]),
    ("erase display up and all", 8, 4, 0, &[b"aaaaaaaa\x0d\x0abbbbbbbb\x0d\x0acccccccc\x0d\x0adddddddd\x1b[2;4H\x1b[1J", b"\x1b[2J"]),
    ("sgr colors", 20, 4, 0, &[b"\x1b[31mred\x1b[0m \x1b[1;42mbold on green\x1b[0m\x0d\x0a\x1b[90mgrey\x1b[107m on white\x1b[0m\x0d\x0a\x1b[7minv\x1b[27m \x1b[4mul\x1b[24m \x1b[9mst\x1b[0m"]),
    ("sgr 256 and truecolor", 24, 4, 0, &[b"\x1b[38;5;196mA\x1b[48;5;21mB\x1b[0m\x1b[38;2;10;20;30mC\x1b[48;2;1;2;3mD\x1b[0m\x0d\x0a\x1b[38:2::9:8:7mE\x1b[38:2:6:5:4mF\x1b[38:5:100mG\x1b[0mH"]),
    ("sgr reset and defaults", 16, 3, 0, &[b"\x1b[1;3;31;44mab\x1b[22;23;39;49mcd\x1b[mef\x1b[;mgh"]),
    ("sgr attrs", 20, 3, 0, &[b"\x1b[2mdim\x1b[22m\x1b[3mit\x1b[5mbl\x1b[8mhid\x1b[0m"]),
    ("bce erase uses background", 10, 3, 0, &[b"\x1b[44mab\x1b[K\x1b[2;1H\x1b[2J"]),
    ("insert and delete chars", 12, 3, 0, &[b"abcdefghij\x1b[1;4H\x1b[2@XY\x0d\x0aabcdefghij\x1b[2;4H\x1b[3P\x0d\x0aabcdefghij\x1b[3;4H\x1b[3X"]),
    ("insert and delete lines", 6, 5, 0, &[b"11\x0d\x0a22\x0d\x0a33\x0d\x0a44\x0d\x0a55\x1b[2;1H\x1b[L", b"\x1b[2M"]),
    ("scroll region", 6, 6, 0, &[b"top\x1b[2;5r\x1b[2;1Ha\x0d\x0ab\x0d\x0ac\x0d\x0ad\x0d\x0ae\x0d\x0af\x1b[6;1Hbottom"]),
    ("scroll region keeps scrollback clean", 6, 4, 10, &[b"a\x0d\x0ab\x0d\x0ac\x0d\x0ad\x1b[2;3r\x1b[3;1H\x0d\x0ax\x0d\x0ay"]),
    ("su and sd", 6, 4, 0, &[b"1\x0d\x0a2\x0d\x0a3\x0d\x0a4\x1b[2S", b"\x1b[1T"]),
    ("reverse index", 6, 3, 0, &[b"ab\x1b[1;1H\x1bMcd\x1b[3;1H\x1bMef"]),
    ("index and next line", 6, 3, 0, &[b"ab\x1bDc\x1bEd"]),
    ("save and restore cursor", 10, 4, 0, &[b"\x1b[2;3H\x1b[1;31m\x1b7\x1b[4;1H\x1b[0mz\x1b8y"]),
    ("save and restore cursor csi", 10, 4, 0, &[b"\x1b[2;3H\x1b[s\x1b[4;1Hq\x1b[uw"]),
    ("origin mode", 8, 6, 0, &[b"\x1b[2;4r\x1b[?6h\x1b[1;1Hx\x1b[9;9Hy\x1b[6n"]),
    ("tabs", 24, 3, 0, &[b"\x1b[3g\x1b[1;5H\x1bH\x1b[1;1H\x09a\x09\x09b\x1b[Z!"]),
    ("tab clear", 24, 3, 0, &[b"\x09x\x1b[g\x1b[1;1H\x09y"]),
    ("cht and cbt", 30, 3, 0, &[b"\x1b[2Ia\x1b[1Zb"]),
    ("repeat", 10, 3, 0, &[b"a\x1b[4bb\x1b[2b"]),
    ("utf-8 text", 12, 3, 0, &[b"h\xc3\xa9llo \xe2\x82\xac \xf0\x9f\x98\x80!"]),
    ("wide characters", 8, 4, 0, &[b"\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e\xe3\x81\xae\xe6\x97\xa5xy", b"\x1b[3;2Hab\x1b[3;1H\xe6\x97\xa5"]),
    ("wide character at the edge", 5, 3, 0, &[b"abcd\xe6\x97\xa5z"]),
    ("overwrite half of a wide character", 6, 2, 0, &[b"\xe6\x97\xa5\x1b[1;2Hx\x1b[2;1H\xe6\x97\xa5\x1b[2;1Hy"]),
    ("invalid utf-8", 12, 2, 0, &[b"a\xc3(b\xffc\xe2\x82d\xf8"]),
    ("dec line drawing", 8, 3, 0, &[b"\x1b(0lqqk\x0d\x0ax  x\x0d\x0amqqj\x1b(Bq"]),
    ("shift out and in", 8, 2, 0, &[b"\x1b)0a\x0eq\x0fq"]),
    ("alternate screen", 10, 4, 0, &[b"main text\x1b[?1049h\x1b[2;3Halt\x1b[2;1H", b"\x1b[?1049lback"]),
    ("alternate screen has no scrollback", 4, 2, 10, &[b"a\x0d\x0ab\x0d\x0ac\x1b[?1049h1\x0d\x0a2\x0d\x0a3\x0d\x0a4"]),
    ("alternate screen 47", 6, 3, 0, &[b"abc\x1b[?47hxyz\x1b[?47l"]),
    ("scrollback", 6, 3, 4, &[b"1\x0d\x0a2\x0d\x0a3\x0d\x0a4\x0d\x0a5\x0d\x0a6\x0d\x0a7\x0d\x0a8"]),
    ("scrollback limit", 4, 2, 2, &[b"1\x0d\x0a2\x0d\x0a3\x0d\x0a4\x0d\x0a5\x0d\x0a6"]),
    ("clear scrollback", 4, 2, 5, &[b"1\x0d\x0a2\x0d\x0a3\x0d\x0a4\x1b[3J"]),
    ("title", 8, 2, 0, &[b"\x1b]0;my title\x07x\x1b]02;second\x1b\x5cy\x1b]12345678901234567890;ignored\x07\x1b]2ignored\x07"]),
    ("osc is not drawn", 12, 2, 0, &[b"a\x1b]8;;http://x\x1b\x5clink\x1b]8;;\x1b\x5cb\x1b]52;c;aGk=\x07z"]),
    ("dcs and apc are skipped", 8, 2, 0, &[b"a\x1bP+q544e\x1b\x5cb\x1b_Gi=1;x\x1b\x5cc"]),
    ("cursor visibility", 8, 2, 0, &[b"\x1b[?25lx\x1b[?25h"]),
    ("bracketed paste mode", 8, 2, 0, &[b"\x1b[?2004h\x1b[?1004h\x1b[?1000h\x1b[?1006h\x1b[?1h\x1b="]),
    ("insert mode", 10, 2, 0, &[b"abcdef\x1b[1;3H\x1b[4hXY\x1b[4l"]),
    ("newline mode", 8, 3, 0, &[b"\x1b[20hab\x0acd"]),
    ("device status", 10, 4, 0, &[b"\x1b[3;4H\x1b[5n\x1b[6n\x1b[?6n"]),
    ("device attributes", 10, 2, 0, &[b"\x1b[c\x1b[0c\x1b[>c\x1bZ"]),
    ("mode query", 10, 2, 0, &[b"\x1b[?2004$p\x1b[?2004h\x1b[?2004$p\x1b[?9999$p\x1b[4$p"]),
    ("decaln", 5, 3, 0, &[b"\x1b#8"]),
    ("full reset", 8, 3, 0, &[b"\x1b[31mab\x1b[?7l\x1b[2;3r\x1bcc"]),
    ("unknown sequences are ignored", 12, 2, 0, &[b"a\x1b[?9999hb\x1b[99zc\x1b[ qd\x1b[!pe\x1b[>4;2mf"]),
    ("aborted sequences", 12, 2, 0, &[b"a\x1b[1\x18b\x1b[1\x1ac\x1b\x1b[31md"]),
    ("controls inside sequences", 12, 3, 0, &[b"\x1b[1\x0d;3Hx\x1b[2\x0aHy"]),
    ("too many parameters", 12, 2, 0, &[b"\x1b[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;20mx\x1b[99999999999999999999Hy"]),
    ("resize shrink and grow", 8, 4, 5, &[b"a\x0d\x0ab\x0d\x0ac\x0d\x0ad", b"<R:4x2>", b"<R:10x5>", b"x"]),
    ("resize keeps cursor visible", 6, 5, 5, &[b"1\x0d\x0a2\x0d\x0a3\x0d\x0a4\x0d\x0a5", b"<R:6x3>"]),
    ("resize on the alternate screen", 6, 4, 5, &[b"main\x1b[?1049halt", b"<R:4x2>", b"\x1b[?1049l"]),
    ("resize cuts a wide character", 6, 2, 0, &[b"abcd\xe6\x97\xa5", b"<R:5x2>"]),
    ("reflow joins a wrapped line", 8, 3, 5, &[b"abcdefghijkl", b"<R:12x3>", b"<R:5x3>", b"<R:20x3>"]),
    ("reflow keeps a hard break", 8, 4, 5, &[b"abcdefghij\x0d\x0axy", b"<R:12x4>", b"<R:4x4>"]),
    ("reflow moves the cursor with its character", 6, 4, 5, &[b"abcdefgh\x1b[2D", b"<R:4x4>", b"<R:10x4>", b"Z"]),
    ("reflow into the scrollback", 4, 3, 10, &[b"1111222233334444", b"<R:2x3>", b"<R:16x3>"]),
    ("reflow with a full row and the cursor after it", 4, 3, 5, &[b"abcd", b"<R:8x3>", b"ef", b"<R:2x3>"]),
    ("reflow keeps colors", 6, 3, 5, &[b"\x1b[31mredred\x1b[0mblue", b"<R:4x3>", b"<R:12x3>"]),
    ("reflow a wide character at the edge", 6, 3, 5, &[b"ab\xe6\x97\xa5\xe6\x97\xa5\xe6\x97\xa5x", b"<R:5x3>", b"<R:12x3>"]),
    ("reflow after a cleared line", 6, 3, 5, &[b"abcdefgh\x1b[1;1H\x1b[K", b"<R:10x3>"]),
    ("reflow on the alternate screen", 6, 3, 5, &[b"abcdefgh\x1b[?1049hxyz", b"<R:3x3>", b"\x1b[?1049l", b"<R:12x3>"]),
    ("resize resets the region", 6, 5, 0, &[b"\x1b[2;3r", b"<R:6x4>", b"\x1b[1;1H"]),
    ("full screen program", 20, 6, 0, &[b"\x1b[?1049h\x1b[2J\x1b[H\x1b[7m status \x1b[0m\x1b[3;1H\xe2\x94\x8c\xe2\x94\x80\xe2\x94\x90\x1b[4;1H\xe2\x94\x82 \xe2\x94\x82\x1b[5;1H\xe2\x94\x94\xe2\x94\x80\xe2\x94\x98\x1b[?25l"]),
];

fn run(case: &Case, step: usize) -> String {
    let &(_, cols, rows, scrollback, steps) = case;
    let mut term = Emulator::new(rows, cols, scrollback);
    let mut out = String::new();
    for (i, bytes) in steps.iter().enumerate() {
        let resize = std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.strip_prefix("<R:")?.strip_suffix('>')?.split_once('x'))
            .map(|(c, r)| (r.parse().unwrap(), c.parse().unwrap()));
        if let Some((r, c)) = resize {
            term.resize(r, c);
            out += "-- resize\n";
        } else {
            for chunk in bytes.chunks(step) {
                term.process(chunk)
            }
            out += &format!("-- step {i}\n");
        }
        out += &term.dump();
        term.take_reply();
    }
    out
}

fn golden() -> Vec<(String, String)> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/base/tests/term_golden.txt");
    let text = fs::read_to_string(path).unwrap();
    format!("\n{text}")
        .split("\n==== ")
        .skip(1)
        .map(|c| {
            let (name, body) = c.split_once('\n').unwrap();
            (name.to_owned(), body.to_owned())
        })
        .collect()
}

#[test]
fn cases_match_the_cpp_golden_file() {
    let golden = golden();
    assert_eq!(golden.len(), CASES.len());
    let mut failures = vec![];
    for (case, (name, want)) in CASES.iter().zip(&golden) {
        assert_eq!(case.0, name);
        let whole = run(case, usize::MAX);
        if run(case, 1) != whole {
            failures.push(format!("{name}: byte-by-byte differs"));
        }
        let want = want.trim_end_matches('\n');
        if whole.trim_end_matches('\n') != want {
            failures.push(format!("{name}\n--- got\n{whole}--- want\n{want}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} cases differ\n{}",
        failures.len(),
        failures.join("\n")
    );
}
