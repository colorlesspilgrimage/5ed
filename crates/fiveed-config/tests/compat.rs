use fiveed_config::*;
use std::{fmt::Write, fs, path::Path};

fn dump(value: &Value, out: &mut String, indent: usize) {
    match value {
        Value::String(s) => write!(out, "string {s:?}").unwrap(),
        Value::Int(n) => write!(out, "int {} (0x{n:08X})", *n as i32).unwrap(),
        Value::Bool(b) => write!(out, "bool {b}").unwrap(),
        Value::Reference(k, i) => write!(out, "ref {k}[{i}]").unwrap(),
        Value::List(fields) => {
            writeln!(out, "compound {} {{", fields.len()).unwrap();
            for (name, v) in fields {
                out.push_str(&"  ".repeat(indent + 1));
                if let Some(name) = name {
                    write!(out, ".{name} = ").unwrap();
                }
                dump(v, out, indent + 1);
                out.push('\n');
            }
            write!(out, "{}}}", "  ".repeat(indent)).unwrap();
        }
    }
}
fn parse_file(path: &Path) -> String {
    let cfg = Config::parse(&fs::read_to_string(path).unwrap()).unwrap();
    let version = cfg
        .version
        .map_or_else(|| "none".to_string(), |n| n.to_string());
    let mut out = format!(
        "parse {}\n  version {version}\n  errors 0\n  assignments {}\n",
        path.file_name().unwrap().to_str().unwrap(),
        cfg.len()
    );
    for (key, i, value) in cfg.iter() {
        write!(out, "  {key}[{i}] = ").unwrap();
        dump(value, &mut out, 1);
        out.push('\n');
    }
    out
}

#[test]
fn shipped_parse_trees_match_cpp() {
    let root = Path::new("../..");
    let golden = root.join("src/custom/tests/golden");
    for (name, path) in [
        ("bindings", "ship_files/bindings.5ed"),
        ("config", "ship_files/config.5ed"),
        ("project", "project.5ed"),
    ] {
        let expected = fs::read_to_string(golden.join(format!("{name}.txt"))).unwrap();
        assert_eq!(
            parse_file(&root.join(path)),
            expected.split_once("messages:").unwrap().0
        );
    }
}

#[test]
fn command_metadata_and_bindings() {
    let entries = COMMANDS
        .iter()
        .map(|c| format!("{}\t{}\t{:?}\n", c.name, c.interactive, c.description))
        .collect::<String>();
    assert_eq!(
        entries,
        include_str!("../../../src/custom/tests/golden/commands.txt")
    );
    let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
    let (keys, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!COMMANDS.iter().any(|c| c.name == "toggle_filebar"));
    assert!(!COMMANDS.iter().any(|c| c.name == "word_complete_drop_down"));
    assert_eq!(keys.resolve("keys_code", "S", CONTROL), Some(Command::Save));
    assert_eq!(
        keys.resolve("keys_code", "O", CONTROL),
        Some(Command::InteractiveOpenOrNew)
    );
    assert_eq!(keys.resolve("keys_agent", "S", CONTROL), None);
    assert_eq!(
        keys.resolve("keys_git", "X", ALT),
        Some(Command::CommandLister)
    );
}

#[test]
fn binding_fallback_chain_and_chord_lookup() {
    let cfg = Config::parse(
        r#"
        keys_global = {
            { "save", "S", "Control" },
            { "undo", "Z", "Control" },
        };
        keys_file = {
            { "save", "S", "Control", "Shift" },
            { "copy", "C", "Control" },
        };
        keys_code = {
            { "copy", "C", "Alt" },
            { "undo", "C", "Control" },
        };
        "#,
    )
    .unwrap();
    let (keys, errors) = Bindings::load(&cfg);
    assert!(errors.is_empty(), "{errors:?}");
    // Own map first, then the fallback chain; code-only bindings do not leak
    // into the file or global maps.
    assert_eq!(keys.resolve("keys_code", "S", CONTROL), Some(Command::Save));
    assert_eq!(
        keys.resolve("keys_code", "S", CONTROL | SHIFT),
        Some(Command::Save)
    );
    assert_eq!(keys.resolve("keys_file", "C", ALT), None);
    assert_eq!(keys.resolve("keys_file", "C", CONTROL), Some(Command::Copy));
    assert_eq!(keys.resolve("keys_code", "C", ALT), Some(Command::Copy));
    // A key bound to another command in the active map hides the fallback.
    assert_eq!(keys.resolve("keys_code", "C", CONTROL), Some(Command::Undo));
    assert_eq!(keys.resolve("keys_file", "C", CONTROL), Some(Command::Copy));
    assert_eq!(keys.resolve("keys_agent", "S", CONTROL), None);
    // Chords: own map before fallbacks, fewest modifiers first within a map,
    // deduplicated, and filtered by what the key resolves to.
    assert_eq!(
        keys.chords("keys_code", Command::Save),
        vec![("S", CONTROL | SHIFT), ("S", CONTROL)]
    );
    assert_eq!(keys.chords("keys_code", Command::Copy), vec![("C", ALT)]);
    assert_eq!(
        keys.chords("keys_file", Command::Copy),
        vec![("C", CONTROL)]
    );
    assert_eq!(keys.chords("keys_agent", Command::Save), vec![]);
    // key_for follows file order within the chain.
    assert_eq!(
        keys.key_for("keys_code", Command::Save),
        Some(("S".to_owned(), CONTROL | SHIFT))
    );
    assert_eq!(
        keys.key_for("keys_file", Command::Copy),
        Some(("C".to_owned(), CONTROL))
    );
    assert_eq!(
        keys.key_for("keys_code", Command::Copy),
        Some(("C".to_owned(), ALT))
    );
    assert_eq!(keys.key_for("keys_agent", Command::Save), None);
}
#[test]
fn malformed_or_cyclic_settings() {
    for text in [
        "a = {",
        "version(2)",
        "abc = 123",
        "a = \"broken",
        &format!("a={}", "{".repeat(1000)),
    ] {
        assert!(Config::parse(text).is_err())
    }
    let c = Config::parse("a=b;b=a;c[1]=0xFFFFFFFF;d=c[1];").unwrap();
    assert_eq!(c.get("a"), None);
    assert_eq!(c.number("d"), Some(u32::MAX));
}
