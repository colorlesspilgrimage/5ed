//! Deterministic seeded hostile-input tests for the 5ed config parser.
use fiveed_config::{Bindings, Config, Value};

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

const TOKENS: &[&str] = &[
    "a",
    "b",
    "version",
    "keys_global",
    "defcolor_back",
    "=",
    ";",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    ":",
    ",",
    ".",
    "\"",
    "\\",
    "n",
    "t",
    "0",
    "-",
    "0x",
    "FFFFFFFF",
    "99999999999999999999",
    "true",
    "false",
    "// comment\n",
    "\n",
    " ",
    "\0",
    "é",
    "\u{1b}",
    "😀",
    "π",
    "_",
    "00",
];

fn random_config(rng: &mut Rng, tokens: usize) -> String {
    let mut out = String::new();
    for _ in 0..tokens {
        out.push_str(TOKENS[rng.below(TOKENS.len() as u32) as usize]);
        if rng.below(4) == 0 {
            out.push(' ');
        }
    }
    out
}

fn exercise(cfg: &Config) {
    for key in [
        "a",
        "b",
        "version",
        "keys_global",
        "defcolor_back",
        "defcolor_back_cycle",
        "x",
        "missing",
    ] {
        let _ = cfg.get(key);
        let _ = cfg.string(key);
        let _ = cfg.number(key);
        let _ = cfg.flag(key, true);
        for slot in [0usize, 1, 7, usize::MAX] {
            let _ = cfg.color(key, slot);
        }
    }
    let (bindings, errors) = Bindings::load(cfg);
    let _ = errors.len();
    let _ = bindings.count();
    for map in [
        "keys_global",
        "keys_file",
        "keys_code",
        "keys_agent",
        "keys_git",
        "other",
    ] {
        let _ = bindings.resolve(map, "A", fiveed_config::CONTROL);
        let _ = bindings.chords(map, fiveed_config::Command::CommandLister);
    }
}

#[test]
fn seeded_random_config_text_never_panics() {
    for seed in 1..=64u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let n = 5 + rng.below(120) as usize;
        let text = random_config(&mut rng, n);
        if let Ok(cfg) = Config::parse(&text) {
            exercise(&cfg);
        }
    }
}

#[test]
fn extreme_nesting_quotes_and_numbers_are_rejected_cleanly() {
    for text in [
        format!("a={};", "{".repeat(100_000)),
        format!("a={};", "{\"".repeat(50_000)),
        format!("a=\"{}\";", "\\\\".repeat(50_000)),
        "a=9999999999999999999999999999999999999999;".into(),
        "a=0xFFFFFFFFFFFFFFFFFFFFFFFF;".into(),
        "a=-0xFFFFFFFF;".into(),
        "a=\"\x00\";".into(),
        "version(4294967295);".into(),
        "a=b[4294967295];".into(),
    ] {
        if let Ok(cfg) = Config::parse(&text) {
            exercise(&cfg);
        }
    }
    // Unterminated constructs at EOF are errors, not hangs.
    for text in [
        "a=\"\\", "a=\"", "a={.", "a={.x=", "a={x", "version(", "a=//",
    ] {
        assert!(Config::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn references_and_color_cycles_terminate() {
    let cfg = Config::parse(
        "a=a; b=c; c=b; d[0]=1; d[1]=2; e={d,d,d}; f={\"x\"}; g=\"\\n\"; h={.a=1,.b={.c=2}};",
    )
    .unwrap();
    assert_eq!(cfg.get("a"), None);
    assert_eq!(cfg.get("b"), None);
    assert_eq!(cfg.get("c"), None);
    assert_eq!(cfg.color("e", usize::MAX), Some(1));
    assert!(cfg.flag("g", true));
    assert!(matches!(cfg.get("h"), Some(Value::List(_))));
    // A self-referential palette entry must not loop forever either.
    let cfg = Config::parse("p={q}; q={p}; p[0]={p};").unwrap();
    assert_eq!(cfg.color("p", 0), None);
}

#[test]
fn paths_load_refuses_oversized_config_files() {
    use fiveed_config::Paths;
    let dir = std::env::temp_dir().join(format!("fiveed-config-cap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.5ed");
    std::fs::write(&big, vec![b' '; (4 << 20) + 1]).unwrap();
    let paths = Paths(vec![dir.clone()]);
    let err = paths.load("big.5ed").unwrap_err();
    assert!(err.contains("too large"), "{err}");
    std::fs::write(dir.join("ok.5ed"), "version(1); a = \"x\";").unwrap();
    assert!(paths.load("ok.5ed").is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
