const SOUP_FRAGMENTS: &[&[u8]] = &[
    b" ",
    b"  ",
    b"\t",
    b"\n",
    b"\r\n",
    b"\r",
    b"\x0b",
    b"\x0c",
    b"\\",
    b"\\\n",
    b"\\\r\n",
    b"\\\r",
    b"a",
    b"x",
    b"_",
    b"$",
    b"id",
    b"L",
    b"R",
    b"U",
    b"u",
    b"u8",
    b"LR",
    b"uR",
    b"UR",
    b"u8R",
    b"Lx",
    b"int",
    b"if",
    b"else",
    b"return",
    b"static_assert",
    b"thread_local",
    b"true",
    b"false",
    b"defined",
    b"nullptr",
    b"sizeof",
    b"alignas",
    b"typeid",
    b"decltype",
    b"operator",
    b"delete",
    b"0",
    b"1",
    b"9",
    b"00",
    b"07",
    b"08",
    b"0x",
    b"0X",
    b"0x1F",
    b"0xg",
    b"012",
    b"123",
    b"1'0",
    b"u",
    b"U",
    b"l",
    b"L",
    b"ul",
    b"LL",
    b"llu",
    b"ULL",
    b"uLL",
    b"Lu",
    b"lU",
    b".",
    b"..",
    b"...",
    b".5",
    b"1.",
    b"1.5",
    b"e",
    b"E",
    b"e+",
    b"e-",
    b"1e5",
    b"f",
    b"F",
    b"\"",
    b"'",
    b"\"abc\"",
    b"'c'",
    b"\\\"",
    b"\\'",
    b"\\\\",
    b"\\x41",
    b"\\101",
    b"\\u00e9",
    b"\\U0001F600",
    b"R\"(",
    b")\"",
    b"R\"d(",
    b")d\"",
    b")d",
    b"(",
    b")",
    b"d",
    b"R\"",
    b"\"(",
    b"/*",
    b"*/",
    b"*",
    b"/",
    b"//",
    b"/**/",
    b"#",
    b"##",
    b"#include",
    b"#include <a.h>",
    b"#include \"a.h\"",
    b"<",
    b">",
    b"#define",
    b"#if",
    b"#error",
    b"#pragma",
    b"#elif",
    b"#endif",
    b"#ifdef",
    b"#undef",
    b"#line",
    b"#import",
    b"#using",
    b"#version",
    b"#unknown",
    b"# define",
    b"#\tinclude",
    b"#1",
    b"{",
    b"}",
    b"[",
    b"]",
    b";",
    b":",
    b"::",
    b",",
    b"?",
    b"~",
    b"!",
    b"!=",
    b"=",
    b"==",
    b"+",
    b"++",
    b"+=",
    b"-",
    b"--",
    b"-=",
    b"->",
    b"->*",
    b".*",
    b"&",
    b"&&",
    b"|",
    b"||",
    b"^",
    b"%",
    b"%=",
    b"*=",
    b"/=",
    b"<<",
    b">>",
    b"<=",
    b">=",
    b"<=>",
    b"<<=",
    b">>=",
    b"@",
    b"`",
    b"\x7f",
    b"\x01",
    b"\x00",
    b"\xc3\xa9",
    b"\xe2\x82\xac",
    b"\xff",
];
const EDGE_INPUTS: &[&[u8]] = &[
    b"",
    b" ",
    b"\n",
    b"\r\n\r\n",
    b"x",
    b"/*",
    b"/* unterminated",
    b"// no newline",
    b"\"unterminated",
    b"'",
    b"'\\",
    b"\"\\",
    b"R\"(raw",
    b"R\"x(raw)x\" tail",
    b"0x",
    b"1e",
    b"1e+",
    b".5",
    b"#",
    b"#define",
    b"#define A \\\n  1 \\\n  2\nint b;",
    b"\\",
    b"\t\t  \t",
    b"@ $ ` ?",
    b"((((((((((",
    b"}}}}}}}}",
    b"<<=>>= ->* .* ::",
    b"// \\",
    b"// \\\r",
    b"// \\\r\r",
    b"x // \\",
    b"#error",
    b"#error x",
    b"#include",
    b"#include <",
    b"#include \"",
    b"R\"",
    b"R\"(",
    b"R\"()",
    b"R\")",
    b"u8",
    b"u8R\"(",
    b"..",
    b"'a' \"b\"",
    b"0x1 1u",
    b"L1 \"x\"",
    b"#if defined",
    b"/**",
    b"/* *",
    b"#include <a.h> <b.h>",
];
const ALPHABET: &[u8] = b"abxzLRUuel09_$ \t\n\r\x0b\x0c#<>(){}[];,.+-*/%&|^!~=?:\"'\\@`xXeEfF";

