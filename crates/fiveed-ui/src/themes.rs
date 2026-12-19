use super::*;
use fiveed_render::Renderer;
use std::{collections::BTreeMap, fs, os::unix::fs::MetadataExt, path::PathBuf, time::Duration};

type Stamp = Option<(u64, i64, i64, u64)>;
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
fn read(path: &Path) -> io::Result<String> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > 4 << 20 {
        return Err(io::Error::other(
            "Expected a regular theme file under 4 MiB",
        ));
    }
    fs::read_to_string(path)
}
fn parse(source: &str) -> io::Result<Config> {
    let config = Config::parse(source).map_err(io::Error::other)?;
    if let Some(v) = config.version
        && v > 1
    {
        return Err(io::Error::other(format!(
            "Theme version {v} exceeds supported version 1"
        )));
    }
    if !config
        .assignments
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
    /// The resolved palette of a loaded theme, by entry name (`theme-navy`).
    pub(super) fn palette_for(&self, name: &str) -> Option<crate::palette::Palette> {
        self.entries
            .get(name)
            .map(|(_, cfg)| crate::palette::Palette::resolve(cfg))
    }
}
impl Editor {
    fn theme_log(&mut self, msg: &str) {
        self.log_to_messages(msg);
        eprintln!("5ed theme: {msg}")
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
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "5ed") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if self.themes.entries.contains_key(&name) {
                continue;
            }
            match read(&path).and_then(|src| parse(&src)) {
                Ok(cfg) => {
                    self.themes.entries.insert(name, (path, cfg));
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
        self.themes.entries.insert(name, (path, cfg.clone()));
        self.themes.palette = Some(crate::palette::Palette::resolve(&cfg));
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
                let p = crate::palette::Palette::resolve(theme);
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
                self.themes.watched = None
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
