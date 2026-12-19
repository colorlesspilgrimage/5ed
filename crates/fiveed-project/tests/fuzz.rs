//! Deterministic seeded hostile-input tests for the project file parser and
//! diagnostic lines.
use fiveed_config::Config;
use fiveed_project::{Diagnostic, Project};
use std::{fs, path::Path};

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
    "version",
    "(",
    "2",
    ")",
    ";",
    "project_name",
    "=",
    "\"",
    "x",
    "\"",
    "{",
    "}",
    "[",
    "]",
    ".",
    "load_paths",
    "linux",
    "path",
    "relative",
    "true",
    "false",
    "recursive",
    "patterns",
    "blacklist_patterns",
    "*",
    "/*",
    "commands",
    "out",
    "save_dirty_files",
    "footer_panel",
    "cursor_at_end",
    "fkey_command",
    "user_name",
    "\\0",
    "\\n",
    "a",
    " ",
    "0x",
    "-1",
    "99999999999999999999",
    "//c\n",
    "é",
    "\u{1b}",
];

fn random_text(rng: &mut Rng, n: usize) -> String {
    let mut out = String::new();
    for _ in 0..n {
        out.push_str(TOKENS[rng.below(TOKENS.len() as u32) as usize]);
    }
    out
}

#[test]
fn seeded_project_files_never_panic() {
    for seed in 1..=40u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let dir = tempfile::tempdir().unwrap();
        let body = if seed % 2 == 0 {
            format!("version(2);{}", random_text(&mut rng, 40))
        } else {
            random_text(&mut rng, 60)
        };
        fs::write(dir.path().join("project.5ed"), body).unwrap();
        if let Ok(mut project) = Project::load(dir.path(), &Config::default()) {
            let _ = project.names().count();
            let _ = project.binding("F1");
            let _ = project.approved();
            // The reprint path re-parses and re-serializes the same source.
            let _ = project.reprint();
            project.approve();
        }
    }
}

#[test]
fn project_load_paths_scan_bounded_tree_without_panics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("src");
    fs::create_dir_all(src.join("deep")).unwrap();
    fs::write(src.join("a.cpp"), "int a;").unwrap();
    fs::write(src.join("deep/b.h"), "int b;").unwrap();
    fs::write(src.join("skip.tmp"), "x").unwrap();
    let text = r#"version(2);
        project_name = "hostile\0name";
        load_paths = {.linux = {{.path = "src", .relative = true, .recursive = true}}};
        patterns = {"*.cpp", "*.h"};
        blacklist_patterns = {"*.tmp"};
        commands = {.build = {.linux = "echo ok", .out = "*out*"}};
    "#;
    fs::write(root.join("project.5ed"), text).unwrap();
    let project = Project::load(root, &Config::default()).unwrap();
    assert_eq!(project.name, "hostile\0name");
    let files: Vec<_> = project
        .files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(files.contains(&"a.cpp".to_string()) && files.contains(&"b.h".to_string()));
    assert!(!files.contains(&"skip.tmp".to_string()));
    // Names with NUL or shell syntax are rejected/stored literally, never run
    // here; just make sure looking them up is safe.
    assert!(project.binding("F1").is_none());
}

#[test]
fn diagnostic_parser_handles_random_and_hostile_lines() {
    for seed in 1..=16u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9ddf_ea9f_9e37_79b9));
        for _ in 0..100 {
            let mut text = String::new();
            for _ in 0..rng.below(20) {
                text.push_str(
                    [
                        "file.c",
                        ":12",
                        ":0",
                        ":",
                        "(",
                        ")",
                        ",",
                        " ",
                        "\t",
                        "é",
                        "😀",
                        "--> ",
                        "error",
                        "warning",
                        "note",
                        "999999999999999999999999",
                        "\u{1b}",
                    ][rng.below(17) as usize],
                );
            }
            if let Some(d) = Diagnostic::parse(&text) {
                assert!(d.line > 0 && d.column > 0);
                let _ = Path::new(&d.path);
            }
        }
    }
    assert!(Diagnostic::parse("a.c(99999999999999999999999,1): error").is_none());
}
