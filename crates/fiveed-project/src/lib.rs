//! Linux project files, local builds and compiler navigation.
#![forbid(unsafe_code)]
mod diagnostics;
mod jobs;
mod reprint;
pub use diagnostics::{Diagnostic, Severity};
use fiveed_config::{Config, Value};
pub use fiveed_proc::host::host_mode;
pub use jobs::{Build, Job, STOP_GRACE};
use rustix::fs::{getxattr, getxattr_query};
use rustix::io::Errno;
use rustix::process::geteuid;
use std::{
    collections::HashMap,
    fs::{self, Metadata},
    io::{self, Error, ErrorKind, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

fn trusted_owner(m: &Metadata) -> bool {
    m.uid() == 0 || m.uid() == geteuid().as_raw()
}
fn trusted_writers(m: &Metadata) -> bool {
    m.mode() & 0o022 == 0
}

const ACL_ACCESS: &str = "system.posix_acl_access";
const ACL_DEFAULT: &str = "system.posix_acl_default";
const MAX_ACL_BYTES: usize = 64 << 10;
const ACL_USER_OBJ: u16 = 0x01;
const ACL_WRITE: u16 = 0x02;

/// Parse a Linux POSIX ACL xattr value and report whether any non-owner
/// entry grants write. Malformed values are an error (and treated as
/// untrusted by the caller). The owner entry may write, as the file owner is
/// trusted; every other entry (named user/group, group obj, mask, other) is
/// checked.
fn acl_has_write(data: &[u8]) -> Result<bool, ()> {
    if data.len() < 4 || !(data.len() - 4).is_multiple_of(8) {
        return Err(());
    }
    if u32::from_le_bytes([data[0], data[1], data[2], data[3]]) != 2 {
        return Err(());
    }
    let mut write = false;
    for entry in data[4..].chunks_exact(8) {
        let tag = u16::from_le_bytes([entry[0], entry[1]]);
        let perm = u16::from_le_bytes([entry[2], entry[3]]);
        if !matches!(tag, 0x01 | 0x02 | 0x04 | 0x08 | 0x10 | 0x20) {
            return Err(());
        }
        if tag != ACL_USER_OBJ && perm & ACL_WRITE != 0 {
            write = true;
        }
    }
    Ok(write)
}

fn acl_allows_write(path: &Path, name: &str) -> Result<bool, ()> {
    let len = match getxattr_query(path, name) {
        Ok(len) => len,
        Err(Errno::NODATA | Errno::OPNOTSUPP) => return Ok(false),
        Err(_) => return Err(()),
    };
    if len > MAX_ACL_BYTES {
        return Err(());
    }
    let mut buf = vec![0; len];
    let got = getxattr(path, name, &mut buf[..]).map_err(|_| ())?;
    buf.truncate(got);
    acl_has_write(&buf)
}
/// Why a project file or build script must not be used, matching the
/// reference editor's wording. A link may point elsewhere, but the link,
/// its target and the target's folder must belong to you or root.
fn untrusted_reason(path: &Path) -> Option<&'static str> {
    let Ok(link) = fs::symlink_metadata(path) else {
        return Some("it cannot be read");
    };
    if link.is_symlink() && !trusted_owner(&link) {
        return Some("it is a link owned by another user");
    }
    let Ok(file) = fs::metadata(path) else {
        return Some("it cannot be read");
    };
    if !file.is_file() {
        return Some("it is not a regular file");
    }
    if !trusted_owner(&file) {
        return Some("it is owned by another user");
    }
    if !trusted_writers(&file) {
        return Some("other users can change it");
    }
    match acl_allows_write(path, ACL_ACCESS) {
        Ok(false) => {}
        Ok(true) => return Some("other users can change it"),
        Err(()) => return Some("its access list cannot be read"),
    }
    // Resolve symlinks to the real target and validate *its* folder, so a link
    // in a trusted directory cannot point at a file in an untrusted one. A
    // broken link or loop fails the metadata read above or canonicalize here.
    let Ok(target) = fs::canonicalize(path) else {
        return Some("its folder cannot be read");
    };
    let Some(parent) = target.parent() else {
        return Some("its folder cannot be read");
    };
    let Ok(parent_meta) = fs::metadata(parent) else {
        return Some("its folder cannot be read");
    };
    if !trusted_owner(&parent_meta) {
        return Some("its folder is owned by another user");
    }
    if !trusted_writers(&parent_meta) {
        return Some("other users can replace it");
    }
    for name in [ACL_ACCESS, ACL_DEFAULT] {
        match acl_allows_write(parent, name) {
            Ok(false) => {}
            Ok(true) => return Some("other users can replace it"),
            Err(()) => return Some("its folder cannot be read"),
        }
    }
    None
}
fn trusted(path: &Path) -> io::Result<()> {
    match untrusted_reason(path) {
        None => Ok(()),
        Some(reason) => Err(Error::new(
            ErrorKind::PermissionDenied,
            format!("Ignoring untrusted file {}: {reason}", path.display()),
        )),
    }
}

fn discover(from: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    for dir in std::path::absolute(from)?.ancestors() {
        let path = dir.join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
            Ok(_) => {
                trusted(&path)?;
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

fn members(value: Option<&Value>) -> impl Iterator<Item = (Option<&str>, &Value)> {
    let fields = match value {
        Some(Value::List(fields)) => fields.as_slice(),
        _ => &[],
    };
    fields.iter().map(|(key, val)| (key.as_deref(), val))
}
fn field<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    members(value)
        .find(|(name, _)| *name == Some(key))
        .map(|(_, v)| v)
}
fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    field(Some(value), key)?.string()
}
fn enabled(value: &Value, key: &str) -> bool {
    matches!(field(Some(value), key), Some(Value::Bool(true)))
}

/// A compiled glob: the literal segments between `*`, matched against a file
/// name in one left-to-right pass (no backtracking). The first and last
/// segments are anchored to the name's start and end unless the pattern begins
/// or ends in `*`.
#[derive(Clone, Debug)]
struct Glob {
    segments: Vec<Vec<u8>>,
}
impl Glob {
    fn new(pattern: &str) -> Self {
        Glob {
            segments: pattern
                .as_bytes()
                .split(|&b| b == b'*')
                .map(<[u8]>::to_vec)
                .collect(),
        }
    }
    fn matches(&self, name: &[u8]) -> bool {
        let segs = &self.segments;
        if segs.len() == 1 {
            return name == segs[0].as_slice();
        }
        let first = &segs[0];
        let last = &segs[segs.len() - 1];
        let mut pos = 0;
        if !first.is_empty() {
            if !name.starts_with(first.as_slice()) {
                return false;
            }
            pos = first.len();
        }
        let mut end = name.len();
        if !last.is_empty() {
            if !name.ends_with(last.as_slice()) {
                return false;
            }
            end = name.len() - last.len();
        }
        for seg in &segs[1..segs.len() - 1] {
            if seg.is_empty() {
                continue;
            }
            if pos > end {
                return false;
            }
            match find(&name[pos..end], seg.as_slice()) {
                Some(offset) => pos += offset + seg.len(),
                None => return false,
            }
        }
        true
    }
    /// For patterns of the form `*<literal>` whose literal ends in an
    /// extension, the suffix used to bucket candidates for a quick lookup.
    fn extension_key(&self) -> Option<&[u8]> {
        let segs = &self.segments;
        if segs.len() != 2 || !segs[0].is_empty() || segs[1].is_empty() {
            return None;
        }
        let last = &segs[1];
        let dot = last.iter().rposition(|&b| b == b'.')?;
        Some(&last[dot..])
    }
}

/// Buckets `*<literal>` patterns by their literal's final extension and keeps
/// exact names and multi-star patterns in a general list, so each directory
/// entry tests one extension lookup plus only the general patterns.
struct Matcher<'a> {
    by_extension: HashMap<Vec<u8>, Vec<&'a Glob>>,
    general: Vec<&'a Glob>,
}
impl<'a> Matcher<'a> {
    fn new(globs: &'a [Glob]) -> Self {
        let mut by_extension: HashMap<Vec<u8>, Vec<&'a Glob>> = HashMap::new();
        let mut general = Vec::new();
        for glob in globs {
            match glob.extension_key() {
                Some(ext) => by_extension.entry(ext.to_vec()).or_default().push(glob),
                None => general.push(glob),
            }
        }
        Self {
            by_extension,
            general,
        }
    }
    fn matches(&self, name: &[u8]) -> bool {
        if let Some(dot) = name.iter().rposition(|&b| b == b'.')
            && let Some(bucket) = self.by_extension.get(&name[dot..])
            && bucket.iter().any(|g| g.matches(name))
        {
            return true;
        }
        self.general.iter().any(|g| g.matches(name))
    }
}

/// First position of `needle` in `hay`. Sizes are bounded by the pattern and
/// file-name caps, so this stays cheap per call.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The most patterns one project may list, and the longest single pattern.
/// Enough for real projects, but bounded so per-entry matching cannot grow
/// without limit.
const MAX_PATTERNS: usize = 1024;
const MAX_PATTERN_LEN: usize = 255;

fn compiled_patterns(value: Option<&Value>, key: &str) -> Result<Vec<Glob>, String> {
    let mut out = Vec::new();
    for (_, v) in members(value) {
        let Some(s) = v.string() else { continue };
        if s.len() > MAX_PATTERN_LEN {
            return Err(format!("{key}: a pattern is too long"));
        }
        out.push(Glob::new(s));
        if out.len() > MAX_PATTERNS {
            return Err(format!("{key}: too many patterns"));
        }
    }
    Ok(out)
}

const MAX_PROJECT_BYTES: usize = 4 << 20;
const MAX_PROJECT_FILES: usize = 100_000;
const MAX_PROJECT_ENTRIES: usize = 1_000_000;
/// Cap project command names from field keys before they become UI labels.
const MAX_COMMAND_NAME_LEN: usize = 256;

/// Read a project file or build script with the size bound applied while
/// reading, so a file grown after loading cannot allocate without limit when
/// it is re-checked.
fn read_source(path: &Path) -> io::Result<String> {
    let file = fs::File::open(path)?;
    let mut source = String::new();
    file.take((MAX_PROJECT_BYTES + 1) as u64)
        .read_to_string(&mut source)?;
    if source.len() > MAX_PROJECT_BYTES {
        return Err(Error::other(format!(
            "{} is too large",
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string())
        )));
    }
    Ok(source)
}

