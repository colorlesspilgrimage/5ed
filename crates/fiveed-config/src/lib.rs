#![forbid(unsafe_code)]
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub mod host;
pub mod text;

/// Largest configuration, bindings or theme file read from disk.
const MAX_CONFIG_BYTES: usize = 4 << 20;
/// Largest number of top-level `key = value;` assignments one config, theme
/// or bindings file may hold. Generous against every shipped file, but small
/// enough that a hostile file cannot build a table whose reference lookups
/// cost unbounded work.
const MAX_ASSIGNMENTS: usize = 65_536;
/// Largest number of reference or palette hops `get` and `color` follow before
/// giving up, so cycles and very long chains terminate in constant work.
const MAX_REF_HOPS: usize = 64;
/// Largest parsed value/node count in one config, including nested list
/// fields. Bounds the retained tree from a four-megabyte file.
const MAX_VALUES: usize = 262_144;
/// Largest number of elements in a single list value.
const MAX_LIST_ELEMENTS: usize = 65_536;
/// Longest unquoted identifier or number accepted by the parser. Bounds keys
/// and names copied into UI labels.
const MAX_WORD_BYTES: usize = 1024;

pub struct Entry {
    pub id: Command,
    pub name: &'static str,
    pub interactive: bool,
    pub description: &'static str,
}
include!(concat!(env!("OUT_DIR"), "/commands.rs"));

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    String(String),
    Int(u32),
    Bool(bool),
    Reference(String, u32),
    List(Vec<(Option<String>, Value)>),
}
impl Value {
    pub fn string(&self) -> Option<&str> {
        if let Self::String(s) = self {
            Some(s)
        } else {
            None
        }
    }
    /// Fields of a list value as `(name, value)` pairs; unnamed entries have
    /// `None` for the name. Non-list values yield an empty iterator.
    pub fn members(&self) -> impl Iterator<Item = (Option<&str>, &Value)> {
        let fields = match self {
            Self::List(fields) => fields.as_slice(),
            _ => &[],
        };
        fields.iter().map(|(name, value)| (name.as_deref(), value))
    }
    /// The value of the named field of a list value.
    pub fn field(&self, key: &str) -> Option<&Value> {
        self.members()
            .find(|(name, _)| *name == Some(key))
            .map(|(_, value)| value)
    }
    /// True when this is a list value whose named field is the boolean `true`.
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.field(key), Some(Value::Bool(true)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub version: Option<u32>,
    assignments: Vec<(String, u32, Value)>,
    /// Number of parsed values/nodes, used for aggregate budgets by callers
    /// such as theme auto-loading.
    values: usize,
    /// Position of the last assignment for each `(key, index)`, so lookups are
    /// O(1) instead of a reverse scan. Kept in sync by construction; the
    /// assignment list is private so callers cannot invalidate it.
    index: HashMap<u32, HashMap<String, usize>>,
}

impl Config {
    pub fn parse(src: &str) -> Result<Self, String> {
        Self::parse_with_limit(src, MAX_VALUES)
    }
    /// Parse with a smaller total value/node budget, for contexts such as
    /// theme auto-loading that have tighter aggregate limits.
    pub fn parse_with_limit(src: &str, max_values: usize) -> Result<Self, String> {
        let mut p = Parser {
            src,
            rest: src,
            values: max_values,
        };
        let mut config = Self::default();
        if p.eat("version") {
            p.require("(")?;
            config.version = Some(p.number()?);
            p.require(")")?;
            p.require(";")?;
        }
        while !p.skip().is_empty() {
            if config.assignments.len() >= MAX_ASSIGNMENTS {
                return Err(p.error("too many assignments"));
            }
            let key = p.word()?;
            let index = p.index()?;
            p.require("=")?;
            let value = p.value(0)?;
            p.require(";")?;
            let pos = config.assignments.len();
            config.assignments.push((key.clone(), index, value));
            config.index.entry(index).or_default().insert(key, pos);
        }
        config.values = max_values.saturating_sub(p.values);
        Ok(config)
    }
    pub fn value_count(&self) -> usize {
        self.values
    }
    pub fn len(&self) -> usize {
        self.assignments.len()
    }
    pub fn is_empty(&self) -> bool {
        self.assignments.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &(String, u32, Value)> {
        self.assignments.iter()
    }
    fn lookup(&self, key: &str, index: u32) -> Option<&Value> {
        self.index
            .get(&index)?
            .get(key)
            .map(|&pos| &self.assignments[pos].2)
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        let mut value = self.lookup(key, 0)?;
        for _ in 0..MAX_REF_HOPS {
            if let Value::Reference(k, i) = value {
                value = self.lookup(k, *i)?;
            } else {
                return Some(value);
            }
        }
        None
    }
    pub fn string(&self, key: &str) -> Option<&str> {
        self.get(key)?.string()
    }
    pub fn number(&self, key: &str) -> Option<u32> {
        match self.get(key)? {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }
    /// Theme colors may be scalars, named references or cycling palettes.
    pub fn color(&self, key: &str, slot: usize) -> Option<u32> {
        let mut value = self.get(key)?;
        for _ in 0..MAX_REF_HOPS {
            value = match value {
                Value::Int(n) => return Some(*n),
                Value::List(entries) if !entries.is_empty() => &entries[slot % entries.len()].1,
                Value::Reference(name, i) => self.lookup(name, *i)?,
                _ => return None,
            }
        }
        None
    }
    pub fn flag(&self, key: &str, default: bool) -> bool {
        match self.get(key) {
            Some(Value::Bool(b)) => *b,
            _ => default,
        }
    }
}

struct Parser<'a> {
    src: &'a str,
    rest: &'a str,
    values: usize,
}
impl<'a> Parser<'a> {
    fn error(&self, msg: &str) -> String {
        let before = &self.src[..self.src.len() - self.rest.len()];
        format!(
            "line {}: {}",
            before.bytes().filter(|&c| c == b'\n').count() + 1,
            msg
        )
    }
    fn skip(&mut self) -> &'a str {
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.starts_with("//") {
                self.rest = self.rest.split_once('\n').map_or("", |(_, rest)| rest);
            } else {
                return self.rest;
            }
        }
    }
    fn eat(&mut self, token: &str) -> bool {
        if let Some(rest) = self.skip().strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }
    fn require(&mut self, s: &str) -> Result<(), String> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {s}")))
        }
    }
    fn word(&mut self) -> Result<String, String> {
        let rest = self.skip();
        let mut n = 0;
        for c in rest.bytes() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                n += 1;
                if n > MAX_WORD_BYTES {
                    return Err(self.error("identifier is too long"));
                }
            } else {
                break;
            }
        }
        if n == 0 {
            return Err(self.error("expected identifier"));
        }
        self.rest = &rest[n..];
        Ok(rest[..n].to_owned())
    }
    fn number(&mut self) -> Result<u32, String> {
        let neg = self.eat("-");
        let word = self.word()?;
        let value =
            if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
                u32::from_str_radix(hex, 16)
            } else {
                word.parse()
            }
            .map_err(|_| self.error("invalid integer"))?;
        Ok(if neg { value.wrapping_neg() } else { value })
    }
    fn index(&mut self) -> Result<u32, String> {
        if !self.eat("[") {
            return Ok(0);
        }
        let index = self.number()?;
        self.require("]")?;
        Ok(index)
    }
    fn char(&mut self) -> Result<char, String> {
        let c = self
            .rest
            .chars()
            .next()
            .ok_or_else(|| self.error("unterminated string"))?;
        self.rest = &self.rest[c.len_utf8()..];
        Ok(c)
    }
    fn value(&mut self, depth: u32) -> Result<Value, String> {
        if depth > 64 {
            return Err(self.error("nesting limit exceeded"));
        }
        self.values = self
            .values
            .checked_sub(1)
            .ok_or_else(|| self.error("value limit exceeded"))?;
        if self.eat("{") {
            let mut fields = Vec::new();
            while !self.eat("}") {
                if fields.len() >= MAX_LIST_ELEMENTS {
                    return Err(self.error("too many list elements"));
                }
                let name = if self.eat(".") {
                    let name = self.word()?;
                    self.require("=")?;
                    Some(name)
                } else {
                    None
                };
                if fields.len() == fields.capacity() && fields.try_reserve(1).is_err() {
                    return Err(self.error("value limit exceeded"));
                }
                fields.push((name, self.value(depth + 1)?));
                if !self.eat(",") {
                    self.require("}")?;
                    break;
                }
            }
            return Ok(Value::List(fields));
        }
        if self.eat("\"") {
            let mut s = String::new();
            loop {
                match self.char()? {
                    '"' => break,
                    '\\' => s.push(match self.char()? {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        '"' => '"',
                        '\\' => '\\',
                        _ => return Err(self.error("unknown escape")),
                    }),
                    c => s.push(c),
                }
            }
            return Ok(Value::String(s));
        }
        if matches!(self.skip().as_bytes().first(), Some(b'-' | b'0'..=b'9')) {
            return self.number().map(Value::Int);
        }
        match self.word()?.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            name => Ok(Value::Reference(name.into(), self.index()?)),
        }
    }
}

