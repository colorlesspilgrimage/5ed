//! Linux project files, local builds and compiler navigation.
#![forbid(unsafe_code)]
mod diagnostics;
mod jobs;
mod reprint;
pub use diagnostics::{Diagnostic, Severity};
use fiveed_config::{Config, Value};
pub use jobs::{Build, Job, STOP_GRACE, host_mode};
pub use reprint::VERSION;
use rustix::process::{getegid, geteuid};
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
    m.mode() & 0o002 == 0 && (m.mode() & 0o020 == 0 || m.gid() == getegid().as_raw())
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
    let Some(Ok(parent)) = path.parent().map(fs::metadata) else {
        return Some("its folder cannot be read");
    };
    if !trusted_owner(&parent) {
        return Some("its folder is owned by another user");
    }
    if parent.mode() & 0o1000 == 0 && !trusted_writers(&parent) {
        return Some("other users can replace it");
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

fn matches(name: &[u8], pattern: &str) -> bool {
    let p = pattern.as_bytes();
    let (mut i, mut j) = (0, 0);
    let mut star = None;
    while i < name.len() {
        if p.get(j) == Some(&b'*') {
            j += 1;
            star = Some((i, j))
        } else if p.get(j) == Some(&name[i]) {
            i += 1;
            j += 1
        } else if let Some((start, next)) = star {
            i = start + 1;
            j = next;
            star = Some((i, j))
        } else {
            return false;
        }
    }
    p[j..].iter().all(|c| *c == b'*')
}

const MAX_PROJECT_BYTES: usize = 4 << 20;
const MAX_PROJECT_FILES: usize = 100_000;
const MAX_PROJECT_ENTRIES: usize = 1_000_000;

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
fn scan_load_path(
    entry: &Value,
    root: &Path,
    include: &impl Fn(&str, &std::ffi::OsStr) -> bool,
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
    let mut files = vec![];
    let mut stack = vec![dir];
    while let Some(folder) = stack.pop() {
        for item in fs::read_dir(folder)? {
            let item = item?;
            if limits.1 == 0 {
                return Err(Error::other("Project scan exceeded its entry limit"));
            }
            limits.1 -= 1;
            if include("blacklist_patterns", &item.file_name()) {
                continue;
            }
            let kind = item.file_type()?;
            if kind.is_file() && include("patterns", &item.file_name()) {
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
        let root = path.parent().unwrap().to_path_buf();
        let source = read_source(&path)?;
        let config = Config::parse(&source).map_err(Error::other)?;
        if config.version != Some(2) {
            return Err(Error::other("project.5ed requires version(2)"));
        }
        let name = config.string("project_name").unwrap_or("5ed").to_owned();
        let mut files = vec![];
        let include = |key: &str, name: &std::ffi::OsStr| {
            members(config.get(key))
                .filter_map(|(_, v)| v.string())
                .any(|p| matches(name.as_encoded_bytes(), p))
        };
        let mut limits = (MAX_PROJECT_FILES, MAX_PROJECT_ENTRIES);
        for (_, entry) in members(field(config.get("load_paths"), "linux")) {
            files.extend(scan_load_path(entry, &root, &include, &mut limits)?);
        }
        files.sort();
        files.dedup();
        let mut commands = vec![];
        for (key, value) in members(config.get("commands")) {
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
    use std::ffi::OsStr;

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
        let all = |key: &str, _: &OsStr| key == "patterns";
        let mut limits = (2, 100);
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &mut limits)
            .expect_err("file limit");
        assert!(err.to_string().contains("file limit"), "{err}");
        let mut limits = (100, 2);
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &mut limits)
            .expect_err("entry limit");
        assert!(err.to_string().contains("entry limit"), "{err}");
        let mut limits = (10, 100);
        let files = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &mut limits).unwrap();
        assert_eq!(files.len(), 4);
        // The budget is shared across every load path of one project.
        let mut limits = (4, 100);
        scan_load_path(&entry(dir.path()), Path::new("/"), &all, &mut limits).unwrap();
        let err = scan_load_path(&entry(dir.path()), Path::new("/"), &all, &mut limits)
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
}
