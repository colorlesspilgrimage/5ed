//! Deterministic seeded hostile-input tests for the C/C++ lexer and index.
use fiveed_syntax::Lexer;
use fiveed_syntax::index::Index;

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

const PIECES: &[&[u8]] = &[
    b"int",
    b"x",
    b"(",
    b")",
    b"{",
    b"}",
    b"[",
    b"]",
    b";",
    b"\"",
    b"'",
    b"\\",
    b"/*",
    b"*/",
    b"//",
    b"\n",
    b"#define",
    b"#include",
    b"<stdio.h>",
    b"R\"delim(raw)delim\"",
    b"L\"wide\"",
    b"u8\"utf\"",
    b"U'c'",
    b"0x",
    b"0b",
    b"123",
    b"1.2e-3f",
    b"\\\n",
    b"\0",
    b"\xff",
    b"\xc3\xa9",
    b" ",
    b"\t",
    b"'unterminated",
    b"\"unterminated",
    b"/*unterminated",
    b"R\"x(",
    b"$",
];

fn random_source(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..len {
        if rng.below(5) == 0 {
            out.push((rng.next() & 0xff) as u8);
        } else {
            out.extend_from_slice(PIECES[rng.below(PIECES.len() as u32) as usize]);
        }
    }
    out
}

fn exercise(src: &[u8]) {
    let tokens: Vec<_> = Lexer::new(src).collect();
    let mut last = 0;
    for t in &tokens {
        assert!(t.at() <= t.end() && t.end() <= src.len(), "token bounds");
        assert!(t.at() >= last, "tokens must advance: {last} -> {}", t.at());
        last = t.end();
        let _ = t.kind().category();
    }
    let index = Index::parse(src);
    for pos in [0, src.len() / 2, src.len(), usize::MAX] {
        let _ = index.at(pos);
        let _ = index.enclosing(pos).take(64).count();
    }
    for sym in index.symbols.iter().chain(&index.declarations) {
        assert!(sym.offset <= src.len());
    }
}

#[test]
fn seeded_random_sources_never_panic() {
    for seed in 1..=48u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let src = random_source(&mut rng, 80);
        exercise(&src);
    }
}

#[test]
fn pathological_sources_are_linear_and_bounded() {
    let cases: Vec<Vec<u8>> = vec![
        vec![b'('; 100_000],
        vec![b'{'; 100_000],
        b"/*".repeat(50_000),
        b"\"".repeat(100_000),
        vec![0xff; 100_000],
        b"#include <".repeat(10_000),
        b"R\"".repeat(50_000),
        format!("{}{}", "int ".repeat(20_000), ";").into_bytes(),
    ];
    for src in cases {
        exercise(&src);
    }
}

#[test]
fn unclosed_and_giant_tokens_stay_in_bounds() {
    let src = b"\"unterminated string with \\ escape and \0 nul and \xff bytes; // comment";
    let tokens: Vec<_> = Lexer::new(src).collect();
    assert!(tokens.iter().all(|t| t.end() <= src.len()));
    let index = Index::parse(src);
    assert!(index.at(src.len()).is_none());
    for t in &index.tokens {
        let _ = t.kind().category();
    }
}
