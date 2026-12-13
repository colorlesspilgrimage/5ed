//! Rewrite a parsed project in the latest project-file version, matching
//! `prj_stringize_project` in the reference editor. Comments, unknown keys
//! and formatting are dropped. Only the Linux entries are kept.
use super::{field, members};
use fiveed_config::{Config, Value};
use std::fmt::Write;

/// The newest project-file version this editor writes.
pub const VERSION: u32 = 2;
const OS: &str = "linux";

/// Escape the characters the reference parser understands. Anything else,
/// including a carriage return, is written as is.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out
}

/// The reference reads any value as a string. Booleans and integers keep
/// their spelling. References were resolved while parsing.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Int(n)) => n.to_string(),
        _ => String::new(),
    }
}
fn flag(value: &Value, key: &str) -> bool {
    match field(Some(value), key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        Some(Value::Int(n)) => *n != 0,
        _ => false,
    }
}
fn keyed(value: Option<&Value>) -> impl Iterator<Item = (&str, &Value)> {
    members(value).filter_map(|(k, v)| Some((k.filter(|k| !k.is_empty())?, v)))
}

fn strings(out: &mut String, name: &str, value: &Value) {
    let _ = writeln!(out, "{name} = {{");
    for (_, item) in members(Some(value)) {
        let item = text(Some(item));
        if !item.is_empty() {
            let _ = writeln!(out, "\"{}\",", escape(&item));
        }
    }
    out.push_str("};\n");
}
fn pairs(out: &mut String, value: &Value) {
    for (key, name) in keyed(Some(value)) {
        let _ = writeln!(out, ".{key} = \"{}\",", escape(&text(Some(name))));
    }
}

pub fn print(config: &Config) -> String {
    let mut out = String::new();
    let version = config.version.unwrap_or(0).max(VERSION);
    let _ = writeln!(out, "version({version});");
    let name = text(config.get("project_name"));
    if !name.is_empty() {
        let _ = writeln!(out, "project_name = \"{}\";", escape(&name));
    }
    out.push('\n');
    for key in ["patterns", "blacklist_patterns"] {
        if let Some(value) = config.get(key) {
            strings(&mut out, key, value)
        }
    }
    out.push('\n');

    if let Some(paths) = config.get("load_paths") {
        out.push_str("load_paths = {\n");
        if let Some(entries) = field(Some(paths), OS) {
            let _ = writeln!(out, ".{OS} = {{");
            for (_, entry) in members(Some(entries)) {
                let _ = writeln!(
                    out,
                    "{{ .path = \"{}\", .recursive = {}, .relative = {}, }},",
                    escape(&text(field(Some(entry), "path"))),
                    flag(entry, "recursive"),
                    flag(entry, "relative"),
                );
            }
            out.push_str("},\n");
        }
        out.push_str("};\n\n");
    }

    if let Some(commands) = config.get("commands") {
        out.push_str("commands = {\n");
        for (name, command) in keyed(Some(commands)) {
            let _ = writeln!(out, ".{name} = {{");
            if let Some(script) = field(Some(command), OS) {
                let _ = writeln!(out, ".{OS} = \"{}\",", escape(&text(Some(script))));
            }
            let _ = writeln!(
                out,
                ".out = \"{}\",",
                escape(&text(field(Some(command), "out")))
            );
            for key in ["footer_panel", "save_dirty_files", "cursor_at_end"] {
                let _ = writeln!(out, ".{key} = {},", flag(command, key));
            }
            out.push_str("},\n");
        }
        out.push_str("};\n\n");
    }

    if let Some(keys) = config.get("fkey_command") {
        out.push_str("fkey_command = {\n");
        pairs(&mut out, keys);
        out.push_str("};\n\n");
    }
    if let Some(users) = config.get("fkey_command_override") {
        out.push_str("fkey_command_override = {\n");
        for (user, keys) in keyed(Some(users)) {
            let _ = writeln!(out, ".{user} = {{");
            pairs(&mut out, keys);
            out.push_str("},\n");
        }
        out.push_str("};\n\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_the_shipped_layout() {
        let src = r#"version(2);
// dropped
project_name = "a \"q\" \\ b";
extra = 1;
patterns = { "*.rs", "", "tab\there" };
paths = { .linux = { { .path = "src", .relative = true } }, .windows = { { .path = "c:" } } };
load_paths = paths;
commands = {
 .build = { .linux = "make\n-j", .out = "*compilation*", .footer_panel = true, .windows = "x" },
 .win = { .windows = "dir" },
};
fkey_command = { .F1 = "build" };
fkey_command_override = { .sam = { .F2 = "win" } };
"#;
        let config = Config::parse(src).unwrap();
        let text = print(&config);
        assert_eq!(
            text,
            r#"version(2);
project_name = "a \"q\" \\ b";

patterns = {
"*.rs",
"tab\there",
};

load_paths = {
.linux = {
{ .path = "src", .recursive = false, .relative = true, },
},
};

commands = {
.build = {
.linux = "make\n-j",
.out = "*compilation*",
.footer_panel = true,
.save_dirty_files = false,
.cursor_at_end = false,
},
.win = {
.out = "",
.footer_panel = false,
.save_dirty_files = false,
.cursor_at_end = false,
},
};

fkey_command = {
.F1 = "build",
};

fkey_command_override = {
.sam = {
.F2 = "win",
},
};

"#
        );
        // The output parses to the same project and is a fixed point.
        let again = Config::parse(&text).unwrap();
        assert_eq!(again.version, Some(VERSION));
        assert_eq!(again.string("project_name"), config.string("project_name"));
        assert_eq!(print(&again), text);
    }

    #[test]
    fn minimal_project_and_control_characters() {
        let config = Config::parse("version(2);").unwrap();
        assert_eq!(print(&config), "version(2);\n\n\n");
        assert_eq!(escape("a\0b\r"), "a\\0b\r");
    }
}
