//! Command Deck window chrome: the title strip, file bars and status bars
//! (`style_workspace_chrome = 2`), following the retired C++ `src/custom/5ed_draw.cpp`,
//! now in the playfully functional pill-and-card style.
use super::chrome::{self, Mood, text_in_bar};
use super::*;
use crate::metrics;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

/// Ink used on filled mint pills, as in the mockup (`#06231a`).
const ON_MINT: u32 = 0xff06231a;

/// The language label C++ shows in the file bar.
pub(super) fn file_kind(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let kinds = [
        ("cpp", "C++"),
        ("cc", "C++"),
        ("cxx", "C++"),
        ("hpp", "C++"),
        ("hh", "C++"),
        ("hxx", "C++"),
        ("h", "C/C++"),
        ("c", "C"),
        ("py", "Python"),
        ("rs", "Rust"),
        ("go", "Go"),
        ("js", "JavaScript"),
        ("ts", "TypeScript"),
        ("java", "Java"),
        ("cs", "C#"),
        ("sh", "Shell"),
        ("md", "Markdown"),
        ("txt", "Text"),
        ("json", "JSON"),
        ("toml", "TOML"),
        ("yml", "YAML"),
        ("yaml", "YAML"),
        ("html", "HTML"),
        ("css", "CSS"),
        ("glsl", "GLSL"),
        ("frag", "GLSL"),
        ("vert", "GLSL"),
        ("5ed", "5ed config"),
        ("cmake", "CMake"),
    ];
    if let Some((_, label)) = kinds.iter().find(|(e, _)| e.eq_ignore_ascii_case(ext)) {
        return Some(label.to_string());
    }
    match name {
        "CMakeLists.txt" => Some("CMake".into()),
        "Makefile" => Some("Make".into()),
        _ if !ext.is_empty() && ext.len() <= 8 && ext.len() < name.len() => Some(ext.into()),
        _ => None,
    }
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

/// A pill tag with separate border, fill and ink colours (radius = height / 2).
fn outline_pill(
    r: &mut Renderer,
    x: i32,
    y: i32,
    text: &str,
    border: u32,
    inside: u32,
    ink: u32,
) -> Rect {
    let (w, h) = chrome::tag_size(r, text, chrome::PILL);
    let rect = Rect::new(x, y, w, h);
    let radius = h / 2;
    chrome::round_rect(r, rect, radius, border);
    chrome::round_rect(
        r,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        (radius - 1).max(0),
        inside,
    );
    let em = r.ui_height() as f32;
    let pad_x = (em * 0.45).round() as i32;
    let pad_y = (em * 0.16).round() as i32;
    r.text(x + 1 + pad_x, y + 1 + pad_y, text, ink, true);
    rect
}

/// The vertical centre for a pill of `text` in `bar`, and the pill height.
fn pill_center(r: &mut Renderer, bar: Rect, text: &str) -> (i32, i32) {
    let (_, h) = chrome::tag_size(r, text, chrome::PILL);
    (bar.y + (bar.h - h) / 2, h)
}

/// A `spill` pill (dot + label, tinted fill and border), as in the status strip.
#[allow(clippy::too_many_arguments)]
fn spill(
    r: &mut Renderer,
    bar: Rect,
    x: i32,
    label: &str,
    tint: u32,
    dot: bool,
    fill_alpha: f32,
    border_alpha: f32,
) -> i32 {
    let text_w = r.measure(label, true);
    let line = r.ui_height();
    let h = 22.max(line + 4);
    let dot_w = if dot { 10 } else { 0 };
    let w = 9 + dot_w + text_w + 9;
    let y = bar.y + (bar.h - h) / 2;
    let radius = h / 2;
    chrome::round_rect(
        r,
        Rect::new(x, y, w, h),
        radius,
        chrome::alpha(tint, border_alpha),
    );
    chrome::round_rect(
        r,
        Rect::new(x + 1, y + 1, w - 2, h - 2),
        (radius - 1).max(0),
        chrome::alpha(tint, fill_alpha),
    );
    if dot {
        chrome::round_rect(r, Rect::new(x + 9, y + (h - 5) / 2, 5, 5), 2, tint);
    }
    r.text(x + 9 + dot_w, y + (h - line) / 2, label, tint, true);
    w
}

/// Right-align a `spill` pill; returns the new right bound if it fitted.
#[allow(clippy::too_many_arguments)]
fn right_spill(
    r: &mut Renderer,
    bar: Rect,
    pad: i32,
    x: i32,
    max_x: i32,
    label: &str,
    tint: u32,
    dot: bool,
    fill_alpha: f32,
    border_alpha: f32,
) -> i32 {
    let text_w = r.measure(label, true);
    let dot_w = if dot { 10 } else { 0 };
    let w = 9 + dot_w + text_w + 9;
    let left = max_x - pad - w;
    if left > x + pad {
        spill(r, bar, left, label, tint, dot, fill_alpha, border_alpha);
        left - pad
    } else {
        max_x
    }
}

/// A small mood pill centred in `bar`; returns its width.
fn mood_in_bar(r: &mut Renderer, bar: Rect, x: i32, label: &str, kind: Mood) -> i32 {
    let h = 22_i32.max(r.ui_height() + 4);
    let y = bar.y + (bar.h - h) / 2;
    chrome::mood_pill(r, x, y, label, kind, true)
}

/// The dotted breadcrumb trail: two dots joined by dotted connectors. Returns the x after it.
fn trail(r: &mut Renderer, bar: Rect, mut x: i32, palette: &Palette) -> i32 {
    let cy = bar.y + bar.h / 2;
    let dot = palette.comment;
    let line = chrome::alpha(palette.comment, 0.75);
    for _ in 0..2 {
        chrome::round_rect(r, Rect::new(x, cy - 2, 4, 4), 2, dot);
        x += 4 + 4;
        for k in (0..10).step_by(4) {
            r.rect(Rect::new(x + k, cy, (10 - k).min(2), 1), line);
        }
        x += 10 + 4;
    }
    x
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

    pub(super) fn draw_title_strip(&self, r: &mut Renderer, strip: Rect, palette: &Palette) {
        // Ground-coloured title strip with a hairline along its bottom edge.
        r.rect(strip, palette.back);
        let bar = Rect::new(strip.x, strip.y, strip.w, (strip.h - 1).max(0));
        r.rect(
            Rect::new(strip.x, strip.y + strip.h - 1, strip.w, 1),
            palette.margin,
        );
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
        let logo = chrome::tag(
            r,
            bar.x + pad,
            tag_y,
            "5ED",
            palette.pop,
            ON_MINT,
            chrome::FILLED | chrome::PILL,
        );
        let mut x = logo.x + logo.w + gap;

        let (dir, name) = match &self.build.project {
            Some(p) => (p.root.clone(), Some(p.name.clone())),
            None => (std::env::current_dir().unwrap_or_default(), None),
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
        let dir = tilde(&dir, std::env::var("HOME").ok().as_deref());

        let name_y = pill_center(r, bar, &name).0;
        let name_rect = outline_pill(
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
        let mut micro = dir;
        if let Some((branch, _, _)) = self.branch() {
            micro.push_str(" · ");
            micro.push_str(&branch);
        }
        micro.push_str(" · ");
        micro.push_str(&counts(self.panes.len(), files));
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

    /// The panel's header: file pill, dotted breadcrumb trail, flags, kind and line endings.
    pub(super) fn draw_file_bar(
        &self,
        r: &mut Renderer,
        pane: usize,
        bar: Rect,
        active: bool,
        palette: &Palette,
    ) {
        let file = &self.files[self.panes[pane].file];
        let panel = palette.panel;
        let gap = 8;
        let pad = self.inset();
        if !self.framed() {
            r.rect(bar, panel);
        }
        r.rect(
            Rect::new(
                bar.x,
                bar.y + bar.h - metrics::HAIRLINE_H,
                bar.w,
                metrics::HAIRLINE_H,
            ),
            palette.margin,
        );
        let saved = r.clip;
        r.clip = bar.intersect(saved);

        let mut right = bar.x + bar.w - pad;
        if file.doc.buffer.is_dirty() {
            let (tag_y, _) = pill_center(r, bar, "MOD");
            let (w, _) = chrome::tag_size(r, "MOD", chrome::PILL);
            right -= w;
            outline_pill(r, right, tag_y, "MOD", palette.hover, panel, palette.accent);
            right -= gap;
        }

        let terminal = self.agents.session(pane);
        let agent = terminal.is_some();
        let name = terminal.map_or(file.label.as_str(), |t| t.name.as_str());
        let path = file.doc.path();

        let mut parts = vec![];
        if self.agents.follow && active {
            parts.push("FOLLOWING".to_string());
        }
        if !agent {
            if let Some(kind) = path.and_then(file_kind) {
                parts.push(kind);
            }
            let b = &file.doc.buffer;
            parts.push(
                match file.endings.unwrap_or_else(|| b.detect_endings()) {
                    Endings::Lf => "LF",
                    Endings::Crlf => "CRLF",
                    Endings::Binary => "BIN",
                }
                .into(),
            );
        }
        if !parts.is_empty() {
            let label = parts.join("   ·   ");
            let start = right - r.measure(&label, true);
            if start > bar.x + pad {
                text_in_bar(r, bar, start, &label, palette.comment);
                right = start - gap;
            }
        }

        r.clip = Rect::new(bar.x, bar.y, (right - bar.x).max(0), bar.h).intersect(saved);
        let mut x = bar.x + pad;
        if agent {
            // Agent pane: agent pill + mood state pill.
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
                outline_pill(r, x, tag_y, &label, palette.hover, panel, palette.ink2)
            };
            x = pill.x + pill.w + gap;
            let mood = if active {
                Mood::Listening
            } else if self.agents.follow
                || self.agents.activity.is_some()
                || self.replay.is_some()
                || terminal.is_some_and(|t| t.status.is_none())
            {
                Mood::Thinking
            } else {
                Mood::Idle
            };
            let _ = mood_in_bar(r, bar, x, "", mood);
        } else {
            let (tag_y, _) = pill_center(r, bar, &file.label);
            let pill = if active {
                chrome::tag(
                    r,
                    x,
                    tag_y,
                    &file.label,
                    chrome::alpha(palette.pop, 0.14),
                    palette.pop,
                    chrome::FILLED | chrome::PILL,
                )
            } else {
                outline_pill(r, x, tag_y, &file.label, palette.hover, panel, palette.ink2)
            };
            x = pill.x + pill.w + gap;
            if let Some(parent) = path
                .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some(name))
                .and_then(|p| p.parent()?.file_name()?.to_str())
                && x + 44 + r.measure(parent, true) <= right
            {
                x = trail(r, bar, x, palette);
                text_in_bar(r, bar, x, parent, palette.comment);
            }
        }
        r.clip = saved;
    }

    /// The panel's status bar: mode/branch pills, saved/error pills and the position readout.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_status_bar(
        &self,
        r: &mut Renderer,
        bar: Rect,
        active: bool,
        follow: Option<&str>,
        (lines, row, col): (usize, usize, usize),
        dirty: bool,
        palette: &Palette,
    ) {
        if !self.framed() {
            r.rect(bar, palette.panel);
        }
        r.rect(
            Rect::new(bar.x, bar.y, bar.w, metrics::HAIRLINE_H),
            palette.margin,
        );
        let saved = r.clip;
        r.clip = bar.intersect(saved);
        let pad = self.inset();
        let gap = 8;
        let mut x = bar.x + pad;
        let mut max_x = bar.x + bar.w;

        let mode = if self.session.notepad {
            "NOTEPAD"
        } else {
            "5ED"
        };
        let mood = if active { Mood::Saved } else { Mood::Idle };
        x += mood_in_bar(r, bar, x, mode, mood) + gap;

        if let Some((branch, ahead, behind)) = self.branch() {
            let mut label = branch;
            if ahead > 0 {
                label.push_str(&format!(" ↑{ahead}"));
            }
            if behind > 0 {
                label.push_str(&format!(" ↓{behind}"));
            }
            x += spill(r, bar, x, &label, palette.preproc, true, 0.10, 0.22) + gap;
        }

        if self.agents.follow {
            x += spill(r, bar, x, "FOLLOW", palette.pop, true, 0.10, 0.22) + gap;
        }
        if let Some(name) = follow {
            x += spill(
                r,
                bar,
                x,
                &name.to_uppercase(),
                palette.pop,
                true,
                0.10,
                0.22,
            ) + gap;
        }

        let position = format!(
            "Ln {} · Col {} · {}",
            row + 1,
            col + 1,
            plural_soft("line", lines)
        );
        max_x = right_text(r, bar, pad, x, max_x, &position, palette.ink2);
        let errors = self.build_errors();
        if errors > 0 {
            max_x = right_spill(
                r,
                bar,
                pad,
                x,
                max_x,
                &plural_soft("error", errors),
                palette.special,
                true,
                0.12,
                0.26,
            );
        }
        if active && !dirty {
            right_spill(
                r,
                bar,
                pad,
                x,
                max_x,
                "Saved",
                palette.pop,
                false,
                0.10,
                0.22,
            );
        }
        r.clip = saved;
    }
}
