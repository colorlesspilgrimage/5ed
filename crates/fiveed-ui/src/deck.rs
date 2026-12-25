//! Command Deck window chrome: the title strip, file bars and status bars
//! (`style_workspace_chrome = 2`), following the retired C++ `src/custom/5ed_draw.cpp`,
//! now in the playfully functional pill-and-card style.
//!
//! Incremental split note (M6): the label/path helpers above and the
//! `ViewContext` drawing methods below are the natural seam for future
//! `deck/{labels,draw}.rs` submodules. Moving them needs new module files and
//! coordination with the `draw/bars.rs` callers, so it is deferred.
use super::chrome::{self, Mood, text_in_bar};
use super::*;
use crate::metrics;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

/// The user's home directory and the process working directory, neither of
/// which changes while the editor runs.
pub(super) fn home() -> Option<&'static str> {
    static HOME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    HOME.get_or_init(|| std::env::var("HOME").ok()).as_deref()
}

fn working_dir() -> &'static Path {
    static CWD: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    CWD.get_or_init(|| std::env::current_dir().unwrap_or_default())
}

/// The language label C++ shows in the file bar.
pub(super) fn file_kind(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let lower = ext.to_ascii_lowercase();
    let label = match lower.as_str() {
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some("C++"),
        "h" => Some("C/C++"),
        "c" => Some("C"),
        "py" => Some("Python"),
        "rs" => Some("Rust"),
        "go" => Some("Go"),
        "js" => Some("JavaScript"),
        "ts" => Some("TypeScript"),
        "java" => Some("Java"),
        "cs" => Some("C#"),
        "sh" => Some("Shell"),
        "md" => Some("Markdown"),
        "txt" => Some("Text"),
        "json" => Some("JSON"),
        "toml" => Some("TOML"),
        "yml" | "yaml" => Some("YAML"),
        "html" => Some("HTML"),
        "css" => Some("CSS"),
        "glsl" | "frag" | "vert" => Some("GLSL"),
        "5ed" => Some("5ed config"),
        "cmake" => Some("CMake"),
        _ => None,
    };
    if let Some(label) = label {
        return Some(label.to_string());
    }
    match name {
        "CMakeLists.txt" => Some("CMake".into()),
        "Makefile" => Some("Make".into()),
        _ if !ext.is_empty() && ext.len() <= 8 && ext.len() < name.len() => {
            Some(clean_limited(ext, 32))
        }
        _ => None,
    }
}

/// The project name shown in the deck title pill, sanitized and length-bounded.
fn title_name(name: &str) -> String {
    clean_limited(name, 256)
}

/// The deck title-strip micro line: directory, optional branch and counts,
/// with untrusted path/branch text sanitized and bounded.
fn micro_text(dir: &str, branch: Option<&str>, counts: &str) -> String {
    let mut micro = clean_limited(dir, 2048);
    if let Some(branch) = branch {
        micro.push_str(" · ");
        micro.push_str(&clean_limited(branch, 256));
    }
    micro.push_str(" · ");
    micro.push_str(counts);
    clean_limited(&micro, 4096)
}

/// `dir` with the home directory written as `~`.
pub(super) fn tilde(dir: &str, home: Option<&str>) -> String {
    let home = home.map(|h| h.trim_end_matches('/')).unwrap_or("");
    if home.len() > 1
        && let Some(rest) = dir.strip_prefix(home)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return format!("~{rest}");
    }
    dir.to_string()
}

/// `Endings` as the header and status-strip label: LF, CRLF or BIN.
pub(super) fn endings_label(endings: Endings) -> &'static str {
    match endings {
        Endings::Lf => "LF",
        Endings::Crlf => "CRLF",
        Endings::Binary => "BIN",
    }
}

/// The panel header chip: `PANEL n · ACTIVE` for the focused pane, `PANEL n` otherwise.
pub(super) fn panel_chip(index: usize, active: bool) -> String {
    if active {
        format!("PANEL {} · ACTIVE", index + 1)
    } else {
        format!("PANEL {}", index + 1)
    }
}

