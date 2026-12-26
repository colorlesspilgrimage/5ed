use super::*;
use fiveed_render::Renderer;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::{
    cell::RefCell, collections::BTreeMap, fs, os::unix::fs::MetadataExt, path::PathBuf,
    time::Duration,
};

type Stamp = Option<(u64, i64, i64, u64)>;
/// A theme file is a whole config; beyond these limits it is malformed input.
const MAX_THEME_BYTES: u64 = 4 << 20;
const MAX_THEME_SETTINGS: usize = 4096;
/// A hot directory with this many `.5ed` files is not a themes folder.
const MAX_THEME_FILES: usize = 512;
/// Parser value budget for one theme file; normal themes are far smaller.
const MAX_THEME_VALUES: usize = 32_768;
/// Aggregate bytes read from one themes folder.
const MAX_THEME_FOLDER_BYTES: usize = 64 << 20;
/// Aggregate assignments retained across all loaded themes.
const MAX_THEME_TOTAL_SETTINGS: usize = 32_768;
/// Aggregate parsed values/nodes retained across all loaded themes.
const MAX_THEME_TOTAL_VALUES: usize = 131_072;

#[cfg(target_os = "linux")]
pub(crate) const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
pub(crate) const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_os = "macos")]
pub(crate) const O_NONBLOCK: i32 = 0x0004;
#[cfg(target_os = "macos")]
pub(crate) const O_NOFOLLOW: i32 = 0x0100;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) const O_NONBLOCK: i32 = 0;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) const O_NOFOLLOW: i32 = 0;

/// Open `path` without blocking on a FIFO and without following a symlink,
/// then require the opened handle itself to be a regular file. `expected` is
/// the error message returned for anything else.
pub(crate) fn open_regular(path: &Path, expected: &str, write: bool) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(!write)
        .write(write)
        .create(write)
        .custom_flags(O_NONBLOCK | O_NOFOLLOW)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(expected));
    }
    Ok(file)
}
fn sources(path: &Path) -> [PathBuf; 3] {
    let root = path.with_extension("");
    [
        path.to_owned(),
        root.join("ui.frag"),
        root.join("post.frag"),
    ]
}
fn stamps(path: &Path) -> [Stamp; 3] {
    sources(path).map(|file| {
        let m = fs::metadata(file).ok()?;
        Some((m.ino(), m.mtime(), m.mtime_nsec(), m.len()))
    })
}
/// Bounded non-blocking read of up to `max` bytes (plus one to detect overflow).
pub(crate) fn read_capped(file: fs::File, max: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read(path: &Path) -> io::Result<String> {
    let expected = "Expected a regular theme file under 4 MiB";
    let file = open_regular(path, expected, false)?;
    let bytes = read_capped(file, MAX_THEME_BYTES).map_err(|e| {
        if e.kind() == io::ErrorKind::WouldBlock {
            io::Error::other(expected)
        } else {
            e
        }
    })?;
    if bytes.len() as u64 > MAX_THEME_BYTES {
        return Err(io::Error::other(expected));
    }
    String::from_utf8(bytes).map_err(|_| io::Error::other("Theme file is not UTF-8"))
}
/// The `.5ed` files in a themes folder, bounded so a hot directory full of
/// hostile files cannot make theme loading unbounded work.
fn theme_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "5ed"))
        .take(MAX_THEME_FILES)
        .collect()
}
fn parse(source: &str) -> io::Result<Config> {
    let config = Config::parse_with_limit(source, MAX_THEME_VALUES).map_err(io::Error::other)?;
    if config.len() > MAX_THEME_SETTINGS {
        return Err(io::Error::other(format!(
            "Too many theme settings (limit {MAX_THEME_SETTINGS})"
        )));
    }
    if let Some(v) = config.version
        && v > 1
    {
        return Err(io::Error::other(format!(
            "Theme version {v} exceeds supported version 1"
        )));
    }
    if !config
        .iter()
        .any(|(key, _, _)| key.starts_with("defcolor_") || key.starts_with("style_"))
    {
        return Err(io::Error::other("No theme settings"));
    }
    Ok(config)
}
#[derive(Default)]
pub(super) struct Themes {
    pub entries: BTreeMap<String, (PathBuf, Config)>,
    pub current: String,
    dirs: Vec<PathBuf>,
    watched: Option<(PathBuf, [Stamp; 3])>,
    shaders: Option<[Option<String>; 2]>,
    animated: bool,
    /// The resolved palette of `theme`, rebuilt when a theme activates.
    pub palette: Option<crate::palette::Palette>,
    /// Resolved palettes of loaded entries, keyed by entry name. Invalidated
    /// whenever an entry is replaced or the entries are cleared.
    palettes: RefCell<BTreeMap<String, crate::palette::Palette>>,
    /// Bumped whenever entries or the active theme change, so caches keyed on
    /// theme names and palettes do not depend on allocation addresses.
    pub(super) revision: u64,
}
impl Themes {
    pub fn choices<'a>(
        &'a self,
        filter: &str,
    ) -> impl Iterator<Item = (&'a String, &'a (PathBuf, Config))> {
        let filter = filter.to_lowercase();
        self.entries
            .iter()
            .filter(move |(name, _)| name.to_lowercase().contains(&filter))
    }
    fn cached_palette(&self, name: &str, cfg: &Config) -> crate::palette::Palette {
        if let Some(p) = self.palettes.borrow().get(name) {
            return p.clone();
        }
        let p = crate::palette::Palette::resolve(cfg);
        self.palettes
            .borrow_mut()
            .insert(name.to_owned(), p.clone());
        p
    }
    /// The resolved palette of a loaded theme, by entry name (`theme-navy`).
    pub(super) fn palette_for(&self, name: &str) -> Option<crate::palette::Palette> {
        let (_, cfg) = self.entries.get(name)?;
        Some(self.cached_palette(name, cfg))
    }
    fn retained_settings(&self) -> usize {
        self.entries.values().map(|(_, cfg)| cfg.len()).sum()
    }
    fn retained_values(&self) -> usize {
        self.entries
            .values()
            .map(|(_, cfg)| cfg.value_count())
            .sum()
    }
}
/// One-line sanitized text for both the message buffer and stderr. Theme
/// paths and config-derived names are untrusted and may carry terminal
/// control sequences; cap the length too.
fn theme_log_text(msg: &str) -> String {
    clean_limited(msg, 4096)
}