/// `limits` is the remaining (files, entries) budget across all load paths.
/// `patterns` and `blacklist` are the pre-compiled globs, so per-entry matching
/// does not re-parse the config list for every directory entry.
fn scan_load_path(
    entry: &Value,
    root: &Path,
    patterns: &[Glob],
    blacklist: &[Glob],
    limits: &mut (usize, usize),
) -> io::Result<Vec<PathBuf>> {
    let Some(dir) = string(entry, "path") else {
        return Ok(vec![]);
    };
    let dir = if enabled(entry, "relative") {
        root.join(dir)
    } else {
        PathBuf::from(dir)
    };
    if !dir.is_absolute() {
        return Err(Error::other("absolute load path required"));
    }
    let patterns = Matcher::new(patterns);
    let blacklist = Matcher::new(blacklist);
    let mut files = vec![];
    let mut stack = vec![dir];
    while let Some(folder) = stack.pop() {
        for item in fs::read_dir(folder)? {
            let item = item?;
            if limits.1 == 0 {
                return Err(Error::other("Project scan exceeded its entry limit"));
            }
            limits.1 -= 1;
            let name = item.file_name();
            let name = name.as_encoded_bytes();
            if blacklist.matches(name) {
                continue;
            }
            let kind = item.file_type()?;
            if kind.is_file() && patterns.matches(name) {
                if limits.0 == 0 {
                    return Err(Error::other("Project scan exceeded its file limit"));
                }
                limits.0 -= 1;
                files.push(item.path());
            } else if kind.is_dir() && enabled(entry, "recursive") {
                stack.push(item.path())
            }
        }
    }
    Ok(files)
}

pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub files: Vec<PathBuf>,
    commands: Vec<(String, Build)>,
    keys: HashMap<String, String>,
    approved: bool,
    source: String,
}
impl Project {
    pub fn load(from: &Path, settings: &Config) -> io::Result<Self> {
        let path = discover(from, "project.5ed")?
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "No project.5ed found"))?;
        let root = path
            .parent()
            .ok_or_else(|| Error::other("project file has no parent folder"))?
            .to_path_buf();
        let source = read_source(&path)?;
        let config = Config::parse(&source).map_err(Error::other)?;
        if config.version != Some(2) {
            return Err(Error::other("project.5ed requires version(2)"));
        }
        let name = config.string("project_name").unwrap_or("5ed").to_owned();
        let patterns =
            compiled_patterns(config.get("patterns"), "patterns").map_err(Error::other)?;
        let blacklist = compiled_patterns(config.get("blacklist_patterns"), "blacklist_patterns")
            .map_err(Error::other)?;
        let mut files = vec![];
        let mut limits = (MAX_PROJECT_FILES, MAX_PROJECT_ENTRIES);
        for (_, entry) in members(field(config.get("load_paths"), "linux")) {
            files.extend(scan_load_path(
                entry,
                &root,
                &patterns,
                &blacklist,
                &mut limits,
            )?);
        }
        files.sort();
        files.dedup();
        let mut commands = vec![];
        for (key, value) in members(config.get("commands")) {
            if let Some(key) = key
                && key.len() > MAX_COMMAND_NAME_LEN
            {
                return Err(Error::other("command name is too long"));
            }
            if let (Some(key), Some(script)) = (key, string(value, "linux"))
                && !script.is_empty()
            {
                let out = string(value, "out")
                    .filter(|s| !s.is_empty())
                    .unwrap_or("*dump*");
                let mut spec = Build::shell(&root, script, out);
                spec.save = enabled(value, "save_dirty_files");
                spec.footer = enabled(value, "footer_panel");
                spec.follow = enabled(value, "cursor_at_end");
                commands.push((key.to_owned(), spec));
            }
        }
        let user = settings.string("user_name").unwrap_or("not-set");
        let mut keys = HashMap::new();
        for tab in [
            config.get("fkey_command"),
            field(config.get("fkey_command_override"), user),
            field(settings.get("fkey_command_override"), user),
        ] {
            for (key, val) in members(tab) {
                if let (Some(k), Some(v)) = (key, val.string()) {
                    keys.insert(k.to_owned(), v.to_owned());
                }
            }
        }
        Ok(Self {
            root,
            name,
            files,
            commands,
            keys,
            approved: false,
            source,
        })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.commands.iter().map(|(k, _)| k.as_str())
    }
    pub fn binding(&self, key: &str) -> Option<&str> {
        self.keys.get(key).map(String::as_str)
    }
    pub fn approved(&self) -> bool {
        self.approved
    }
    pub fn approve(&mut self) {
        self.approved = true
    }
    pub fn path(&self) -> PathBuf {
        self.root.join("project.5ed")
    }
    /// The loaded project in the latest project-file version. Refuses when
    /// the file is no longer trusted or no longer matches what was loaded,
    /// so external edits are never overwritten.
    pub fn reprint(&self) -> io::Result<String> {
        let path = self.path();
        if let Some(reason) = untrusted_reason(&path) {
            return Err(Error::new(
                ErrorKind::PermissionDenied,
                format!("Not rewriting {}: {reason}.", path.display()),
            ));
        }
        if read_source(&path)? != self.source {
            return Err(Error::other("Project file changed. Reload the project."));
        }
        let config = Config::parse(&self.source).map_err(Error::other)?;
        Ok(reprint::print(&config))
    }
    /// Record that the project file now holds `text`, the output of
    /// [`Project::reprint`]. The commands and keys it describes are unchanged.
    pub fn rewritten(&mut self, text: String) {
        self.source = text
    }
    pub fn command(&self, name: &str) -> io::Result<Build> {
        if !self.approved {
            return Err(Error::new(
                ErrorKind::PermissionDenied,
                "Project commands need approval",
            ));
        }
        let path = self.path();
        trusted(&path)?;
        if read_source(&path)? != self.source {
            return Err(Error::other("Project file changed. Reload the project."));
        }
        self.commands
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, c)| c.clone())
            .ok_or_else(|| Error::other("No matching command"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn entry(dir: &Path) -> Value {
        Value::List(vec![
            (
                Some("path".into()),
                Value::String(dir.display().to_string()),
            ),
            (Some("recursive".into()), Value::Bool(true)),
        ])
    }

    #[test]
    fn project_scan_limits_stop_hostile_trees() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..4 {
            fs::write(dir.path().join(format!("f{i}.c")), "x").unwrap();
        }
        let all = [Glob::new("*")];
        let none: [Glob; 0] = [];
        let mut limits = (2, 100);
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &none, &mut limits)
            .expect_err("file limit");
        assert!(err.to_string().contains("file limit"), "{err}");
        let mut limits = (100, 2);
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &none, &mut limits)
            .expect_err("entry limit");
        assert!(err.to_string().contains("entry limit"), "{err}");
        let mut limits = (10, 100);
        let files =
            scan_load_path(&entry(dir.path()), Path::new("/"), &all, &none, &mut limits).unwrap();
        assert_eq!(files.len(), 4);
        // The budget is shared across every load path of one project.
        let mut limits = (4, 100);
        scan_load_path(&entry(dir.path()), Path::new("/"), &all, &none, &mut limits).unwrap();
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &none, &mut limits)
            .expect_err("combined file limit");
        assert!(err.to_string().contains("file limit"), "{err}");
    }

    #[test]
    fn oversized_project_file_is_refused_before_reading_it_all() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("project.5ed"),
            vec![b' '; MAX_PROJECT_BYTES + 1],
        )
        .unwrap();
        let err = match Project::load(dir.path(), &Config::default()) {
            Ok(_) => panic!("oversized project accepted"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("too large"), "{err}");
    }

    #[test]
    fn project_recheck_and_command_refuse_a_file_grown_after_load() {
        let dir = tempfile::tempdir().unwrap();
        let source =
            "version(2); project_name = \"p\"; commands = { .build = { .linux = \"true\", } };";
        std::fs::write(dir.path().join("project.5ed"), source).unwrap();
        let mut project = Project::load(dir.path(), &Config::default()).unwrap();
        project.approve();
        assert!(project.command("build").is_ok());
        std::fs::write(
            dir.path().join("project.5ed"),
            vec![b' '; MAX_PROJECT_BYTES + 1],
        )
        .unwrap();
        let err = project.reprint().unwrap_err();
        assert!(err.to_string().contains("too large"), "{err}");
        let err = match project.command("build") {
            Ok(_) => panic!("oversized project accepted"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("too large"), "{err}");
    }

    #[test]
    fn glob_matches_are_linear_and_correct() {
        let m = |name: &str, pat: &str| Glob::new(pat).matches(name.as_bytes());
        assert!(m("app.rs", "*.rs"));
        assert!(!m("main.c", "*.rs"));
        assert!(m("file name", "file*name"));
        assert!(m(".hidden", ".*"));
        assert!(!m("visible", ".*"));
        assert!(m("exact", "exact"));
        assert!(!m("exactly", "exact"));
        assert!(m("x", "*"));
        assert!(m("", "*"));
        assert!(m("absolute", "abs*e"));
        assert!(m("abcde", "abc*de"));
        // Stars may match empty runs; first and last segments are anchored.
        assert!(m("aXbYc", "*a*b*c*"));
        assert!(m("a-b-c", "a*b*c"));
        assert!(m("axbxc", "a*b*c"));
        assert!(m("abc", "a*b*c"));
        assert!(m("pre-mid-post", "pre*post"));
        assert!(!m("pre", "pre*post"));
        assert!(!m("post", "pre*post"));
        // A hostile, non-UTF-8-ish filename is matched byte-for-byte.
        assert!(m("x\x00y", "x*\x00y"));
        let patterns = [
            "*.rs", "*.tar.gz", "*foo.rs", "*", "exact", "a*b*c", "*name", ".*", "*.",
        ];
        let globs: Vec<Glob> = patterns.iter().map(|p| Glob::new(p)).collect();
        let matcher = Matcher::new(&globs);
        for name in [
            "app.rs",
            "main.c",
            "x.tar.gz",
            "x.gz",
            "foo.rs",
            "xfoo.rs",
            "xfoo.rs.bak",
            "exact",
            "exactly",
            "aXbYc",
            "pre-mid-post",
            "somename",
            "name",
            ".hidden",
            "visible",
            "",
            "a.b.c",
            "x.",
            "x.rs.",
        ] {
            let expected = globs.iter().any(|g| g.matches(name.as_bytes()));
            assert_eq!(
                matcher.matches(name.as_bytes()),
                expected,
                "bucketed matcher disagrees for {name:?}"
            );
        }
    }

    #[test]
    fn hostile_pattern_lists_are_refused_by_load() {
        let dir = tempfile::tempdir().unwrap();
        // One more pattern than the cap.
        let mut patterns = String::from("{");
        for i in 0..=MAX_PATTERNS {
            patterns.push_str(&format!("\"*.{i}\","));
        }
        patterns.push('}');
        fs::write(
            dir.path().join("project.5ed"),
            format!("version(2); patterns={patterns};"),
        )
        .unwrap();
        let err = match Project::load(dir.path(), &Config::default()) {
            Ok(_) => panic!("too many patterns accepted"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("too many patterns"), "{err}");

        // One byte longer than the cap.
        let long = "a".repeat(MAX_PATTERN_LEN + 1);
        fs::write(
            dir.path().join("project.5ed"),
            format!("version(2); patterns={{ \"{long}\" }};"),
        )
        .unwrap();
        let err = match Project::load(dir.path(), &Config::default()) {
            Ok(_) => panic!("over-long pattern accepted"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("too long"), "{err}");
    }

    #[test]
    fn symlink_to_a_file_in_an_untrusted_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let trusted = dir.path().join("trusted");
        let untrusted = dir.path().join("untrusted");
        fs::create_dir(&trusted).unwrap();
        fs::create_dir(&untrusted).unwrap();
        fs::set_permissions(&untrusted, fs::Permissions::from_mode(0o777)).unwrap();
        fs::write(untrusted.join("target"), "x").unwrap();
        let link = trusted.join("link");
        symlink(untrusted.join("target"), &link).unwrap();
        // The link and target are ours, but the target's folder is world-
        // writable, so the link must be refused.
        assert_eq!(untrusted_reason(&link), Some("other users can replace it"));
        // A link to a target in a trusted folder is fine.
        let ok = trusted.join("ok");
        symlink(trusted.join("real"), &ok).unwrap();
        fs::write(trusted.join("real"), "y").unwrap();
        assert_eq!(untrusted_reason(&ok), None);
    }

    #[test]
    fn broken_symlink_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link");
        symlink(dir.path().join("missing"), &link).unwrap();
        assert_eq!(untrusted_reason(&link), Some("it cannot be read"));
    }
    #[test]
    fn group_writable_files_and_folders_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("project.5ed");
        fs::write(&file, "version(2);").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o660)).unwrap();
        assert_eq!(untrusted_reason(&file), Some("other users can change it"));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(untrusted_reason(&file), None);

        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let child = folder.join("build.sh");
        fs::write(&child, "#!/bin/sh\n").unwrap();
        // Sticky+setgid group-writable folder (2770) is still untrusted.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o2770)).unwrap();
        assert_eq!(untrusted_reason(&child), Some("other users can replace it"));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(untrusted_reason(&child), None);
    }

    #[test]
    fn posix_acl_write_entries_are_detected() {
        fn acl(entries: &[(u16, u16)]) -> Vec<u8> {
            let mut v = 2u32.to_le_bytes().to_vec();
            for &(tag, perm) in entries {
                v.extend_from_slice(&tag.to_le_bytes());
                v.extend_from_slice(&perm.to_le_bytes());
                v.extend_from_slice(&0u32.to_le_bytes());
            }
            v
        }
        // Owner write plus read-only group/mask/other is fine.
        assert_eq!(
            acl_has_write(&acl(&[(1, 6), (4, 4), (16, 4), (32, 4)])),
            Ok(false)
        );
        // Named user write.
        assert_eq!(
            acl_has_write(&acl(&[(1, 6), (2, 6), (4, 4), (16, 6), (32, 4)])),
            Ok(true)
        );
        // Named group write.
        assert_eq!(
            acl_has_write(&acl(&[(1, 6), (8, 2), (4, 4), (16, 2), (32, 4)])),
            Ok(true)
        );
        // Group object write.
        assert_eq!(acl_has_write(&acl(&[(1, 6), (4, 6), (32, 4)])), Ok(true));
        // Other write.
        assert_eq!(acl_has_write(&acl(&[(1, 6), (4, 4), (32, 2)])), Ok(true));
        assert!(acl_has_write(&[]).is_err());
        assert!(acl_has_write(&[2, 0, 0, 0, 1]).is_err());
    }

    #[test]
    fn long_command_names_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let name = "x".repeat(MAX_COMMAND_NAME_LEN + 1);
        fs::write(
            dir.path().join("project.5ed"),
            format!("version(2); commands={{ .{name} = {{ .linux = \"true\" }} }};"),
        )
        .unwrap();
        let err = match Project::load(dir.path(), &Config::default()) {
            Ok(_) => panic!("over-long command name accepted"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("too long"), "{err}");
    }

    #[test]
    fn acl_write_xattr_is_refused_when_supported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("project.5ed");
        fs::write(&file, "version(2);").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        let made = std::process::Command::new("setfacl")
            .args(["-m", "u:65534:rw", file.to_str().unwrap()])
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            return;
        }
        assert_eq!(untrusted_reason(&file), Some("other users can change it"));
    }

    #[test]
    fn project_and_build_loaders_refuse_group_writable_sources() {
        let dir = tempfile::tempdir().unwrap();
        let project_file = dir.path().join("project.5ed");
        fs::write(&project_file, "version(2);").unwrap();
        fs::set_permissions(&project_file, fs::Permissions::from_mode(0o660)).unwrap();
        let err = match Project::load(dir.path(), &Config::default()) {
            Ok(_) => panic!("group-writable project accepted"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("other users can change it"),
            "{err}"
        );
        fs::set_permissions(&project_file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Project::load(dir.path(), &Config::default()).is_ok());

        let build = dir.path().join("build.sh");
        fs::write(&build, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&build, fs::Permissions::from_mode(0o660)).unwrap();
        let err = match Build::discover(dir.path(), false) {
            Ok(_) => panic!("group-writable build script accepted"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("other users can change it"),
            "{err}"
        );
        fs::set_permissions(&build, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(Build::discover(dir.path(), false).is_ok());
    }
}