use fiveed_syntax::{Kind, Lexer};
const BASIS: u64 = 0xcbf29ce484222325;
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
    fn chunk(&mut self) -> usize {
        match self.pick(6) {
            0 => 1,
            1 => 2,
            2 => 3,
            3 => 1 + self.pick(16),
            4 => 1 + self.pick(1000),
            _ => 1 + self.pick(5),
        }
    }
    fn text(&mut self, kind: usize, files: &[Vec<u8>]) -> Vec<u8> {
        let mut text = vec![];
        match kind {
            0 => {
                for _ in 0..self.pick(64) {
                    text.push(self.next() as u8)
                }
            }
            1 => {
                for _ in 0..self.pick(64) {
                    text.push(ALPHABET[self.pick(ALPHABET.len())])
                }
            }
            2 => {
                for _ in 0..self.pick(24) {
                    text.extend_from_slice(SOUP_FRAGMENTS[self.pick(SOUP_FRAGMENTS.len())])
                }
            }
            _ => {
                let source = &files[self.pick(files.len())];
                let len = self.pick(512);
                let start = self.pick(source.len() + 1);
                text.extend_from_slice(&source[start..(start + len).min(source.len())]);
                if kind == 4 {
                    for _ in 0..1 + self.pick(8) {
                        let at = self.pick(text.len() + 1);
                        match self.pick(5) {
                            0 => {
                                if at < text.len() {
                                    text[at] = self.next() as u8
                                }
                            }
                            1 => {
                                text.splice(
                                    at..at,
                                    SOUP_FRAGMENTS[self.pick(SOUP_FRAGMENTS.len())]
                                        .iter()
                                        .copied(),
                                );
                            }
                            2 => {
                                text.drain(at..(at + self.pick(16)).min(text.len()));
                            }
                            3 => {
                                // GCC evaluates the length argument of substr first.
                                let count = self.pick(32);
                                let i = self.pick(text.len() + 1);
                                let part = text[i..(i + count).min(text.len())].to_vec();
                                text.splice(at..at, part);
                            }
                            _ => text.truncate(at),
                        }
                    }
                }
            }
        }
        text
    }
}
fn feed(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h = (*h ^ b as u64).wrapping_mul(0x100000001b3)
    }
}
fn digest(h: &mut u64, src: &[u8], seed: u64) {
    let mut rng = Rng(seed);
    let mut tokens = Vec::new();
    let mut results = Vec::new();
    let mut lexer = Lexer::new(src);
    let mut left = rng.chunk();
    while let Some(token) = lexer.next() {
        tokens.push(token);
        if token.kind() == Kind::Eof {
            break;
        }
        left -= 1;
        if left == 0 && !lexer.saw_end() {
            results.push(0);
            left = rng.chunk();
        }
    }
    results.push(1);
    for _ in 0..2 {
        feed(h, &tokens.len().to_le_bytes());
        for t in &tokens {
            for n in [
                t.at(),
                t.end() - t.at(),
                t.kind().category() as usize,
                t.preprocessor() as usize,
                t.kind() as usize,
                0,
            ] {
                feed(h, &n.to_le_bytes());
            }
        }
    }
    feed(h, &results);
}

#[test]
fn cpp_golden_corpus_and_seeded_inputs() {
    let root = std::path::Path::new("../../src/base/tests");
    let expected = std::fs::read_to_string(root.join("lexer_golden.txt")).unwrap();
    let mut actual = String::new();
    let mut files = vec![];
    for line in expected.lines().filter(|s| s.starts_with("file ")) {
        let name = line.split_whitespace().nth(1).unwrap();
        let file = std::fs::read(root.join("lexer_data").join(name)).unwrap();
        let mut h = BASIS;
        for k in 1..=4 {
            digest(&mut h, &file, k)
        }
        actual.push_str(&format!("file {name} {h:016x}\n"));
        files.push(file);
    }
    let mut h = BASIS;
    for src in EDGE_INPUTS {
        for k in 1..=8 {
            digest(&mut h, src, k)
        }
    }
    digest(&mut h, b"int a\0b;", 3);
    actual.push_str(&format!("edge {h:016x}\n"));
    for kind in 0..5 {
        let mut h = BASIS;
        let mut rng = Rng(1000 + kind as u64);
        for _ in 0..30000 {
            let input = rng.text(kind, &files);
            digest(&mut h, &input, rng.next().wrapping_add(1))
        }
        actual.push_str(&format!("fuzz {kind} {} 30000 {h:016x}\n", 1000 + kind));
    }
    assert_eq!(actual, expected);
}
