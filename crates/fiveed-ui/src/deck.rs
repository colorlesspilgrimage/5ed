//! Command Deck window chrome: the title strip, file bars and status bars
//! (`style_workspace_chrome = 2`), following the retired C++ `src/custom/5ed_draw.cpp`.
use super::chrome::{self, text_in_bar};
use super::*;
use crate::metrics;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

const LOGO: [&str; 7] = [
    "##### ##### #### ",
    "#     #     #   #",
    "#     #     #   #",
    "##### ####  #   #",
    "    # #     #   #",
    "    # #     #   #",
    "##### ##### #### ",
];
const FILE: [&str; 7] = [
    "####  ", "#  ## ", "#  ###", "#    #", "#    #", "#    #", "######",
];
const TERMINAL: [&str; 7] = [
    "#      ", " #     ", "  #    ", "   #   ", "  #    ", " #     ", "#  ####",
];

/// A pixel symbol on the grid the interface font sets, centred on `bar`. Returns the x after it.
fn symbol(r: &mut Renderer, bar: Rect, x: i32, rows: &[&str; 7], ink: u32) -> i32 {
    let unit = (r.ui_height() as f32 / 10.).round().max(1.) as i32;
    let top = bar.y + (bar.h - 7 * unit) / 2;
    for (i, row) in rows.iter().enumerate() {
        let bytes = row.as_bytes();
        let mut j = 0;
        while j < bytes.len() {
            if bytes[j] != b'#' {
                j += 1;
                continue;
            }
            let first = j;
            while j < bytes.len() && bytes[j] == b'#' {
                j += 1
            }
            let y = top + i as i32 * unit;
            r.rect(
                Rect::new(x + first as i32 * unit, y, (j - first) as i32 * unit, unit),
                ink,
            );
        }
    }
    x + rows[0].len() as i32 * unit
}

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

