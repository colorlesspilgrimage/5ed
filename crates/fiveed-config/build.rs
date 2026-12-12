// Share the existing command list during migration. No C++ compiler or
// generated runtime metadata is required.
use std::{env, fs, path::PathBuf};
fn main() {
    let source = "../../src/custom/5ed_command_list.h";
    println!("cargo:rerun-if-changed={source}");
    let mut variants = String::new();
    let mut entries = String::new();
    let input = fs::read_to_string(source).unwrap();
    let mut lines = input.lines().collect::<Vec<_>>();
    lines.sort_unstable_by_key(|line| line.split_once(',').unwrap().0);
    for line in lines {
        let mut fields = line
            .strip_prefix("COMMAND(")
            .unwrap()
            .strip_suffix(')')
            .unwrap()
            .splitn(3, ", ");
        let name = fields.next().unwrap();
        assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let variant = name
            .split('_')
            .map(|s| {
                let mut chars = s.chars();
                chars
                    .next()
                    .map(|c| format!("{}{}", c.to_ascii_uppercase(), chars.as_str()))
                    .unwrap_or_default()
            })
            .collect::<String>();
        let interactive = fields.next().unwrap().parse::<bool>().unwrap();
        let description = fields.next().unwrap();
        variants.push_str(&format!("{variant},\n"));
        entries.push_str(&format!("Entry{{id:Command::{variant},name:{name:?},interactive:{interactive},description:{description}}},\n"));
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("commands.rs");
    fs::write(out,format!("#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash)] pub enum Command {{ {variants} }}\npub static COMMANDS:&[Entry]=&[{entries}];")).unwrap();
}