impl Editor {
    fn theme_log(&mut self, msg: &str) {
        let clean = theme_log_text(msg);
        self.log_to_messages(&clean);
        eprintln!("5ed theme: {clean}")
    }
    pub fn load_themes(&mut self, paths: &fiveed_config::Paths) {
        self.themes.dirs = paths.0.iter().map(|d| d.join("themes")).collect();
        self.default_themes();
        let name = self
            .build
            .settings
            .string("default_theme_name")
            .unwrap_or("command-deck");
        let key = if self.themes.entries.contains_key(name) {
            name.to_owned()
        } else {
            format!("theme-{name}")
        };
        if let Some((path, cfg)) = self.themes.entries.get(&key).cloned() {
            self.activate(path, cfg)
        } else {
            self.theme_log(&format!("Missing theme {key}"))
        }
    }
    fn folder(&mut self, dir: &Path) {
        let mut bytes_used = 0usize;
        for path in theme_files(dir) {
            if self.themes.entries.len() >= MAX_THEME_FILES {
                break;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if self.themes.entries.contains_key(&name) {
                continue;
            }
            let src = match read(&path) {
                Ok(src) => src,
                Err(e) => {
                    self.theme_log(&format!("{}: {e}", path.display()));
                    continue;
                }
            };
            if bytes_used.saturating_add(src.len()) > MAX_THEME_FOLDER_BYTES {
                self.theme_log(&format!(
                    "{}: theme folder byte limit exceeded",
                    path.display()
                ));
                break;
            }
            bytes_used += src.len();
            match parse(&src) {
                Ok(cfg) => {
                    if self.themes.retained_settings().saturating_add(cfg.len())
                        > MAX_THEME_TOTAL_SETTINGS
                        || self
                            .themes
                            .retained_values()
                            .saturating_add(cfg.value_count())
                            > MAX_THEME_TOTAL_VALUES
                    {
                        self.theme_log(&format!(
                            "{}: too many theme settings in loaded themes",
                            path.display()
                        ));
                        continue;
                    }
                    self.themes.entries.insert(name, (path, cfg));
                    self.themes.revision = self.themes.revision.wrapping_add(1);
                }
                Err(e) => self.theme_log(&format!("{}: {e}", path.display())),
            }
        }
    }
    fn default_themes(&mut self) {
        for dir in self.themes.dirs.clone() {
            self.folder(&dir)
        }
    }
    fn activate(&mut self, path: PathBuf, cfg: Config) {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let [_, ui, post] = sources(&path);
        let shaders = [ui, post].map(|file| match read(&file) {
            Ok(code) => Some(code),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                self.theme_log(&format!("{}: {e}", file.display()));
                None
            }
        });
        self.themes.animated = shaders.iter().any(Option::is_some);
        self.themes.shaders = Some(shaders);
        self.themes.watched = Some((path.clone(), stamps(&path)));
        self.themes.current = name.clone();
        self.themes
            .entries
            .insert(name.clone(), (path, cfg.clone()));
        self.themes.palettes.borrow_mut().remove(&name);
        self.themes.palette = Some(crate::palette::Palette::resolve(&cfg));
        self.themes.revision = self.themes.revision.wrapping_add(1);
        self.theme = cfg;
    }
    pub(super) fn refresh_theme(&mut self) -> bool {
        let Some((path, stamp)) = &mut self.themes.watched else {
            return false;
        };
        let fresh = stamps(path);
        if *stamp == fresh {
            return false;
        }
        *stamp = fresh;
        let path = path.clone();
        match read(&path).and_then(|s| parse(&s)) {
            Ok(cfg) => self.activate(path, cfg),
            Err(e) => self.theme_log(&format!("{}: {e}", path.display())),
        }
        true
    }
    pub(super) fn prepare_theme(&mut self, renderer: &mut Renderer) {
        if let Some([ui, post]) = self.themes.shaders.take() {
            let errors = renderer.set_shaders(ui.as_deref(), post.as_deref());
            self.themes.animated =
                errors.len() < usize::from(ui.is_some()) + usize::from(post.is_some());
            for msg in errors {
                self.theme_log(&format!("{} / {msg}", self.themes.current))
            }
        }
    }
    pub fn animation_period(&self, idle: Duration) -> Option<Duration> {
        if self.session.fps.is_some() {
            return Some(Duration::from_millis(16));
        }
        let cfg = &self.build.settings;
        let timeout = cfg.number("animation_idle_timeout").unwrap_or(120);
        if !self.themes.animated
            || (timeout != 0
                && cfg.string("animation_idle_timeout") != Some("never")
                && idle.as_secs() >= timeout as u64)
        {
            return None;
        }
        let fps = self.theme.number("style_shader_fps").unwrap_or(0).min(120);
        (fps > 0).then(|| Duration::from_secs_f64(1. / fps as f64))
    }
    /// Theme lister choices; the single provider used by `Query::choices`.
    pub(super) fn theme_choices(&self, filter: &str) -> Vec<Choice> {
        self.themes
            .choices(filter)
            .map(|(name, (_, theme))| {
                let p = self.themes.cached_palette(name, theme);
                Choice {
                    text: name.clone(),
                    swatches: vec![
                        p.back,
                        p.bar,
                        p.ink,
                        p.keyword,
                        p.str_constant,
                        p.int_constant,
                    ],
                    current: *name == self.themes.current,
                    action: ChoiceAction::Theme,
                    ..Choice::default()
                }
            })
            .collect()
    }
    pub(super) fn choose_theme(&mut self, q: &CommandQuery) -> io::Result<()> {
        let choice = q
            .choices(self)
            .into_iter()
            .nth(q.selected)
            .ok_or_else(|| io::Error::other("No matching theme"))?;
        let (path, cfg) = self
            .themes
            .entries
            .get(&choice.text)
            .cloned()
            .ok_or_else(|| io::Error::other("No matching theme"))?;
        let cfg = if self
            .themes
            .watched
            .as_ref()
            .is_some_and(|(p, _)| p == &path)
        {
            cfg
        } else {
            parse(&read(&path)?)?
        };
        self.activate(path, cfg);
        Ok(())
    }
    pub(super) fn theme_action(&mut self, cmd: Command) -> io::Result<()> {
        let Some(action) = command::theme_action(cmd) else {
            return Ok(());
        };
        match action {
            command::ThemeAction::Lister => self.ask(cmd),
            command::ThemeAction::DefaultFolder => self.default_themes(),
            command::ThemeAction::HotDirectory => self.folder(&self.build.directory.clone()),
            command::ThemeAction::Clear => {
                self.themes.entries.clear();
                self.themes.palettes.borrow_mut().clear();
                self.themes.watched = None;
                self.themes.revision = self.themes.revision.wrapping_add(1)
            }
            command::ThemeAction::CurrentBuffer => {
                let f = self.file();
                let path = f
                    .doc
                    .path()
                    .ok_or_else(|| io::Error::other("Save the theme first"))?
                    .to_owned();
                let bytes = f.doc.buffer.bytes();
                let src = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
                match parse(src) {
                    Ok(cfg) => self.activate(path, cfg),
                    Err(e) => {
                        self.theme_log(&format!("{}: {e}", path.display()));
                        return Err(e);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_limits_refuse_hostile_files() {
        let many = "a = 1; ".repeat(MAX_THEME_SETTINGS + 1) + "defcolor_back = 1;";
        let err = parse(&many).unwrap_err().to_string();
        assert!(err.contains("Too many theme settings"), "{err}");
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.5ed");
        std::fs::write(&big, vec![b' '; MAX_THEME_BYTES as usize + 1]).unwrap();
        let err = read(&big).unwrap_err().to_string();
        assert!(err.contains("under 4 MiB"), "{err}");
        let bad = dir.path().join("bad.5ed");
        std::fs::write(&bad, b"\xff\xfe").unwrap();
        assert!(read(&bad).is_err());
        let folder = dir.path().join("themes");
        std::fs::create_dir(&folder).unwrap();
        for i in 0..(MAX_THEME_FILES + 10) {
            std::fs::write(folder.join(format!("t{i}.5ed")), "defcolor_back = 1;").unwrap();
        }
        assert_eq!(theme_files(&folder).len(), MAX_THEME_FILES);
    }

    #[test]
    fn fifo_theme_files_and_shaders_fail_without_blocking() {
        use std::sync::mpsc;
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("theme-pipe.5ed");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            return;
        }
        let path = fifo.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(read(&path).is_err());
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(true),
            "a FIFO theme must be refused promptly"
        );

        let root = dir.path().join("theme-x");
        std::fs::create_dir_all(&root).unwrap();
        let shader = root.join("ui.frag");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&shader)
                .status()
                .unwrap()
                .success()
        );
        let (tx, rx) = mpsc::channel();
        let path = shader.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read(&path).is_err());
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(true),
            "a FIFO shader must be refused promptly"
        );

