// Generate the command table from the Rust-owned `data/commands.tsv`.
// Each tab-separated line is `name<TAB>interactive<TAB>description`.
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const SOURCE: &str = "data/commands.tsv";

struct Command {
    name: String,
    variant: String,
    interactive: bool,
    description: String,
}

fn main() -> ExitCode {
    match generate() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fiveed-config build.rs: {error}");
            ExitCode::FAILURE
        }
    }
}

fn generate() -> Result<(), String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = manifest_dir.join(SOURCE);
    println!("cargo:rerun-if-changed={SOURCE}");

    let input = fs::read_to_string(&source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    let mut commands = parse(&input)?;
    commands.sort_by(|a, b| a.name.cmp(&b.name));

    let mut variants = String::new();
    let mut entries = String::new();
    for command in &commands {
        variants.push_str(&format!("{},\n", command.variant));
        entries.push_str(&format!(
            "Entry{{id:Command::{},name:{:?},interactive:{},description:{:?}}},\n",
            command.variant, command.name, command.interactive, command.description
        ));
    }
    let generated = format!(
        "#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash)] pub enum Command {{ {variants} }}\npub static COMMANDS:&[Entry]=&[{entries}];"
    );

    let out_dir = env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?;
    let out = PathBuf::from(out_dir).join("commands.rs");
    fs::write(&out, generated).map_err(|error| format!("cannot write {}: {error}", out.display()))
}

fn parse(input: &str) -> Result<Vec<Command>, String> {
    if input.is_empty() {
        return Err(format!("{} is empty", SOURCE));
    }
    let mut commands = Vec::new();
    let mut names = HashSet::new();
    let mut variants = HashSet::new();
    for (index, line) in input.lines().enumerate() {
        let line_number = index + 1;
        if line.is_empty() {
            return Err(format!("{SOURCE}:{line_number}: empty line"));
        }
        let fields = line.split('\t').collect::<Vec<_>>();
        let [name, interactive, description] = fields.as_slice() else {
            return Err(format!(
                "{SOURCE}:{line_number}: expected 3 tab-separated fields (name, interactive, description), found {}",
                fields.len()
            ));
        };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!(
                "{SOURCE}:{line_number}: invalid command name {name:?}"
            ));
        }
        let interactive = match *interactive {
            "true" => true,
            "false" => false,
            other => {
                return Err(format!(
                    "{SOURCE}:{line_number}: interactive must be true or false, found {other:?}"
                ));
            }
        };
        if description.is_empty() {
            return Err(format!(
                "{SOURCE}:{line_number}: command {name} has an empty description"
            ));
        }
        if !names.insert(name.to_string()) {
            return Err(format!(
                "{SOURCE}:{line_number}: duplicate command name {name}"
            ));
        }
        let variant = name
            .split('_')
            .map(|part| {
                let mut chars = part.chars();
                chars.next().map_or_else(String::new, |first| {
                    format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                })
            })
            .collect::<String>();
        if !variants.insert(variant.clone()) {
            return Err(format!(
                "{SOURCE}:{line_number}: command {name} maps to duplicate variant {variant}"
            ));
        }
        commands.push(Command {
            name: name.to_string(),
            variant,
            interactive,
            description: description.to_string(),
        });
    }
    if commands.is_empty() {
        return Err(format!("{SOURCE} has no commands"));
    }
    Ok(commands)
}