impl ViewContext<'_> {
    fn inset(&self) -> i32 {
        self.style(
            "bar_text_inset",
            metrics::BAR_TEXT_INSET_DEFAULT,
            metrics::TEXT_INSET_MAX,
        ) as i32
    }

    pub(super) fn draw_title_strip(&self, r: &mut Renderer, strip: Rect, palette: &Palette) {
        let amber = palette.accent;
        let green = palette.pop;
        let muted = palette.pop2;
        r.rect(strip, palette.bar);
        // Panels with their own border already draw a rule along their top edge.
        let rule = if self.style("panel_border", 0, 1) > 0 {
            0
        } else {
            metrics::RULE_H
        };
        if rule > 0 {
            r.rect(
                Rect::new(strip.x, strip.y + strip.h - rule, strip.w, rule),
                chrome::alpha(amber, 0.6),
            );
        }
        let bar = Rect::new(strip.x, strip.y, strip.w, strip.h - rule);
        let pad = self.inset();
        let gap = metrics::CHROME_GAP;
        let line = r.ui_height();
        let text_y = bar.y + (bar.h - line) / 2;

        // The right side first, so the left side can stop short of it.
        let disk = "DISK WATCH";
        let mut max_x = bar.x + bar.w - pad;
        let disk_x = max_x - r.measure(disk, true);
        if disk_x > bar.x + pad + 92 {
            let cy = bar.y + bar.h / 2;
            r.rounded(Rect::new(disk_x - 15, cy - 4, 8, 8), green, 4);
            text_in_bar(r, bar, disk_x, disk, green);
            max_x = disk_x - 15 - gap * 2;
        }

        let mut x = symbol(r, bar, bar.x + pad, &LOGO, amber) + gap;
        r.rect(Rect::new(x, text_y, 1, line), palette.hover);
        x += gap;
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
        let files = self.files.iter().filter(|f| f.doc.path().is_some()).count();
        let counts = counts(self.panes.len(), files);
        let counts_x = max_x - r.measure(&counts, true);
        if counts_x > x + r.measure(&name, true).min(160) + gap {
            text_in_bar(r, bar, counts_x, &counts, muted);
            max_x = counts_x - gap;
        }
        // Keep the project name when its full path does not fit, without repeating a basename.
        let same = dir.rsplit('/').next() == Some(name.as_str());
        let prefix = if same {
            &dir[..dir.len() - name.len()]
        } else {
            dir.as_str()
        };
        let name_width = r.measure(&name, true);
        let extra = if same { 0 } else { gap };
        if !prefix.is_empty() && x + r.measure(prefix, true) + extra + name_width <= max_x {
            x = text_in_bar(r, bar, x, prefix, palette.comment) + extra;
        }
        if x + name_width <= max_x {
            text_in_bar(r, bar, x, &name, palette.ink);
        }
    }

    /// The panel's header: icon, name, parent folder, MOD and DISK flags, kind and line endings.
    pub(super) fn draw_file_bar(
        &self,
        r: &mut Renderer,
        pane: usize,
        bar: Rect,
        active: bool,
        palette: &Palette,
    ) {
        let file = &self.files[self.panes[pane].file];
        let amber = palette.accent;
        let mute = palette.comment;
        let pop2 = palette.pop2;
        let ground = palette.back;
        let ink = if active { palette.ink } else { pop2 };
        r.rect(bar, palette.bar);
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
        let gap = self.inset();
        let mut right = bar.x + bar.w - gap;
        if file.doc.buffer.is_dirty() {
            let (w, _) = chrome::tag_size(r, "MOD", chrome::THIN);
            right -= w;
            chrome::tag_in_bar(r, bar, right, "MOD", amber, ground, chrome::THIN);
            right -= gap;
        }
        r.clip = Rect::new(bar.x, bar.y, (right - bar.x).max(0), bar.h).intersect(saved);
        let terminal = self.agents.session(pane);
        let agent = terminal.is_some();
        let name = terminal.map_or(file.label.as_str(), |t| t.name.as_str());
        let mut x = bar.x + gap;
        if right - x > 100 {
            let icon = if agent { &TERMINAL } else { &FILE };
            x = symbol(r, bar, x, icon, if active { amber } else { mute }) + 8;
        }
        x = text_in_bar(r, bar, x, name, ink) + gap;
        if active {
            r.rect(
                Rect::new(bar.x, bar.y + bar.h - 2, (x - bar.x).min(bar.w), 2),
                amber,
            );
        }
        let mut parts = vec![];
        if self.agents.follow && active {
            parts.push("FOLLOWING".to_string());
        }
        let path = file.doc.path();
        if let Some(kind) = path.and_then(file_kind) {
            parts.push(kind);
        }
        if !agent {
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
            if start >= x {
                text_in_bar(r, bar, start, &label, pop2);
                right = start - gap;
            }
        }
        if let Some(parent) = path
            .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some(name))
            .and_then(|p| p.parent()?.file_name()?.to_str())
            && x + r.measure(parent, true) < right
        {
            text_in_bar(r, bar, x, parent, mute);
        }
        r.clip = saved;
    }

    /// The panel's status bar: the mode segment, follow mode, then the line count and cursor position.
    pub(super) fn draw_status_bar(
        &self,
        r: &mut Renderer,
        bar: Rect,
        active: bool,
        follow: Option<&str>,
        (lines, row, col): (usize, usize, usize),
        palette: &Palette,
    ) {
        let green = palette.pop;
        let ground = palette.back;
        let hair = palette.margin;
        let pop2 = palette.pop2;
        r.rect(bar, palette.bar);
        r.rect(Rect::new(bar.x, bar.y, bar.w, metrics::HAIRLINE_H), hair);
        let saved = r.clip;
        r.clip = bar.intersect(saved);
        let pad = self.inset();
        let mut x = bar.x;
        let mut max_x = bar.x + bar.w;
        // One segment: optional fill and square, split from the next by a hairline.
        let segment = |r: &mut Renderer, x: &mut i32, max_x: i32, text: &str, ink, fill, square| {
            let square_w = if square != 0 { 14 } else { 0 };
            let width = pad * 2 + square_w + r.measure(text, true);
            if *x + width > max_x {
                return;
            }
            let seg = Rect::new(*x, bar.y + 1, width, bar.h - 1);
            if fill != 0 {
                r.rect(seg, fill)
            }
            let mut tx = *x + pad;
            if square != 0 {
                r.rect(Rect::new(tx, seg.y + seg.h / 2 - 4, 8, 8), square);
                tx += square_w;
            }
            text_in_bar(r, seg, tx, text, ink);
            r.rect(Rect::new(seg.x + seg.w, seg.y, 1, seg.h), hair);
            *x = seg.x + seg.w + 1;
        };
        if active {
            let mode = if self.session.notepad {
                "NOTEPAD"
            } else {
                "5ED"
            };
            segment(r, &mut x, max_x, mode, ground, green, 0);
        }
        let position = format!("LN {}    COL {}", row + 1, col + 1);
        let ink = if active { palette.ink } else { pop2 };
        max_x = right_text(r, bar, pad, x, max_x, &position, ink);
        let errors = self.build_errors();
        if errors > 0 {
            max_x = right_text(
                r,
                bar,
                pad,
                x,
                max_x,
                &plural("ERROR", errors),
                palette.special,
            );
        }
        if self.agents.follow {
            segment(r, &mut x, max_x, "FOLLOW", green, 0, green);
        }
        if let Some(name) = follow {
            segment(r, &mut x, max_x, &name.to_uppercase(), green, 0, green);
        }
        right_text(
            r,
            bar,
            pad,
            x,
            max_x,
            &plural("LINE", lines),
            palette.comment,
        );
        r.clip = saved;
    }
}