/// Status-strip right fields in left-to-right order: tab width, line endings,
/// language and (when known) theme name.
pub(super) fn status_fields(
    tab: usize,
    endings: Endings,
    kind: &str,
    theme: Option<&str>,
) -> Vec<String> {
    let mut fields = vec![
        format!("SPACES: {tab}"),
        endings_label(endings).to_string(),
        kind.to_string(),
    ];
    if let Some(theme) = theme {
        fields.push(format!("THEME: {}", clean_limited(theme, 256)));
    }
    fields
}

/// The file's directory part for the panel header: its parent relative to one
/// of `bases` (with a trailing slash), else the home-shortened parent. Empty
/// when the file sits at a base root or has no parent.
pub(super) fn header_dir(path: Option<&Path>, bases: &[&Path], home: Option<&str>) -> String {
    let Some(parent) = path.and_then(Path::parent) else {
        return String::new();
    };
    for base in bases {
        if let Ok(rel) = parent.strip_prefix(base) {
            let rel = rel.to_string_lossy();
            return if rel.is_empty() {
                String::new()
            } else {
                format!("{rel}/")
            };
        }
    }
    let parent = parent.to_string_lossy();
    if parent.is_empty() {
        return String::new();
    }
    let parent = tilde(&parent, home);
    if parent == "/" {
        "/".into()
    } else {
        format!("{parent}/")
    }
}

/// The compact path shown in the status strip: relative to one of `bases`
/// when the file is under it, else the `~`-shortened path, else the buffer label.
pub(super) fn compact_path(
    path: Option<&Path>,
    label: &str,
    bases: &[&Path],
    home: Option<&str>,
) -> String {
    let Some(path) = path else {
        return label.to_string();
    };
    for base in bases {
        if let Ok(rel) = path.strip_prefix(base)
            && !rel.as_os_str().is_empty()
        {
            return rel.to_string_lossy().into_owned();
        }
    }
    tilde(&path.to_string_lossy(), home)
}

/// The one-line notepad-like explainer, shortened to fit `avail` pixels. The
/// command names are the real ones from the shipped command table.
pub(super) fn notepad_explainer(avail: i32, mut measure: impl FnMut(&str) -> i32) -> &'static str {
    const VARIANTS: [&str; 3] = [
        "Notepad-like mode is selection-based and typing replaces the selection — Alt+X then set_mode_to_notepad_like / set_mode_to_original to switch modes.",
        "Notepad-like: selection-based, typing replaces it — Alt+X then set_mode_to_original to switch.",
        "Selection-based: typing replaces it — Alt+X set_mode_to_original.",
    ];
    for text in VARIANTS {
        if measure(text) <= avail {
            return text;
        }
    }
    VARIANTS[VARIANTS.len() - 1]
}

/// `n` followed by `word`, pluralised with a trailing S.
fn plural(word: &str, n: usize) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "S" })
}

/// Lowercase status-strip plural: "18 lines", "1 error".
fn plural_soft(word: &str, n: usize) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// "2 PANELS · 1 FILE".
pub(super) fn counts(panels: usize, files: usize) -> String {
    format!("{} · {}", plural("PANEL", panels), plural("FILE", files))
}

/// Draw `text` right-aligned at `max_x` inside `bar`; returns the new right bound if it fitted.
fn right_text(
    r: &mut Renderer,
    bar: Rect,
    pad: i32,
    x: i32,
    max_x: i32,
    text: &str,
    ink: u32,
) -> i32 {
    let left = max_x - pad - r.measure(text, true);
    if left > x + pad {
        text_in_bar(r, bar, left, text, ink);
        left - pad
    } else {
        max_x
    }
}

/// The vertical centre for a pill of `text` in `bar`, and the pill height.
fn pill_center(r: &mut Renderer, bar: Rect, text: &str) -> (i32, i32) {
    let (_, h) = chrome::tag_size(r, text, chrome::PILL);
    (bar.y + (bar.h - h) / 2, h)
}

#[derive(Clone, Copy)]
struct SpillStyle {
    tint: u32,
    dot: bool,
    fill_alpha: f32,
    border_alpha: f32,
}