        // Symlinks are not followed for theme sources either.
        let real = dir.path().join("real.5ed");
        std::fs::write(&real, "defcolor_back = 1;").unwrap();
        let link = dir.path().join("link.5ed");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(read(&link).is_err());
    }

    #[test]
    fn resolved_palettes_are_cached_per_entry() {
        let cfg = |color: &str| Config::parse(&format!("defcolor_back = {color};")).unwrap();
        let mut themes = Themes::default();
        themes.entries.insert(
            "theme-a".into(),
            (PathBuf::from("theme-a.5ed"), cfg("0xFF010203")),
        );
        let first = themes.palette_for("theme-a").unwrap();
        assert_eq!(first.back, 0xff010203);
        assert_eq!(themes.palettes.borrow().len(), 1);
        let second = themes.palette_for("theme-a").unwrap();
        assert_eq!(first, second);
        assert_eq!(themes.palettes.borrow().len(), 1);
        themes.entries.insert(
            "theme-a".into(),
            (PathBuf::from("theme-a.5ed"), cfg("0xFF0A0B0C")),
        );
        themes.palettes.borrow_mut().remove("theme-a");
        assert_eq!(themes.palette_for("theme-a").unwrap().back, 0xff0a0b0c);
    }
    #[test]
    fn theme_log_text_sanitizes_controls_and_caps_length() {
        let raw = format!("\x1b]0;title\x07 path\n{}\u{9b}", "x".repeat(5000));
        let clean = theme_log_text(&raw);
        assert!(!clean.chars().any(char::is_control), "{clean:?}");
        assert!(clean.contains('\u{fffd}'));
        assert!(clean.len() <= 4096 + 3, "{}", clean.len());
        assert!(clean.ends_with('…'));
    }

    #[test]
    fn huge_theme_lists_are_rejected_before_retention() {
        let mut src = String::from("defcolor_back = {");
        for _ in 0..(MAX_THEME_VALUES + 10) {
            src.push_str("1,");
        }
        src.push_str("};");
        let err = parse(&src).unwrap_err().to_string();
        assert!(
            err.contains("value limit") || err.contains("too many"),
            "{err}"
        );
    }
}