type Chord = (String, u8);
type ChordMap = HashMap<Box<str>, Vec<(u8, Command)>>;

/// A binding map followed by the maps it falls back to, in lookup order.
fn chain(map: &str) -> [Option<&str>; 3] {
    match map {
        "keys_code" => [Some("keys_code"), Some("keys_file"), Some("keys_global")],
        "keys_file" => [Some("keys_file"), Some("keys_global"), None],
        _ => [Some(map), None, None],
    }
}

#[derive(Default)]
pub struct Bindings(
    HashMap<String, ChordMap>,
    // Each map's bindings in file order, for showing the first key of a command.
    HashMap<String, Vec<(Command, Chord)>>,
    // Precomputed per map and command: the chords in display order.
    HashMap<String, HashMap<Command, Vec<Chord>>>,
    // Precomputed per map and command: the first chord in file order.
    HashMap<String, HashMap<Command, Chord>>,
);
pub const CONTROL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const SUPER: u8 = 8;
impl Bindings {
    pub fn load(cfg: &Config) -> (Self, Vec<String>) {
        let mut bindings = Self::default();
        let mut errors = vec![];
        for name in [
            "keys_global",
            "keys_file",
            "keys_code",
            "keys_agent",
            "keys_git",
        ] {
            let Some(Value::List(list)) = cfg.get(name) else {
                continue;
            };
            let map = bindings.0.entry(name.into()).or_default();
            for (_, value) in list {
                let Value::List(fields) = value else {
                    errors.push(format!("{name}: expected key binding"));
                    continue;
                };
                let mut values = fields.iter().map(|(_, v)| v.string());
                let Some(id) = values
                    .next()
                    .flatten()
                    .and_then(|name| COMMANDS.iter().find(|c| c.name == name).map(|c| c.id))
                else {
                    errors.push(format!("{name}: invalid command"));
                    continue;
                };
                let Some(key) = values.next().flatten() else {
                    errors.push(format!("{name}: missing key"));
                    continue;
                };
                let mods = values.try_fold(0, |bits, v| {
                    Some(
                        bits | match v? {
                            "Control" => CONTROL,
                            "Alt" => ALT,
                            "Shift" => SHIFT,
                            "Command" => SUPER,
                            _ => return None,
                        },
                    )
                });
                if let Some(mods) = mods {
                    let chords = map.entry(key.into()).or_default();
                    if let Some(slot) = chords.iter_mut().find(|(m, _)| *m == mods) {
                        slot.1 = id;
                    } else {
                        chords.push((mods, id));
                    }
                    let order = bindings.1.entry(name.into()).or_default();
                    order.push((id, (key.into(), mods)));
                } else {
                    errors.push(format!("{name}: invalid modifier"))
                }
            }
        }
        bindings.build_index();
        (bindings, errors)
    }
    /// Build the per-map lookup tables once, after every map has been loaded,
    /// so `key_for` and `chords` do not scan and sort the whole table per call.
    fn build_index(&mut self) {
        for map in [
            "keys_global",
            "keys_file",
            "keys_code",
            "keys_agent",
            "keys_git",
        ] {
            let mut keys: HashMap<Command, Chord> = HashMap::new();
            let mut chords: HashMap<Command, Vec<Chord>> = HashMap::new();
            let fallbacks = chain(map);
            for name in fallbacks.into_iter().flatten() {
                let Some(order) = self.1.get(name) else {
                    continue;
                };
                for (id, chord) in order {
                    if self.resolve(map, &chord.0, chord.1) == Some(*id) {
                        keys.entry(*id).or_insert_with(|| chord.clone());
                    }
                }
            }
            for name in fallbacks.into_iter().flatten() {
                let Some(chord_map) = self.0.get(name) else {
                    continue;
                };
                let mut found: HashMap<Command, Vec<(&str, u8)>> = HashMap::new();
                for (key, entries) in chord_map {
                    for &(mods, id) in entries {
                        found.entry(id).or_default().push((key.as_ref(), mods));
                    }
                }
                for (id, mut list) in found {
                    list.sort_by_key(|&(key, mods)| (mods.count_ones(), mods, key));
                    let entry = chords.entry(id).or_default();
                    for (key, mods) in list {
                        let chord = (key.to_owned(), mods);
                        if !entry.contains(&chord) && self.resolve(map, key, mods) == Some(id) {
                            entry.push(chord);
                        }
                    }
                }
            }
            self.2.insert(map.to_owned(), chords);
            self.3.insert(map.to_owned(), keys);
        }
    }
    pub fn resolve(&self, map: &str, key: &str, mods: u8) -> Option<Command> {
        chain(map).into_iter().flatten().find_map(|m| {
            self.0
                .get(m)?
                .get(key)?
                .iter()
                .find(|(bits, _)| *bits == mods)
                .map(|(_, id)| *id)
        })
    }
    /// The first chord in `map` (or a map it falls back to) that still runs `command`.
    pub fn key_for(&self, map: &str, command: Command) -> Option<(String, u8)> {
        self.3.get(map)?.get(&command).cloned()
    }
    /// The chords that run `cmd` from `map`, the map's own before those of the maps it falls back
    /// to; within a map the fewest modifiers first, then by key name.
    pub fn chords(&self, map: &str, cmd: Command) -> Vec<(&str, u8)> {
        self.2
            .get(map)
            .and_then(|commands| commands.get(&cmd))
            .map(|chords| {
                chords
                    .iter()
                    .map(|(key, mods)| (key.as_str(), *mods))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// These directories supply the config and bindings files. Project settings
/// must never be used to populate the list of executable agents.
pub struct Paths(pub Vec<PathBuf>);
impl Paths {
    pub fn user_directory(user: Option<PathBuf>) -> Option<PathBuf> {
        user.or_else(|| Self::xdg("XDG_CONFIG_HOME", ".config"))
    }
    fn xdg(key: &str, fallback: &str) -> Option<PathBuf> {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
            .map(|p| p.join("5ed"))
    }
    pub fn discover(user: Option<PathBuf>, shipped: PathBuf) -> Self {
        Self(
            [
                Self::user_directory(user),
                Self::xdg("XDG_DATA_HOME", ".local/share"),
                Some(shipped),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
    pub fn find(&self, name: impl AsRef<Path>) -> Option<PathBuf> {
        self.0.iter().map(|d| d.join(&name)).find(|p| p.is_file())
    }
    pub fn load(&self, name: &str) -> Result<Config, String> {
        let path = self.find(name).ok_or_else(|| format!("missing {name}"))?;
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut bytes = Vec::new();
        file.take((MAX_CONFIG_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() > MAX_CONFIG_BYTES {
            return Err(format!("{}: file is too large", path.display()));
        }
        let text = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_reference_with_many_fillers_terminates_fast() {
        // Enough unrelated assignments that a quadratic lookup would spin for a
        // long time; the reference cycle still terminates in constant work.
        let mut src = String::from("project_name=helper; helper=project_name;");
        for i in 0..60_000 {
            src.push_str(&format!("filler{i}={i};"));
        }
        let cfg = Config::parse(&src).unwrap();
        assert_eq!(cfg.get("project_name"), None);
        assert_eq!(cfg.string("project_name"), None);
        assert_eq!(cfg.color("project_name", 0), None);
        // A reference after the fillers still resolves via the O(1) index.
        let mut src = String::from("target=42;");
        for i in 0..60_000 {
            src.push_str(&format!("filler{i}={i};"));
        }
        src.push_str("alias=target;");
        let cfg = Config::parse(&src).unwrap();
        assert_eq!(cfg.number("alias"), Some(42));
    }

    #[test]
    fn too_many_assignments_is_rejected() {
        let mut src = String::new();
        for i in 0..MAX_ASSIGNMENTS {
            src.push_str(&format!("k{i}=1;"));
        }
        let cfg = Config::parse(&src).unwrap();
        assert_eq!(cfg.len(), MAX_ASSIGNMENTS);
        assert_eq!(cfg.number(&format!("k{}", MAX_ASSIGNMENTS - 1)), Some(1));
        src.push_str("one=1;");
        let err = Config::parse(&src).unwrap_err();
        assert!(err.contains("too many assignments"), "{err}");
    }

    #[test]
    fn value_and_list_budgets_bound_tiny_file_amplification() {
        let err = Config::parse_with_limit("a = {1, 2, 3};", 3).unwrap_err();
        assert!(err.contains("value limit"), "{err}");
        assert!(Config::parse("a = {1, 2, 3};").is_ok());
        let mut list = String::from("defcolor_back = {");
        for _ in 0..=MAX_LIST_ELEMENTS {
            list.push_str("1,");
        }
        list.push_str("};");
        let err = Config::parse(&list).unwrap_err();
        assert!(err.contains("too many list elements"), "{err}");
        // Nested lists under the per-list cap but over the total value budget.
        let mut many = String::from("a = {");
        for _ in 0..5 {
            many.push('{');
            for _ in 0..60_000 {
                many.push_str("1,");
            }
            many.push_str("},");
        }
        many.push_str("};");
        let err = Config::parse(&many).unwrap_err();
        assert!(err.contains("value limit"), "{err}");
    }

    #[test]
    fn over_long_words_are_rejected_without_affecting_normal_keys() {
        let long = "x".repeat(MAX_WORD_BYTES + 1);
        let err = Config::parse(&format!("{long} = 1;")).unwrap_err();
        assert!(err.contains("too long"), "{err}");
        let ok = "x".repeat(MAX_WORD_BYTES);
        let cfg = Config::parse(&format!("{ok} = 1;")).unwrap();
        assert_eq!(cfg.number(&ok), Some(1));
    }

    #[test]
    fn list_members_and_named_fields() {
        let cfg = Config::parse("a = {1, .x = \"y\", .on = true, .off = false};").unwrap();
        let value = cfg.get("a").unwrap();
        let names: Vec<_> = value.members().map(|(name, _)| name).collect();
        assert_eq!(names, [None, Some("x"), Some("on"), Some("off")]);
        assert_eq!(value.field("x").and_then(Value::string), Some("y"));
        assert!(value.flag("on"));
        assert!(!value.flag("off"));
        assert!(!value.flag("missing"));
        let scalar = Value::Int(1);
        assert_eq!(scalar.members().count(), 0);
        assert!(scalar.field("x").is_none());
        assert!(!scalar.flag("x"));
    }

    #[test]
    fn binding_chain_maps_fallbacks() {
        assert_eq!(
            chain("keys_code"),
            [Some("keys_code"), Some("keys_file"), Some("keys_global")]
        );
        assert_eq!(
            chain("keys_file"),
            [Some("keys_file"), Some("keys_global"), None]
        );
        assert_eq!(chain("keys_agent"), [Some("keys_agent"), None, None]);
        assert_eq!(chain("other"), [Some("other"), None, None]);
    }
}