impl SpillStyle {
    /// The soft tinted pill used for branches, following and the Saved badge.
    fn soft(tint: u32, dot: bool) -> Self {
        Self {
            tint,
            dot,
            fill_alpha: 0.10,
            border_alpha: 0.22,
        }
    }

    /// The slightly stronger error pill.
    fn error(tint: u32) -> Self {
        Self {
            tint,
            dot: true,
            fill_alpha: 0.12,
            border_alpha: 0.26,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpillMetrics {
    width: i32,
    height: i32,
    dot_w: i32,
}

/// Geometry of a `spill` pill from its measured label width and line height.
fn spill_metrics(text_w: i32, dot: bool, line: i32) -> SpillMetrics {
    let dot_w = if dot { 10 } else { 0 };
    SpillMetrics {
        width: 9 + dot_w + text_w + 9,
        height: 22.max(line + 4),
        dot_w,
    }
}

fn spill_size(r: &mut Renderer, label: &str, dot: bool) -> (i32, i32) {
    let m = spill_metrics(r.measure(label, true), dot, r.ui_height());
    (m.width, m.height)
}

/// A `spill` pill (dot + label, tinted fill and border), as in the status strip.
fn spill(r: &mut Renderer, bar: Rect, x: i32, label: &str, style: SpillStyle) -> i32 {
    let line = r.ui_height();
    let m = spill_metrics(r.measure(label, true), style.dot, line);
    let y = bar.y + (bar.h - m.height) / 2;
    chrome::boxed(
        r,
        Rect::new(x, y, m.width, m.height),
        m.height / 2,
        chrome::alpha(style.tint, style.border_alpha),
        chrome::alpha(style.tint, style.fill_alpha),
    );
    if style.dot {
        chrome::round_rect(
            r,
            Rect::new(x + 9, y + (m.height - 5) / 2, 5, 5),
            2,
            style.tint,
        );
    }
    r.text(
        x + 9 + m.dot_w,
        y + (m.height - line) / 2,
        label,
        style.tint,
        true,
    );
    m.width
}

/// Right-align a `spill` pill; returns the new right bound if it fitted.
fn right_spill(
    r: &mut Renderer,
    bar: Rect,
    pad: i32,
    x: i32,
    max_x: i32,
    label: &str,
    style: SpillStyle,
) -> i32 {
    let (w, _) = spill_size(r, label, style.dot);
    let left = max_x - pad - w;
    if left > x + pad {
        spill(r, bar, left, label, style);
        left - pad
    } else {
        max_x
    }
}

/// A small mood pill centred in `bar`; returns its width.
fn mood_in_bar(r: &mut Renderer, bar: Rect, x: i32, label: &str, kind: Mood) -> i32 {
    let h = chrome::mood_pill_height(r, true);
    let y = bar.y + (bar.h - h) / 2;
    chrome::mood_pill(r, x, y, label, kind, true)
}

/// Width of the small mood pill `mood_in_bar` draws for `label`/`kind`.
fn mood_width(r: &mut Renderer, label: &str, kind: Mood) -> i32 {
    chrome::mood_pill_size(r, label, kind, true).0
}

/// The panel header's status dot: an 8 px accent circle with a soft halo when
/// the pane is active, a muted dot otherwise. Returns the dot's width.
fn status_dot(r: &mut Renderer, bar: Rect, x: i32, active: bool, palette: &Palette) -> i32 {
    let cy = bar.y + bar.h / 2;
    if active {
        let halo = Rect::new(x - 3, cy - 7, 14, 14);
        let tint = chrome::alpha(palette.pop, 0.18);
        chrome::round_rect(r, halo, 7, tint);
        chrome::round_rect(r, Rect::new(x, cy - 4, 8, 8), 4, palette.pop);
    } else {
        chrome::round_rect(r, Rect::new(x, cy - 4, 8, 8), 4, palette.comment);
    }
    8
}

#[derive(Clone, Copy)]
enum Button {
    Minimize,
    Maximize,
    Close,
}

/// A 24 px round window button in the title strip.
fn window_button(r: &mut Renderer, x: i32, y: i32, kind: Button, palette: &Palette) {
    let (border, ink) = match kind {
        Button::Close => (chrome::alpha(palette.special, 0.35), palette.special),
        _ => (palette.hover, palette.ink2),
    };
    chrome::round_rect(r, Rect::new(x, y, 24, 24), 12, border);
    chrome::round_rect(r, Rect::new(x + 1, y + 1, 22, 22), 11, palette.back);
    match kind {
        Button::Minimize => {
            r.rect(Rect::new(x + 7, y + 12, 10, 1), ink);
        }
        Button::Maximize => {
            let left = x + 8;
            let top = y + 8;
            r.rect(Rect::new(left, top, 8, 1), ink);
            r.rect(Rect::new(left, top + 7, 8, 1), ink);
            r.rect(Rect::new(left, top, 1, 8), ink);
            r.rect(Rect::new(left + 7, top, 1, 8), ink);
        }
        Button::Close => {
            for i in 0..8 {
                r.rect(Rect::new(x + 8 + i, y + 8 + i, 1, 1), ink);
                r.rect(Rect::new(x + 15 - i, y + 8 + i, 1, 1), ink);
            }
        }
    }
}

impl ViewContext<'_> {
    fn inset(&self) -> i32 {
        self.style(
            "bar_text_inset",
            metrics::BAR_TEXT_INSET_DEFAULT,
            metrics::TEXT_INSET_MAX,
        ) as i32
    }

    fn branch(&self) -> Option<(String, usize, usize)> {
        self.git.and_then(|g| g.branch_state())
    }

    /// Directories the compact path and header directory are taken relative to:
    /// the project root (when a project is loaded) and the working directory.
    fn path_bases(&self) -> Vec<&Path> {
        let mut bases = vec![];
        if let Some(project) = &self.build.project {
            bases.push(project.root.as_path());
        }
        bases.push(self.build.directory.as_path());
        bases
    }

    pub(super) fn draw_title_strip(&self, r: &mut Renderer, strip: Rect, palette: &Palette) {
        // Ground-coloured title strip with a hairline along its bottom edge.
        r.rect(strip, palette.back);
        let bar = Rect::new(strip.x, strip.y, strip.w, (strip.h - 1).max(0));
        let bottom = Rect::new(strip.x, strip.y + strip.h - 1, strip.w, 1);
        r.rect(bottom, palette.margin);
        let pad = 14;
        let gap = 10;
        let line = r.ui_height();

        // Three round window buttons at the right.
        let btn = 24;
        let close_x = bar.x + bar.w - pad - btn;
        let btn_y = bar.y + (bar.h - btn) / 2;
        window_button(r, close_x, btn_y, Button::Close, palette);
        window_button(r, close_x - btn - gap, btn_y, Button::Maximize, palette);
        window_button(
            r,
            close_x - (btn + gap) * 2,
            btn_y,
            Button::Minimize,
            palette,
        );
        let right_limit = close_x - (btn + gap) * 2 - gap;

        // Left: filled mint 5ED pill, outlined project pill, micro path/branch/counts.
        let (tag_y, _) = pill_center(r, bar, "5ED");
        let logo = chrome::logo(r, bar.x + pad, tag_y, palette.pop);
        let mut x = logo.x + logo.w + gap;

        let (dir, name) = match &self.build.project {
            Some(p) => (p.root.clone(), Some(p.name.clone())),
            None => (working_dir().to_owned(), None),
        };
        let dir = dir.to_string_lossy().trim_end_matches('/').to_string();
        let dir = if dir.is_empty() { "/".into() } else { dir };
        let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| {
            dir.rsplit('/')
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or(&dir)
                .to_string()
        });
        let dir = tilde(&dir, home());
        let name = title_name(&name);

        let name_y = pill_center(r, bar, &name).0;
        let name_rect = chrome::pill(
            r,
            x,
            name_y,
            &name,
            palette.hover,
            palette.back,
            palette.ink,
        );
        x = name_rect.x + name_rect.w + gap;

        let files = self.files.iter().filter(|f| f.doc.path().is_some()).count();
        let branch = self.branch().map(|(branch, _, _)| branch);
        let counts = counts(self.panes.len(), files);
        let micro = micro_text(&dir, branch.as_deref(), &counts);
        let limit = if self.session.fps.is_some() {
            (right_limit).min(bar.x + bar.w - metrics::TITLE_FPS_OFFSET - gap)
        } else {
            right_limit
        };
        if x < limit {
            let saved = r.clip;
            r.clip = strip
                .intersect(Rect::new(x, bar.y, limit - x, bar.h))
                .intersect(saved);
            let y = bar.y + (bar.h - line) / 2;
            r.text(x, y, &micro, palette.comment, true);
            r.clip = saved;
        }
    }

    /// The panel's header: status dot, directory and file name, MOD badge,
    /// language and line ending, and the panel chip (`PANEL n · ACTIVE`).
    pub(super) fn draw_file_bar(
        &self,
        r: &mut Renderer,
        pane: usize,
        bar: Rect,
        active: bool,
        palette: &Palette,
        endings: Endings,
    ) {
        let file = &self.files[self.panes[pane].file];
        let panel = palette.panel;
        let gap = 8;
        let pad = self.inset();
        if !self.framed() {
            r.rect(bar, panel);
        }
        let y = bar.y + bar.h - metrics::HAIRLINE_H;
        let line = Rect::new(bar.x, y, bar.w, metrics::HAIRLINE_H);
        r.rect(line, palette.margin);
        let saved = r.clip;
        r.clip = bar.intersect(saved);

        let terminal = self.agents.session(pane);
        let agent = terminal.is_some();
        let name = clean_limited(
            terminal.map_or(file.label.as_str(), |t| t.name.as_str()),
            1024,
        );
        let name = name.as_str();
        let path = file.doc.path();
        let agent_label = agent.then(|| format!("agent · {name}"));
        let mood = agent.then(|| {
            if active {
                Mood::Listening
            } else if self.agents.follow
                || self.agents.activity.is_some()
                || self.replay.is_some()
                || terminal.is_some_and(|t| t.status.is_none())
            {
                Mood::Thinking
            } else {
                Mood::Idle
            }
        });

        // Right: the panel chip, then FOLLOWING / language and line ending.
        let mut right = bar.x + bar.w - pad;
        let chip = panel_chip(pane, active);
        let chip_w = if active {
            chrome::tag_size(r, &chip, chrome::FILLED | chrome::PILL).0
        } else {
            r.measure(&chip, true)
        };
        // In a narrow agent pane the agent pill and mood state pill win over the chip.
        let show_chip = match (&agent_label, mood) {
            (Some(label), Some(mood)) => {
                let agent_w = chrome::tag_size(r, label, chrome::FILLED | chrome::PILL).0;
                let needed = 8 + gap + agent_w + gap + mood_width(r, "", mood) + gap;
                bar.w - 2 * pad >= needed + chip_w
            }
            _ => true,
        };
        if show_chip {
            let (tag_y, _) = pill_center(r, bar, &chip);
            if active {
                right = (right - chip_w).max(bar.x + pad);
                chrome::tag(
                    r,
                    right,
                    tag_y,
                    &chip,
                    chrome::alpha(palette.pop, 0.14),
                    palette.pop,
                    chrome::FILLED | chrome::PILL,
                );
            } else {
                right = (right - chip_w).max(bar.x + pad);
                text_in_bar(r, bar, right, &chip, palette.comment);
            }
            right -= gap;
        }

        let mut parts = vec![];
        if self.agents.follow && active {
            parts.push("FOLLOWING".to_string());
        }
        if !agent {
            let kind = path.and_then(file_kind).unwrap_or_else(|| "Text".into());
            parts.push(kind);
            parts.push(endings_label(endings).into());
        }
        if !parts.is_empty() {
            let label = parts.join("   ·   ");
            let start = right - r.measure(&label, true);
            if start > bar.x + pad {
                text_in_bar(r, bar, start, &label, palette.comment);
                right = start - gap;
            }
        }

        // Left stays clear of the right side.
        r.clip = Rect::new(bar.x, bar.y, (right - bar.x).max(0), bar.h).intersect(saved);
        let mut x = bar.x + pad;
        x += status_dot(r, bar, x, active, palette) + gap;
        if agent {
            // Agent pane: `agent · <name>` pill + mood state pill.
            let label = format!("agent · {name}");
            let (tag_y, _) = pill_center(r, bar, &label);
            let pill = if active {
                chrome::tag(
                    r,
                    x,
                    tag_y,
                    &label,
                    chrome::alpha(palette.pop, 0.14),
                    palette.pop,
                    chrome::FILLED | chrome::PILL,
                )
            } else {
                chrome::pill(r, x, tag_y, &label, palette.hover, panel, palette.ink2)
            };
            x = pill.x + pill.w + gap;
            if let Some(mood) = mood
                && x + mood_width(r, "", mood) <= right
            {
                let _ = mood_in_bar(r, bar, x, "", mood);
            }
        } else {
            let bases = self.path_bases();
            let dir = clean_limited(&header_dir(path, &bases, home()), 2048);
            let dirty = file.doc.buffer.is_dirty();
            let mod_pill = chrome::tag_size(r, "MOD", chrome::PILL);
            let mod_reserve = if dirty { mod_pill.0 + 6 } else { 0 };
            let avail = (right - x).max(0);
            let dir_w = if dir.is_empty() {
                0
            } else {
                r.measure(&dir, true)
            };
            let name_w = r.measure(name, true);
            if !dir.is_empty() && dir_w + name_w + mod_reserve <= avail {
                text_in_bar(r, bar, x, &dir, palette.comment);
                x += dir_w;
            }
            let text_right = (right - if dirty { mod_pill.0 + 6 } else { 0 }).max(x);
            let name_clip = Rect::new(x, bar.y, (text_right - x).max(0), bar.h);
            let left_saved = r.clip;
            r.clip = name_clip.intersect(left_saved);
            let end = text_in_bar(
                r,
                bar,
                x,
                name,
                if active { palette.ink } else { palette.ink2 },
            );
            r.clip = left_saved;
            if dirty {
                let pill_x = end + 6;
                if pill_x + mod_pill.0 <= right {
                    let (mod_y, _) = pill_center(r, bar, "MOD");
                    chrome::pill(
                        r,
                        pill_x,
                        mod_y,
                        "MOD",
                        palette.hover,
                        panel,
                        palette.accent,
                    );
                } else if right - end >= 8 {
                    let dot = Rect::new(right - 7, bar.y + (bar.h - 6) / 2, 6, 6);
                    chrome::round_rect(r, dot, 3, palette.accent);
                }
            }
        }
        r.clip = saved;
    }

    /// The panel's status bar: mode/branch pills, compact path and position on
    /// the left; tab width, line ending, language, THEME and the Saved/error
    /// pills on the right.
    // The parameter list is kept for the caller in draw/bars.rs; grouping it
    // into a context struct is deferred to the same split as that module.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_status_bar(
        &self,
        r: &mut Renderer,
        pane: usize,
        bar: Rect,
        active: bool,
        follow: Option<&str>,
        (_, row, col): (usize, usize, usize),
        dirty: bool,
        theme_name: Option<&str>,
        palette: &Palette,
        endings: Endings,
    ) {
        if !self.framed() {
            r.rect(bar, palette.panel);
        }
        let top = Rect::new(bar.x, bar.y, bar.w, metrics::HAIRLINE_H);
        r.rect(top, palette.margin);
        let saved = r.clip;
        r.clip = bar.intersect(saved);
        let pad = self.inset();
        let gap = 8;
        let mut x = bar.x + pad;

        let notepad = self.session.notepad;
        let mode = if notepad { "NOTEPAD-LIKE" } else { "5ED" };
        let mood = if notepad {
            if active { Mood::Listening } else { Mood::Idle }
        } else if active {
            Mood::Saved
        } else {
            Mood::Idle
        };
        x += mood_in_bar(r, bar, x, mode, mood) + gap;

        if let Some((branch, ahead, behind)) = self.branch() {
            let mut label = clean_limited(&branch, 1024);
            if ahead > 0 {
                label.push_str(&format!(" ↑{ahead}"));
            }
            if behind > 0 {
                label.push_str(&format!(" ↓{behind}"));
            }
            x += spill(r, bar, x, &label, SpillStyle::soft(palette.preproc, true)) + gap;
        }

        if self.agents.follow {
            x += spill(r, bar, x, "FOLLOW", SpillStyle::soft(palette.pop, true)) + gap;
        }
        if let Some(name) = follow {
            let name = clean_limited(&name.to_uppercase(), 1024);
            x += spill(r, bar, x, &name, SpillStyle::soft(palette.pop, true)) + gap;
        }

        let file = &self.files[self.panes[pane].file];
        let right_edge = bar.x + bar.w - pad;
        let position = format!("Ln {}, Col {}", row + 1, col + 1);
        let position_w = r.measure(&position, true);
        let bases = self.path_bases();
        let path = clean_limited(
            &compact_path(file.doc.path(), &file.label, &bases, home()),
            2048,
        );
        let path_w = r.measure(&path, true);
        let path_room = right_edge - position_w - gap - x;
        if path_room >= 40 {
            let path_clip = Rect::new(x, bar.y, path_w.min(path_room).max(0), bar.h);
            let left_saved = r.clip;
            r.clip = path_clip.intersect(left_saved);
            text_in_bar(r, bar, x, &path, palette.ink2);
            r.clip = left_saved;
            x += path_w.min(path_room) + gap;
        }
        if x + position_w <= right_edge {
            x = text_in_bar(r, bar, x, &position, palette.ink) + gap;
        }

        let mut max_x = bar.x + bar.w;
        let errors = self.build_errors();
        if errors > 0 {
            max_x = right_spill(
                r,
                bar,
                pad,
                x,
                max_x,
                &plural_soft("error", errors),
                SpillStyle::error(palette.special),
            );
        }
        if active && !dirty {
            max_x = right_spill(
                r,
                bar,
                pad,
                x,
                max_x,
                "Saved",
                SpillStyle::soft(palette.pop, false),
            );
        }
        let kind = file
            .doc
            .path()
            .and_then(file_kind)
            .unwrap_or_else(|| "Text".into());
        let fields = status_fields(self.view.tab, endings, &kind, theme_name);
        for field in fields.iter().rev() {
            max_x = right_text(r, bar, pad, x, max_x, field, palette.ink2);
        }
        r.clip = saved;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_kind_sanitizes_unknown_extensions() {
        let kind = file_kind(Path::new("a.e\x1b[31")).unwrap();
        assert!(!kind.chars().any(char::is_control), "{kind:?}");
        assert!(kind.contains('\u{fffd}'), "{kind:?}");
        let long = file_kind(Path::new("a.\u{009b}\u{009b}\u{009b}\u{009b}")).unwrap();
        assert!(long.len() <= 32, "{}", long.len());
        assert!(!long.chars().any(char::is_control), "{long:?}");
        assert_eq!(file_kind(Path::new("a.rs")).as_deref(), Some("Rust"));
    }

    #[test]
    fn deck_title_labels_are_sanitized_and_bounded() {
        let name = title_name(&format!("proj\x1b[31m\u{9b}{}", "x".repeat(1000)));
        assert!(!name.chars().any(char::is_control), "{name:?}");
        assert!(name.len() <= 259, "{}", name.len());
        let micro = micro_text(
            "/tmp/\x1b[31mdir",
            Some(&format!("main\u{009b}{}", "b".repeat(1000))),
            "1 PANEL · 0 FILES",
        );
        assert!(!micro.chars().any(char::is_control), "{micro:?}");
        assert!(micro.len() <= 4099, "{}", micro.len());
        assert!(micro.contains("1 PANEL · 0 FILES"));
    }

    #[test]
    fn spill_metrics_include_the_dot_only_when_present() {
        let dotted = spill_metrics(30, true, 14);
        assert_eq!(
            dotted,
            SpillMetrics {
                width: 9 + 10 + 30 + 9,
                height: 22,
                dot_w: 10,
            }
        );
        let plain = spill_metrics(30, false, 20);
        assert_eq!(
            plain,
            SpillMetrics {
                width: 9 + 30 + 9,
                height: 24,
                dot_w: 0,
            }
        );
        assert_eq!(spill_metrics(0, true, 40).height, 44);
    }
}
