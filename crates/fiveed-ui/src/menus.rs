//! Listers and query bars. A lister fills the active panel: a field with the typed text, the rows
//! and, for commands, the selected command's description. A query bar runs along the top of the
//! panel's text. With the Command Deck chrome (`style_workspace_chrome = 2`) they take its look;
//! other themes follow the list styles.
use super::*;
use crate::chrome;
use crate::metrics;
use crate::palette::Palette;
use crate::query::MAX_CHOICE_LABEL;
use fiveed_render::{Rect, Renderer};

pub(super) struct Menu {
    pub title: &'static str,
    pub rows: Vec<Choice>,
    /// Items before filtering, shown as "matches / total"; None for a lister that lists nothing.
    pub total: Option<usize>,
    pub help: bool,
    pub swatches: bool,
    /// The text to highlight in the rows, when it is not the whole field.
    pub filter: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    Open(Command),
    Command(Command),
}

/// Fallback only reachable if the cache disappears between population and
/// borrow; keeps `cached_menu` panic-free without assuming the invariant.
static EMPTY_MENU: std::sync::LazyLock<Menu> = std::sync::LazyLock::new(|| Menu {
    title: "",
    rows: Vec::new(),
    total: None,
    help: false,
    swatches: false,
    filter: None,
});

/// The last lister menu built for a frame. Reused while the query, its input
/// and the external state its rows come from are unchanged.
pub(super) struct MenuCache {
    kind: MenuKind,
    input: String,
    total: Option<usize>,
    epoch: u64,
    menu: Menu,
}

fn menu_kind(q: &Query) -> Option<MenuKind> {
    if !q.is_lister() {
        return None;
    }
    match q {
        Query::Open(o) => Some(MenuKind::Open(o.cmd())),
        Query::Command(cq) => Some(MenuKind::Command(cq.cmd)),
        _ => None,
    }
}

fn key_parts(key: &str) -> Vec<String> {
    key.split(['*', '_', ' '])
        .filter(|p| !p.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Defensive bound on per-frame menu matching; callers already clip row text
/// to `MAX_CHOICE_LABEL` plus its ellipsis.
const MAX_MATCH_BYTES: usize = MAX_CHOICE_LABEL + 4;

/// [`matched_runs`] with the key's lowered parts precomputed once per frame.
fn matched_runs_parts<'a>(text: &'a str, parts: &[String]) -> Vec<(&'a str, bool)> {
    let (text, _) = crate::raw_prefix(text, MAX_MATCH_BYTES);
    let lower = text.to_lowercase();
    let mut runs = vec![];
    let mut at = 0;
    if lower.len() == text.len() {
        for needle in parts {
            if at > lower.len() || !lower.is_char_boundary(at) {
                break;
            }
            let Some(found) = lower[at..].find(needle).map(|i| i + at) else {
                break;
            };
            let end = found + needle.len();
            if end > text.len() || !text.is_char_boundary(found) || !text.is_char_boundary(end) {
                break;
            }
            if found > at {
                runs.push((&text[at..found], false))
            }
            runs.push((&text[found..end], true));
            at = end;
        }
    }
    if at < text.len() {
        runs.push((&text[at..], false))
    }
    runs
}

/// Splits `text` into (part, matched) runs: each word of `key` (split at `*`, `_` and spaces) is
/// found in order, ignoring case, as the C++ lister colours its matches.
#[cfg(test)]
pub(super) fn matched_runs<'a>(text: &'a str, key: &str) -> Vec<(&'a str, bool)> {
    matched_runs_parts(text, &key_parts(key))
}

/// Bounded, control-free row text used by both listers.
fn menu_row_text(row: &Choice) -> String {
    clean_limited(row.shown(), MAX_CHOICE_LABEL)
}

fn hash_bounded<H: std::hash::Hasher>(h: &mut H, text: &str) {
    use std::hash::Hash;
    let (raw, truncated) = crate::raw_prefix(text, MAX_CHOICE_LABEL);
    raw.hash(h);
    truncated.hash(h);
    text.len().hash(h);
}

/// Wraps `text` at spaces, at most `max` lines; the first line uses `first_width`, the
/// rest `width`. True when text was left over.
fn wrap_lines(
    r: &mut Renderer,
    text: &str,
    first_width: i32,
    width: i32,
    max: usize,
) -> (Vec<String>, bool) {
    let mut lines = vec![];
    let mut rest = text.trim();
    while !rest.is_empty() && lines.len() < max {
        let limit = if lines.is_empty() { first_width } else { width };
        let mut end = 0;
        for (i, c) in rest.char_indices().chain([(rest.len(), ' ')]) {
            if c == ' ' {
                if end > 0 && r.measure(&rest[..i], true) > limit {
                    break;
                }
                end = i;
            }
        }
        if end == 0 {
            end = rest.len()
        }
        lines.push(rest[..end].to_string());
        rest = rest[end..].trim_start();
    }
    (lines, !rest.is_empty())
}

/// The ink roles of the theme preview's mini editor sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SampleInk {
    Ink,
    Comment,
    Keyword,
    Preproc,
    Str,
    Int,
    Pop,
}

/// The preview sample: nine short code lines, each a row of (text, ink) spans.
pub(super) const SAMPLE_LINES: &[&[(&str, SampleInk)]] = &[
    &[("// theme preview", SampleInk::Comment)],
    &[
        ("#include", SampleInk::Preproc),
        (" <stdio.h>", SampleInk::Ink),
    ],
    &[
        ("fn ", SampleInk::Keyword),
        ("main", SampleInk::Pop),
        ("() -> i32 {", SampleInk::Ink),
    ],
    &[
        ("    ", SampleInk::Ink),
        ("let", SampleInk::Keyword),
        (" s = ", SampleInk::Ink),
        ("\"5ed\"", SampleInk::Str),
        (";", SampleInk::Ink),
    ],
    &[
        ("    ", SampleInk::Ink),
        ("let", SampleInk::Keyword),
        (" n = ", SampleInk::Ink),
        ("42", SampleInk::Int),
        (";", SampleInk::Ink),
    ],
    &[
        ("    ", SampleInk::Ink),
        ("if", SampleInk::Keyword),
        (" n > ", SampleInk::Ink),
        ("0", SampleInk::Int),
        (" {", SampleInk::Ink),
    ],
    &[
        ("        ", SampleInk::Ink),
        ("print", SampleInk::Pop),
        ("(s);", SampleInk::Ink),
    ],
    &[("    }", SampleInk::Ink)],
    &[("}", SampleInk::Ink)],
];

/// The sample line drawn as the current line.
const SAMPLE_CURRENT_LINE: usize = 4;

/// A sample token's colour from `palette`.
pub(super) fn sample_color(palette: &Palette, ink: SampleInk) -> u32 {
    match ink {
        SampleInk::Ink => palette.ink,
        SampleInk::Comment => palette.comment,
        SampleInk::Keyword => palette.keyword,
        SampleInk::Preproc => palette.preproc,
        SampleInk::Str => palette.str_constant,
        SampleInk::Int => palette.int_constant,
        SampleInk::Pop => palette.pop,
    }
}

/// A solid border colour for the preview: the theme's margin colour when it is
/// opaque, else a tint of its ink over its raised surface.
fn preview_border(palette: &Palette) -> u32 {
    if palette.margin >> 24 == 0xff {
        palette.margin
    } else {
        chrome::mix(palette.card, palette.ink, 0.15)
    }
}

/// The six key roles of the preview's swatch strip, dark to light; it doubles
/// as the selected theme's swatch strip.
pub(super) fn preview_swatches(palette: &Palette) -> [(&'static str, u32); 6] {
    [
        ("ground", palette.back),
        ("raised", palette.card),
        ("border", preview_border(palette)),
        ("muted", palette.comment),
        ("mid", palette.ink2),
        ("ink", palette.ink),
    ]
}

/// `#rrggbb` for a theme colour (alpha dropped).
pub(super) fn hex(color: u32) -> String {
    format!("#{:06x}", color & 0x00ff_ffff)
}

/// A theme entry name (`theme-navy`) as shown in the preview (`navy`).
pub(super) fn display_theme_name(name: &str) -> &str {
    name.strip_prefix("theme-").unwrap_or(name)
}

/// The text drawn after a row's name: other listers show their status inline,
/// while the command lister keeps the selected description in its own line.
pub(super) fn row_detail(row: &Choice, help: bool) -> &str {
    if help { "" } else { &row.status }
}

/// A row's right-hand badge: the current flag for themes, otherwise its chord.
pub(super) fn row_badge(row: &Choice) -> &str {
    if row.current { "CURRENT" } else { &row.key }
}

/// The command lister's description line: (description, command id).
pub(super) fn description_line(row: &Choice) -> (&str, &str) {
    (&row.status, &row.text)
}

/// A crisp rasterised dot `d` pixels across (odd sizes) centred on `(cx, cy)`.
fn dot(r: &mut Renderer, cx: i32, cy: i32, d: i32, color: u32) {
    let half = d / 2;
    let lim = (d as f32 / 2.).powi(2) - 0.5;
    for dy in -half..=half {
        let mut max_dx = 0;
        for dx in 1..=half {
            let v = (dx * dx + dy * dy) as f32;
            if v <= lim {
                max_dx = dx;
            } else {
                break;
            }
        }
        r.rect(Rect::new(cx - max_dx, cy + dy, 2 * max_dx + 1, 1), color);
    }
}

/// The dotted map grid is decorative: a deterministic wave pattern, lit away from the edges.
const MAP_COLS: i32 = 22;
const MAP_ROWS: i32 = 34;

fn map_lit(col: i32, row: i32) -> bool {
    let c = col as f32;
    let r = row as f32;
    let v = (c * 0.72 + 1.3).sin() + (r * 0.46 + 0.4).cos() + ((c + r) * 0.31).sin();
    v > 0.62 && col > 2 && col < MAP_COLS - 3 && row > 2 && row < MAP_ROWS - 3
}

/// The lister families of the segmented pill: the four listers get the pill row, the
/// rest a single title pill.
const FAMILIES: [&str; 4] = ["Files", "Commands", "Buffers", "Themes"];

fn lister_family(q: &Query, title: &str) -> Option<&'static str> {
    if let Some(name) = FAMILIES
        .iter()
        .find(|f| (**f).eq_ignore_ascii_case(title))
        .copied()
    {
        return Some(name);
    }
    match q {
        Query::Open(_) => Some("Files"),
        Query::Command(cq) => match command::lister(cq.cmd) {
            Some(command::Lister::Command | command::Lister::ProjectCommand) => Some("Commands"),
            Some(command::Lister::Buffers(_)) => Some("Buffers"),
            Some(command::Lister::Themes) => Some("Themes"),
            _ => None,
        },
        _ => None,
    }
}

/// Outer margin of the framed deck lister card inside its pane slot.
pub(super) const DECK_MARGIN: i32 = 10;
/// Height of the card's fold flap band (inside the 1 px border).
pub(super) const FLAP_H: i32 = 46;

/// The framed lister card and its fold flap inside the lister's region.
/// Drawing and the flap hit test share this, so the toggle band cannot drift.
pub(super) struct DeckGeometry {
    pub card: Rect,
    pub flap: Rect,
}

/// Geometry of the deck lister card for `region` and the UI line height.
/// Unfolded the card fills the slot above the caption; folded it collapses to
/// the 46 px flap band plus its 1 px border on each side.
pub(super) fn deck_geometry(region: Rect, ui_h: i32, folded: bool) -> Option<DeckGeometry> {
    if region.w < 40 || region.h < 80 {
        return None;
    }
    let caption_h = ui_h + 12;
    let full = (region.h - DECK_MARGIN - caption_h).max(0);
    let h = if folded { FLAP_H + 2 } else { full };
    if h > full || (!folded && h < 120) || region.w - 2 * DECK_MARGIN < 120 {
        return None;
    }
    let x = region.x + DECK_MARGIN;
    let y = region.y + DECK_MARGIN;
    let card = Rect::new(x, y, region.w - 2 * DECK_MARGIN, h);
    let inner = Rect::new(card.x + 1, card.y + 1, card.w - 2, card.h - 2);
    let flap = Rect::new(inner.x, inner.y, inner.w, FLAP_H.min(inner.h));
    Some(DeckGeometry { card, flap })
}

/// Paints the card's flap band: gradient rows, fine vertical weave and the
/// dashed bottom line. Folded the band is the whole card, so its paint follows
/// the card's inner radius through the SDF shape; unfolded it is only the top
/// strip and keeps the square band it has always had.
fn draw_flap(
    r: &mut Renderer,
    screen: Rect,
    inner: Rect,
    flap: Rect,
    palette: &Palette,
    rounded: bool,
) {
    let ink = palette.ink;
    let flap_top = chrome::mix(palette.card, ink, 0.04);
    let flap_bottom = chrome::mix(palette.card, palette.back, 0.12);
    let radius = (metrics::CARD_RADIUS - 1).max(0);
    let paint = |r: &mut Renderer, clip: Rect, color: u32| {
        r.clip = intersect(clip, screen);
        if rounded {
            chrome::round_rect(r, inner, radius, color);
        } else {
            r.rect(clip, color);
        }
    };
    for y in 0..flap.h {
        let t = if flap.h > 1 {
            y as f32 / (flap.h - 1) as f32
        } else {
            0.
        };
        paint(
            r,
            Rect::new(flap.x, flap.y + y, flap.w, 1),
            chrome::mix(flap_top, flap_bottom, t),
        );
    }
    let mut sx = flap.x + 1;
    while sx < rect_right(flap) {
        paint(
            r,
            Rect::new(sx, flap.y, 2.min(rect_right(flap) - sx), flap.h),
            chrome::alpha(ink, 0.035),
        );
        sx += 6;
    }
    let dash_y = rect_bottom(flap) - 1;
    let mut dx = flap.x;
    while dx < rect_right(flap) {
        let w = 4.min(rect_right(flap) - dx);
        paint(r, Rect::new(dx, dash_y, w, 1), chrome::alpha(ink, 0.16));
        dx += 8;
    }
}

/// The caption centred under the deck card.
fn deck_caption(
    r: &mut Renderer,
    region: Rect,
    top: i32,
    caption_h: i32,
    ui_h: i32,
    text: &str,
    color: u32,
) {
    let cw = r.measure(text, true);
    let cx = region.x + (region.w - cw) / 2;
    r.text(cx, top + (caption_h - ui_h) / 2, text, color, true);
}

impl Editor {
    /// Region the framed lister is drawn in: the active pane minus its last
    /// column and row, as draw_menus clips it.
    fn lister_region(&self) -> Option<Rect> {
        let area = self.panes[self.active].rect?;
        let region = Rect::new(area.x, area.y, area.w - 1, area.h - 1);
        (region.w >= 8 && region.h >= 8).then_some(region)
    }
    /// Left click on the framed lister: a click on the fold flap toggles the
    /// card between folded and unfolded and is consumed; any other click keeps
    /// the lister's old behaviour (the query owns the pane).
    pub(super) fn lister_flap_click(&mut self, x: i32, y: i32, ui_h: i32) -> bool {
        if !self.chrome_style().is_framed() {
            return false;
        }
        let Some(q) = self.query.as_ref() else {
            return false;
        };
        if !q.is_lister() {
            return false;
        }
        let Some(deck) = self
            .lister_region()
            .and_then(|region| deck_geometry(region, ui_h, self.lister_folded))
        else {
            return false;
        };
        if !chrome::point_in(deck.flap, x, y) {
            return false;
        }
        self.lister_folded = !self.lister_folded;
        true
    }
    pub(super) fn command_keycap(&self, cmd: Command) -> String {
        let map = self.key_map();
        let mut cache = self.command_keycaps.borrow_mut();
        if let Some(key) = cache.get(&(map, cmd)) {
            return key.clone();
        }
        let key = self
            .bindings
            .chords(map, cmd)
            .first()
            .map_or(String::new(), |&(key, mods)| chrome::keycap(key, mods));
        cache.insert((map, cmd), key.clone());
        key
    }
    fn menu_epoch(&self, q: &Query) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match q {
            Query::Open(o) => {
                "open".hash(&mut h);
                self.build.directory.hash(&mut h);
                o.total().hash(&mut h);
                for f in self.files.iter() {
                    f.id.hash(&mut h);
                    f.doc.path().hash(&mut h);
                    f.doc.buffer.is_dirty().hash(&mut h);
                }
            }
            Query::Command(cq) => {
                "command".hash(&mut h);
                cq.cmd.hash(&mut h);
                match command::lister(cq.cmd) {
                    Some(command::Lister::Command) => {
                        self.key_map().hash(&mut h);
                    }
                    Some(command::Lister::ProjectCommand) => {
                        self.build.project_revision.hash(&mut h);
                        for name in self.project_commands() {
                            hash_bounded(&mut h, name);
                        }
                    }
                    Some(command::Lister::Agent) => {
                        for agent in &self.agents.definitions {
                            hash_bounded(&mut h, &agent.name);
                        }
                    }
                    Some(command::Lister::Buffers(_)) => {
                        let pane = self.panes[self.active];
                        pane.file.hash(&mut h);
                        pane.previous.hash(&mut h);
                        for f in self.files.iter() {
                            f.id.hash(&mut h);
                            hash_bounded(&mut h, &f.label);
                            f.doc.buffer.is_dirty().hash(&mut h);
                            f.doc.path().and_then(Path::parent).hash(&mut h);
                        }
                    }
                    Some(command::Lister::Choices(command::ChoiceLister::Complete)) => {
                        self.completion_fingerprint().hash(&mut h);
                    }
                    Some(command::Lister::Choices(command::ChoiceLister::Jump)) => {
                        self.session.jump_list.hash(&mut h);
                        if let Some(slot) = self.session.jump_list
                            && let Some(f) = self.files.get(slot)
                        {
                            f.list.hits.len().hash(&mut h);
                            f.list.generation.hash(&mut h);
                            f.doc.buffer.revision().hash(&mut h);
                        }
                    }
                    Some(command::Lister::Choices(command::ChoiceLister::Snippet)) => {}
                    Some(command::Lister::Themes) => {
                        self.themes.entries.len().hash(&mut h);
                        self.themes.current.hash(&mut h);
                        self.themes.revision.hash(&mut h);
                        for name in self.themes.entries.keys() {
                            name.hash(&mut h);
                        }
                    }
                    Some(command::Lister::Open(_)) | None => {}
                }
            }
            _ => {}
        }
        h.finish()
    }
    /// The lister menu for `q`, cached across frames and rebuilt only when the
    /// query's own state or the rows it depends on change.
    pub(super) fn cached_menu(&self, q: &Query) -> Option<std::cell::Ref<'_, Menu>> {
        let kind = menu_kind(q)?;
        let input = q.text();
        let total = q.total(self);
        let epoch = self.menu_epoch(q);
        let hit = match self.menu_cache.try_borrow() {
            Ok(cache) => cache.as_ref().is_some_and(|c| {
                c.kind == kind && c.input == input && c.total == total && c.epoch == epoch
            }),
            Err(_) => return None,
        };
        if !hit {
            let menu = self.menu(q)?;
            let Ok(mut cache) = self.menu_cache.try_borrow_mut() else {
                return None;
            };
            *cache = Some(MenuCache {
                kind,
                input: input.to_owned(),
                total,
                epoch,
                menu,
            });
        }
        let cache = self.menu_cache.try_borrow().ok()?;
        if cache.is_none() {
            return None;
        }
        Some(std::cell::Ref::map(cache, |c| {
            c.as_ref().map_or(&*EMPTY_MENU, |c| &c.menu)
        }))
    }
    pub(super) fn theme_choices_len(&self, filter: &str) -> usize {
        self.themes.choices(filter).count()
    }
    /// The lister for a query, or None when the query is a query bar. Every
    /// row comes from the query's single `choices` provider.
    pub(super) fn menu(&self, q: &Query) -> Option<Menu> {
        if !q.is_lister() {
            return None;
        }
        let rows = q.choices(self);
        let (title, help, swatches, filter) = match q {
            Query::Open(o) => (o.title(), false, false, Some(o.filter_key().to_owned())),
            Query::Command(cq) => match command::lister(cq.cmd)? {
                command::Lister::Command => ("Command", true, false, None),
                command::Lister::ProjectCommand => ("Command", false, false, None),
                command::Lister::Agent => ("Agent", false, false, None),
                command::Lister::Buffers(kind) => (
                    match kind {
                        command::BufferLister::Kill => "Kill",
                        command::BufferLister::Switch => "Switch",
                    },
                    false,
                    false,
                    None,
                ),
                command::Lister::Choices(kind) => (
                    match kind {
                        command::ChoiceLister::Snippet => "Snippet",
                        command::ChoiceLister::Complete => "Complete",
                        command::ChoiceLister::Jump => "Jump",
                    },
                    false,
                    false,
                    None,
                ),
                command::Lister::Themes => ("Appearance", false, true, None),
                command::Lister::Open(_) => return None,
            },
            _ => return None,
        };
        Some(Menu {
            title,
            rows,
            total: q.total(self),
            help,
            swatches,
            filter,
        })
    }
    /// The prompt text of a query bar and the text after it.
    pub(super) fn query_text(&self, q: &Query) -> (String, String) {
        if let Some(msg) = self.clipboard_bar(q) {
            return (msg, String::new());
        }
        match q {
            Query::ProjectApproval { .. } => match &self.build.project {
                Some(project) => (
                    format!(
                        "Allow shell commands this session? {}",
                        clean_limited(
                            &project.root.join("project.5ed").display().to_string(),
                            2048
                        )
                    ),
                    "  Y / N".into(),
                ),
                None => (
                    format!(
                        "{}: ",
                        command::prompt_label(ProjectFkeyCommand, self.build.shell_out.is_some())
                    ),
                    String::new(),
                ),
            },
            Query::Open(o) => {
                if let Some(name) = o.folder_query() {
                    return (
                        format!("Create the folder {}?", clean_limited(name, 1024)),
                        "  Y confirm   N cancel".into(),
                    );
                }
                let label = command::prompt_label(o.cmd(), self.build.shell_out.is_some());
                (format!("{label}: "), o.text().to_owned())
            }
            Query::Confirm { target, action } => {
                let file = &self.files[*target];
                let name = file
                    .doc
                    .path()
                    .map_or_else(|| file.label.clone(), |p| p.display().to_string());
                let name = clean_limited(&name, 2048);
                let action = match action {
                    command::CloseConfirm::Delete => "Delete file and discard edits to",
                    command::CloseConfirm::Discard => "Discard changes to",
                };
                (format!("{action} {name}?"), "  Y confirm   N cancel".into())
            }
            Query::Replace(state) => {
                let needle = clean_limited(&String::from_utf8_lossy(&state.query), 2048);
                if let Some(text) = &state.replacement {
                    let text = clean_limited(text, 2048);
                    (
                        format!("Replace {needle} → {text}?"),
                        "  Y replace   N skip   Esc stop".into(),
                    )
                } else if needle.is_empty() {
                    ("Replace: ".into(), clean_limited(&state.input, 2048))
                } else {
                    (
                        format!("Replace {needle} with: "),
                        clean_limited(&state.input, 2048),
                    )
                }
            }
            Query::Command(cq) => {
                let label = command::prompt_label(cq.cmd, self.build.shell_out.is_some());
                (format!("{label}: "), cq.input.clone())
            }
            Query::MultiPaste(_) | Query::CollectClips => (String::new(), String::new()),
        }
    }

    /// Draws the open query, if any, over the active panel.
    pub(super) fn draw_menus(&self, r: &mut Renderer, palette: &Palette) {
        let Some(q) = &self.query else { return };
        let screen = r.clip;
        let Some(region) = self.lister_region() else {
            return;
        };
        r.clip = region;
        if let Some(menu) = self.cached_menu(q) {
            if self.chrome_style().is_framed() {
                self.draw_deck_lister(r, region, q, &menu, palette)
            } else {
                self.draw_plain_lister(r, region, q, &menu, palette)
            }
        } else {
            let pane = &self.panes[self.active];
            let top = (region.y + pane.inset() - 7).max(region.y);
            self.draw_query_bar(r, Rect::new(region.x, top, region.w, region.h), q, palette);
        }
        r.clip = screen;
    }

    /// How far a query bar pushes the active panel's text down.
    pub(super) fn query_bar_height(&self, r: &Renderer) -> i32 {
        match &self.query {
            Some(q) if !q.is_lister() => {
                r.ui_height()
                    + self.style(
                        "bar_padding",
                        metrics::BAR_PADDING_DEFAULT,
                        metrics::TEXT_INSET_MAX,
                    ) as i32
            }
            _ => 0,
        }
    }

    fn draw_query_bar(&self, r: &mut Renderer, region: Rect, q: &Query, palette: &Palette) {
        let inset = self.style(
            "bar_text_inset",
            metrics::BAR_TEXT_INSET_DEFAULT,
            metrics::TEXT_INSET_MAX,
        ) as i32;
        let padding = self.style(
            "bar_padding",
            metrics::BAR_PADDING_DEFAULT,
            metrics::TEXT_INSET_MAX,
        ) as i32;
        let h = (r.ui_height() + padding).min(region.h);
        let bar = Rect::new(region.x, region.y, region.w, h);
        r.rect(bar, palette.bar);
        r.rect(Rect::new(bar.x, bar.y + h - 1, bar.w, 1), palette.margin);
        let (prompt, text) = self.query_text(q);
        let prompt = clean_limited(&prompt, 1024);
        let text = clean_limited(&text, 4096);
        let x = chrome::text_in_bar(r, bar, bar.x + inset, &prompt, palette.pop);
        chrome::text_in_bar(r, bar, x, &text, palette.ink);
        // Clipboard collection mode lists what it has gathered under the bar.
        if self.clipboard_bar(q).is_some() {
            let clips = self.collected_clips();
            let row = r.ui_height() + 8;
            let visible = ((region.h - h) / row).clamp(0, 12) as usize;
            let shown = &clips[clips.len().saturating_sub(visible)..];
            if !shown.is_empty() {
                let list = Rect::new(bar.x, bar.y + h, bar.w, shown.len() as i32 * row + 4);
                r.rect(list, palette.bar);
                for (i, clip) in shown.iter().enumerate() {
                    let line = Rect::new(list.x, list.y + 2 + i as i32 * row, list.w, row);
                    let clip = clean_limited(clip, 1024);
                    chrome::text_in_bar(r, line, line.x + inset, &clip, palette.ink);
                }
            }
        }
    }

    fn draw_deck_lister(
        &self,
        r: &mut Renderer,
        region: Rect,
        q: &Query,
        menu: &Menu,
        palette: &Palette,
    ) {
        let screen = r.clip;
        let ui_h = r.ui_height();
        let code_h = r.height;
        let line_h = code_h.max(ui_h);
        let ink = palette.ink;
        let ink2 = palette.ink2;
        let muted = palette.comment;
        let mint = palette.pop;
        let pink: u32 = 0xffff87c2;
        let hairline = chrome::alpha(ink, 0.075);
        let line = chrome::alpha(ink, 0.15);
        let input = chrome::mix(palette.back, palette.panel, 0.35);

        r.rect(region, palette.back);
        let folded = self.lister_folded;
        let Some(DeckGeometry { card, flap }) = deck_geometry(region, ui_h, folded) else {
            return;
        };
        let caption_h = ui_h + 12;
        // The card: 1 px line-strong border, card fill, radius 20.
        chrome::boxed(r, card, metrics::CARD_RADIUS, line, palette.card);
        let inner = Rect::new(card.x + 1, card.y + 1, card.w - 2, card.h - 2);
        r.clip = intersect(inner, screen);

        // Fold flap: 46 px band with a vertical weave, a dashed bottom line and captions.
        let flap_h = flap.h;
        draw_flap(r, screen, inner, flap, palette, folded);
        r.clip = intersect(inner, screen);
        let cap_y = flap.y + (flap.h - ui_h) / 2;
        let left_cap = if folded {
            "folded · click to unfold"
        } else {
            "unfolded · escape to fold"
        }
        .to_uppercase();
        r.text(flap.x + 16, cap_y, &left_cap, muted, true);
        let sel = if menu.rows.is_empty() {
            0
        } else {
            q.selected() + 1
        };
        let right_cap = format!(
            "{} · {} of {}",
            menu.title.to_lowercase(),
            sel,
            menu.rows.len()
        )
        .to_uppercase();
        let rw = r.measure(&right_cap, true);
        let rx = rect_right(flap) - 16 - rw;
        if rx > flap.x + 16 + r.measure(&left_cap, true) + 12 {
            r.text(rx, cap_y, &right_cap, muted, true);
        }
        r.clip = intersect(inner, screen);

        // A folded card is only its flap band; the body and its caption text change.
        let caption = if folded {
            "Click the card to unfold it"
        } else {
            "Click the card to fold it"
        };
        if folded {
            r.clip = screen;
            deck_caption(
                r,
                region,
                rect_bottom(card),
                caption_h,
                ui_h,
                caption,
                muted,
            );
            r.clip = screen;
            return;
        }

        let body = Rect::new(
            inner.x,
            inner.y + flap_h,
            inner.w,
            (inner.h - flap_h).max(0),
        );
        let map_w = if inner.w >= 460 && body.h >= 80 {
            210
        } else {
            0
        };
        let left_w = body.w - map_w;
        if left_w < 80 || body.h < 40 {
            r.clip = screen;
            return;
        }

        // ---- left column ----
        let lx = body.x + 14;
        let lw = left_w - 28;
        let top = body.y + 14;
        let bottom = rect_bottom(body) - 10;
        let text_pad = self.style(
            "list_text_inset",
            metrics::LIST_TEXT_INSET_DEFAULT,
            metrics::TEXT_INSET_MAX,
        ) as i32;
        if lw > 60 && bottom > top {
            // Segmented pill row (four listers) or the single title pill.
            let item_h = (ui_h + 6).max(22);
            let seg_h = item_h + 8;
            let seg_bg = chrome::mix(palette.panel, palette.card, 0.65);
            let seg_on = chrome::mix(palette.card, ink, 0.075);
            if let Some(active) = lister_family(q, menu.title) {
                let widths: Vec<i32> = FAMILIES.iter().map(|f| r.measure(f, true) + 24).collect();
                let total_w: i32 = widths.iter().sum::<i32>() + 2 * (FAMILIES.len() as i32 - 1) + 8;
                let seg = Rect::new(lx, top, total_w, seg_h);
                chrome::round_rect(r, seg, seg_h / 2, seg_bg);
                let mut ix = seg.x + 4;
                for (label, w) in FAMILIES.iter().zip(widths.iter()) {
                    let item = Rect::new(ix, seg.y + 4, *w, item_h);
                    let on = label.eq_ignore_ascii_case(active);
                    if on {
                        chrome::round_rect(r, item, item_h / 2, seg_on);
                    }
                    let tw = r.measure(label, true);
                    let color = if on { ink } else { ink2 };
                    let tx = item.x + (item.w - tw) / 2;
                    let ty = item.y + (item.h - ui_h) / 2;
                    r.text(tx, ty, label, color, true);
                    ix += w + 2;
                }
            } else {
                let title = menu.title.to_uppercase();
                let tw = r.measure(&title, true);
                let w = tw + 28;
                let pill = Rect::new(lx, top, w, seg_h);
                chrome::boxed(r, pill, seg_h / 2, line, seg_bg);
                r.text(pill.x + 14, pill.y + (pill.h - ui_h) / 2, &title, ink, true);
            }

            // Query well: rounded input with a mint border and faint outer glow.
            let well_y = top + seg_h + 10;
            let well_h = 42.max(code_h + 24);
            let well = Rect::new(lx, well_y, lw, well_h);
            let glow = Rect::new(well.x - 3, well.y - 3, well.w + 6, well.h + 6);
            let halo = chrome::alpha(mint, 0.08);
            chrome::round_rect(r, glow, metrics::QUERY_WELL_RADIUS + 3, halo);
            let edge = chrome::alpha(mint, 0.45);
            chrome::boxed(r, well, metrics::QUERY_WELL_RADIUS, edge, input);
            // Magnifier glyph.
            let icon_x = well.x + 14;
            let unit = 2;
            let icon_y = well.y + (well.h - 7 * unit) / 2;
            let search = [
                " ###   ", "#   #  ", "#   #  ", "#   #  ", " ###   ", "    #  ", "     # ",
            ];
            for (i, row) in search.iter().enumerate() {
                for (j, ch) in row.chars().enumerate() {
                    if ch == '#' {
                        let px = icon_x + j as i32 * unit;
                        let py = icon_y + i as i32 * unit;
                        r.rect(Rect::new(px, py, unit, unit), mint);
                    }
                }
            }
            let text_x = icon_x + 7 * unit + 10;
            let mut text_right = rect_right(well) - 14;
            if let Some(total) = menu.total {
                let count = format!("{} / {total}", menu.rows.len());
                let cw = r.measure(&count, true);
                let cx = rect_right(well) - 14 - cw;
                if cx > text_x + 80 {
                    r.text(cx, well.y + (well.h - ui_h) / 2, &count, muted, true);
                    text_right = cx - 10;
                }
            }
            let text_rect = Rect::new(text_x, well.y + 4, (text_right - text_x).max(0), well.h - 8);
            r.clip = intersect(text_rect, screen);
            let caret_w = (ui_h * 8 / 16).max(4);
            let mut tx = text_x;
            let ty = well.y + (well.h - code_h) / 2;
            let field = clean_limited(q.text(), 4096);
            let width = r.measure(&field, false) + caret_w;
            if width > text_rect.w {
                tx -= width - text_rect.w;
            }
            let end = r.text(tx, ty, &field, ink, false);
            r.rect(Rect::new(end + 1, ty, caret_w, code_h), mint);
            r.clip = intersect(inner, screen);

            // Rows below the well.
            let rows_top = well_y + well_h + metrics::LIST_PAD_MAX * 2;
            if rows_top >= bottom {
                r.clip = screen;
                return;
            }
            let row_h = 40;
            let mut rows_bottom = bottom;

            // Selected command description line at the bottom (commands lister only):
            // the description on the left and the command id on the right.
            if menu.help
                && let Some(row) = menu
                    .rows
                    .get(q.selected())
                    .filter(|row| !row.status.is_empty())
            {
                let (desc_text, cmd_id) = description_line(row);
                let id_w = if cmd_id.is_empty() {
                    0
                } else {
                    r.measure(cmd_id, false)
                };
                let gap = if id_w > 0 { 12 } else { 0 };
                let share = id_w > 0 && id_w + gap + 80 <= lw;
                let reserve = if share { id_w + gap } else { 0 };
                let avail = bottom - rows_top;
                let max_lines =
                    ((avail - row_h * 2 - 26).max(0) / ui_h.max(1)).clamp(1, 3) as usize;
                if avail > row_h * 2 + ui_h + 26 {
                    let (lines, more) =
                        wrap_lines(r, desc_text, lw - 8 - reserve, lw - 8, max_lines);
                    let id_line = id_w > 0 && !share;
                    let total = lines.len() + usize::from(id_line);
                    let h = 12 + total as i32 * line_h + 4;
                    let desc = Rect::new(lx, bottom - h, lw, h);
                    r.rect(Rect::new(desc.x, desc.y, desc.w, 1), hairline);
                    r.clip = intersect(desc, screen);
                    let nx = lx + 4;
                    let mut ly = desc.y + 12;
                    let id_x = rect_right(desc) - id_w;
                    let id_y = |y: i32| y + (line_h - code_h) / 2;
                    if share {
                        r.text(id_x, id_y(ly), cmd_id, muted, false);
                    }
                    for (i, l) in lines.iter().enumerate() {
                        let text = if more && i + 1 == lines.len() {
                            format!("{l}...")
                        } else {
                            l.clone()
                        };
                        let w = if i == 0 && share {
                            lw - 8 - reserve
                        } else {
                            lw - 8
                        };
                        r.clip = intersect(Rect::new(nx, ly, w, line_h), intersect(desc, screen));
                        r.text(nx, ly + (line_h - ui_h) / 2, &text, ink2, true);
                        ly += line_h;
                    }
                    if id_line {
                        r.clip = intersect(desc, screen);
                        r.text(id_x, id_y(ly), cmd_id, muted, false);
                    }
                    r.clip = intersect(inner, screen);
                    rows_bottom = desc.y - 8;
                }
            }

            let rows = Rect::new(lx, rows_top, lw, (rows_bottom - rows_top).max(0));
            if rows.h > 0 && rows.w > 0 {
                r.clip = intersect(rows, screen);
                let visible = (rows.h / row_h).max(1) as usize;
                let start = (q.selected() + 1).saturating_sub(visible);
                let count = menu.rows.len() as i32;
                let mut row_w = rows.w;
                if count * row_h > rows.h && rows.h > 24 {
                    let length = (rows.h * rows.h / (count * row_h)).max(20);
                    let scroll = start as i32 * row_h;
                    let top_y =
                        rows.y + (rows.h - length) * scroll / (count * row_h - rows.h).max(1);
                    let thumb = Rect::new(rect_right(rows) - 3, top_y, 3, length);
                    chrome::round_rect(r, thumb, 1, palette.hover);
                    row_w -= 6;
                }
                let indent = text_pad.max(metrics::LIST_ROW_INDENT - 4);
                let pin_dim = chrome::mix(muted, palette.back, 0.35);
                let key =
                    clean_limited(menu.filter.as_deref().unwrap_or(q.text()), MAX_CHOICE_LABEL);
                let parts = key_parts(&key);
                for (i, row) in menu.rows.iter().enumerate().skip(start) {
                    let y = rows.y + (i - start) as i32 * row_h;
                    if y >= rows.y + rows.h {
                        break;
                    }
                    let rect = Rect::new(rows.x, y, row_w, row_h);
                    let chosen = i == q.selected();
                    if chosen {
                        let radius = metrics::ROW_RADIUS;
                        let border = chrome::alpha(mint, 0.25);
                        chrome::boxed(r, rect, radius, border, palette.card);
                        let inside = Rect::new(rect.x + 1, rect.y + 1, rect.w - 2, rect.h - 2);
                        let tint = chrome::alpha(mint, 0.10);
                        chrome::round_rect(r, inside, (radius - 1).max(0), tint);
                    }
                    let cy = rect.y + row_h / 2;
                    let pin_x = rect.x + indent + 3;
                    if chosen {
                        dot(r, pin_x, cy, 15, chrome::alpha(mint, 0.12));
                        dot(r, pin_x, cy, 11, chrome::alpha(mint, 0.22));
                        dot(r, pin_x, cy, 7, mint);
                    } else {
                        dot(r, pin_x, cy, 7, pin_dim);
                    }
                    let mut name_x = rect.x + indent + 7 + 10;
                    if !row.swatches.is_empty() && rect_right(rect) - name_x > 130 {
                        let mut x = name_x;
                        for color in &row.swatches {
                            chrome::round_rect(r, Rect::new(x, cy - 5, 10, 10), 2, *color);
                            x += 12;
                        }
                        name_x = x + 8;
                    }
                    let mut right = rect.x + rect.w - indent;
                    let badge = clean_limited(row_badge(row), 256);
                    if !badge.is_empty() {
                        let (w, _) = chrome::tag_size(r, &badge, chrome::THIN);
                        if right - w > name_x + 80 {
                            right -= w;
                            let (frame, key_ink) = if menu.swatches {
                                (chrome::alpha(mint, 0.35), mint)
                            } else if chosen {
                                (chrome::alpha(mint, 0.45), mint)
                            } else {
                                (line, ink)
                            };
                            chrome::pill_keycap_box(
                                r,
                                rect,
                                right,
                                &badge,
                                frame,
                                chrome::mix(palette.card, palette.back, 0.5),
                                key_ink,
                            );
                            right -= 10;
                        }
                    }
                    r.clip = intersect(
                        Rect::new(rows.x, rect.y, (right - rows.x).max(0), rect.h),
                        intersect(rows, screen),
                    );
                    let base = if chosen { mint } else { ink };
                    let ty = rect.y + (row_h - code_h) / 2;
                    let mut tx = name_x;
                    let row_text = menu_row_text(row);
                    for (part, matched) in matched_runs_parts(&row_text, &parts) {
                        tx = r.text(tx, ty, part, if matched { mint } else { base }, false);
                    }
                    let detail = clean_limited(row_detail(row, menu.help), 1024);
                    if !detail.is_empty() && tx + 8 + 40 < right {
                        r.text(tx + 8, rect.y + (row_h - ui_h) / 2, &detail, muted, true);
                    }
                    r.clip = intersect(rows, screen);
                }
            }
            r.clip = intersect(inner, screen);
        }

        // ---- right column 210 px: preview for themes, dotted map otherwise ----
        if map_w > 0 {
            let col_x = body.x + body.w - map_w;
            r.rect(Rect::new(col_x, body.y, 1, body.h), hairline);
            let side = Rect::new(col_x + 10, body.y + 10, map_w - 20, body.h - 20);
            if menu.swatches {
                // Theme lister: the selected theme's live preview and swatch strip.
                if let Some(row) = menu.rows.get(q.selected())
                    && let Some(theme) = self.themes.palette_for(row.shown())
                {
                    r.clip = intersect(side, screen);
                    let name = clean_limited(row.shown(), 256);
                    draw_theme_preview(r, screen, side, palette, &theme, &name);
                }
            } else {
                let dmap = side;
                if dmap.w > 40 && dmap.h > 60 {
                    chrome::boxed(r, dmap, 14, hairline, input);
                    let dclip = Rect::new(dmap.x + 1, dmap.y + 1, dmap.w - 2, dmap.h - 2);
                    r.clip = intersect(dclip, screen);
                    let dim = chrome::alpha(ink, 0.22);
                    let lit = chrome::alpha(ink, 0.85);
                    'rows: for row in 0..MAP_ROWS {
                        for col in 0..MAP_COLS {
                            let x = dmap.x + 10 + col * 5;
                            let y = dmap.y + 10 + row * 5;
                            if y + 3 > rect_bottom(dmap) - 10 {
                                break 'rows;
                            }
                            if x + 3 > rect_right(dmap) - 10 {
                                break;
                            }
                            dot(
                                r,
                                x + 1,
                                y + 1,
                                3,
                                if map_lit(col, row) { lit } else { dim },
                            );
                        }
                    }
                    let pin = |r: &mut Renderer, fx: f32, fy: f32, color: u32| {
                        let cx = dmap.x + (dmap.w as f32 * fx).round() as i32;
                        let cy = dmap.y + (dmap.h as f32 * fy).round() as i32;
                        dot(r, cx, cy, 23, chrome::alpha(color, 0.06));
                        dot(r, cx, cy, 17, chrome::alpha(color, 0.11));
                        dot(r, cx, cy, 13, chrome::alpha(color, 0.20));
                        dot(r, cx, cy, 9, color);
                    };
                    pin(r, 0.34, 0.38, mint);
                    pin(r, 0.62, 0.66, pink);
                    let name = menu.rows.get(q.selected()).map_or_else(
                        || clean_limited(&menu.title.to_lowercase(), 256),
                        |row| clean_limited(row.shown(), 256),
                    );
                    let label_w = r.measure(&name, true) + 12;
                    let label_h = ui_h + 4;
                    let lx_label = (dmap.x as f32 + dmap.w as f32 * 0.30).round() as i32;
                    let ly_label = (dmap.y as f32 + dmap.h as f32 * 0.28).round() as i32;
                    let lx_label = lx_label
                        .clamp(dmap.x + 4, (rect_right(dmap) - label_w - 4).max(dmap.x + 4));
                    let ly_label = ly_label.clamp(
                        dmap.y + 4,
                        (rect_bottom(dmap) - label_h - 4).max(dmap.y + 4),
                    );
                    let label = Rect::new(lx_label, ly_label, label_w, label_h);
                    chrome::boxed(r, label, 8, chrome::alpha(mint, 0.30), palette.back);
                    r.clip = intersect(label, screen);
                    let ly = label.y + (label.h - ui_h) / 2;
                    r.text(label.x + 6, ly, &name, mint, true);
                    r.clip = screen;
                }
            }
        }

        // Caption centred under the card.
        deck_caption(
            r,
            region,
            rect_bottom(card),
            caption_h,
            ui_h,
            caption,
            muted,
        );
        r.clip = screen;
    }

    /// The lister for other themes: the query and typed text on one line, rows in the list colours.
    fn draw_plain_lister(
        &self,
        r: &mut Renderer,
        region: Rect,
        q: &Query,
        menu: &Menu,
        palette: &Palette,
    ) {
        let screen = r.clip;
        let code_h = r.height;
        let workspace = self.chrome_style().has_workspace();
        let extra = if workspace { 8 } else { 0 };
        r.rect(region, palette.back);
        let field = Rect::new(region.x, region.y, region.w, code_h + extra + 14);
        r.rect(field, palette.bar);
        let bottom = Rect::new(field.x, field.y + field.h - 1, field.w, 1);
        r.rect(bottom, palette.margin);
        let ty = field.y + (field.h - code_h) / 2;
        let title = format!("{}: ", clean_limited(menu.title, 256));
        let x = r.text(field.x + 8, ty, &title, palette.pop, false);
        let field_text = clean_limited(q.text(), 4096);
        let end = r.text(x, ty, &field_text, palette.ink, false);
        r.rect(Rect::new(end + 1, ty, 2, code_h), palette.accent);

        let list = Rect::new(region.x, field.y + field.h, region.w, region.h - field.h);
        if list.h <= 0 {
            return;
        }
        r.clip = intersect(list, screen);
        let block = code_h + 12 + extra;
        let visible = (list.h / block).max(1) as usize;
        let start = (q.selected() + 1).saturating_sub(visible);
        let border = self.style("list_border", 0, metrics::TEXT_INSET_MAX) as i32;
        let roundness = block * self.style("list_roundness", 0, 100) as i32 / 100;
        let text_pad = self.style("list_text_inset", 0, metrics::TEXT_INSET_MAX) as i32;
        let item = |slot| palette.list_item[slot];
        for (i, row) in menu.rows.iter().enumerate().skip(start) {
            let y = list.y + (i - start) as i32 * block;
            if y >= list.y + list.h {
                break;
            }
            let rect = Rect::new(list.x, y, list.w, block);
            let [outer, inner] = if i == q.selected() {
                palette.list_active
            } else {
                [item(0), item(1)]
            };
            r.rounded(rect, outer, roundness);
            let iw = rect.w - 2 * border;
            let ih = rect.h - 2 * border;
            let inside = Rect::new(rect.x + border, rect.y + border, iw, ih);
            r.rounded(inside, inner, (roundness - border).max(0));
            let mut x = inside.x + text_pad + 4;
            let ty = y + (block - code_h) / 2;
            for color in &row.swatches {
                r.rect(Rect::new(x, ty + (code_h - 12) / 2, 12, 12), *color);
                x += 14;
            }
            if !row.swatches.is_empty() {
                x += 8;
            }
            let row_text = menu_row_text(row);
            x = r.text(x, ty, &row_text, palette.ink, false);
            // Commands show their key here, as the help area of the deck is not drawn.
            let detail = if row.current {
                "current"
            } else if menu.help {
                row.key.as_str()
            } else {
                row.status.as_str()
            };
            let detail = clean_limited(detail, 1024);
            if !detail.is_empty() {
                r.text(x + r.cell, ty, &detail, palette.pop2, false);
            }
        }
        r.clip = screen;
    }
}

/// The theme lister's right column: a `PREVIEW · <name>` header, the mini
/// editor sample in the selected theme's colours and the six-role swatch strip
/// with hex values (the selection swatch strip).
fn draw_theme_preview(
    r: &mut Renderer,
    screen: Rect,
    pv: Rect,
    palette: &Palette,
    theme: &Palette,
    name: &str,
) {
    let ui_h = r.ui_height();
    let code_h = r.height;
    let muted = palette.comment;
    let ink = palette.ink;
    let hairline = chrome::alpha(ink, 0.075);
    let display = display_theme_name(name);

    // Header: PREVIEW · <name>.
    r.clip = intersect(pv, screen);
    let hy = pv.y;
    let end = r.text(pv.x, hy, "PREVIEW", muted, true);
    let sep = r.text(end, hy, " · ", muted, true);
    r.text(sep, hy, display, ink, true);

    // Swatch strip at the bottom: two columns of three key roles each.
    let gap = 6;
    let chip_w = (pv.w - gap) / 2;
    let chip_h = ui_h + code_h + 8;
    let strip_h = 3 * chip_h + 2 * gap;
    let frame_top = pv.y + ui_h + 8;
    let strip_y = rect_bottom(pv) - strip_h;
    let frame_bottom = strip_y - 10;
    if chip_w < 56 || frame_bottom - frame_top < 60 {
        r.clip = screen;
        return;
    }
    draw_theme_preview_frame(
        r,
        screen,
        Rect::new(pv.x, frame_top, pv.w, frame_bottom - frame_top),
        theme,
        display,
    );

    r.clip = intersect(pv, screen);
    for (i, (role, color)) in preview_swatches(theme).iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let cx = pv.x + col * (chip_w + gap);
        let cy = strip_y + row * (chip_h + gap);
        let chip = Rect::new(cx, cy, chip_w, chip_h);
        let fill = chrome::mix(palette.card, palette.back, 0.4);
        chrome::boxed(r, chip, 8, hairline, fill);
        let sw = Rect::new(chip.x + 6, chip.y + (chip.h - 16) / 2, 16, 16);
        chrome::boxed(r, sw, 4, chrome::alpha(ink, 0.14), *color);
        let tx = sw.x + sw.w + 6;
        let ty = chip.y + (chip.h - (ui_h + code_h)) / 2;
        r.text(tx, ty, role, muted, true);
        r.text(tx, ty + ui_h, &hex(*color), ink, false);
    }
    r.clip = screen;
}

/// The mini editor inside the theme preview: a raised tab strip, the sample
/// code lines in `theme`'s palette with a lit current line and block cursor,
/// and a status line with `Ln, Col` and the theme name.
fn draw_theme_preview_frame(
    r: &mut Renderer,
    screen: Rect,
    frame: Rect,
    theme: &Palette,
    name: &str,
) {
    let ui_h = r.ui_height();
    let code_h = r.height;
    let border = preview_border(theme);
    chrome::boxed(r, frame, 12, border, theme.back);
    let inner = Rect::new(frame.x + 1, frame.y + 1, frame.w - 2, frame.h - 2);
    if inner.w < 40 || inner.h < 50 {
        return;
    }
    let tab_h = (ui_h + 10).max(code_h + 10);
    let status_h = (code_h + 8).max(ui_h + 4);
    let line_h = code_h + 4;
    let body_h = inner.h - tab_h - status_h;
    if body_h < line_h + 4 {
        return;
    }
    let clip = r.clip;

    // Tab strip in the theme's raised colour, rounded on the top corners.
    r.clip = intersect(Rect::new(inner.x, inner.y, inner.w, tab_h), screen);
    let tab_card = Rect::new(inner.x, inner.y, inner.w, tab_h + 12);
    chrome::round_rect(r, tab_card, 11, theme.card);
    r.clip = clip;
    r.rect(Rect::new(inner.x, inner.y + tab_h - 1, inner.w, 1), border);
    let tab_y = inner.y + (tab_h - code_h) / 2;
    let tab_dot = Rect::new(inner.x + 8, inner.y + (tab_h - 4) / 2, 4, 4);
    chrome::round_rect(r, tab_dot, 2, theme.pop);
    r.clip = intersect(Rect::new(inner.x, inner.y, inner.w, tab_h), screen);
    r.text(inner.x + 17, tab_y, "src/theme.rs", theme.ink2, false);
    r.clip = clip;

    // Sample code lines.
    let code = Rect::new(inner.x, inner.y + tab_h, inner.w, body_h);
    r.clip = intersect(code, screen);
    let gutter_w = r.cell * 2 + 4;
    let text_x = inner.x + 6 + gutter_w;
    let rows = ((body_h - 6) / line_h).clamp(0, SAMPLE_LINES.len() as i32) as usize;
    for (i, spans) in SAMPLE_LINES.iter().take(rows).enumerate() {
        let y = code.y + 4 + i as i32 * line_h;
        let current = i == SAMPLE_CURRENT_LINE;
        if current {
            let line = Rect::new(inner.x, y - 2, inner.w, line_h);
            r.rect(line, theme.cursor_line);
        }
        let number = (i + 1).to_string();
        let nw = r.measure(&number, false);
        let color = if current { theme.ink } else { theme.dim };
        let nx = inner.x + 4 + gutter_w - nw;
        r.text(nx, y, &number, color, false);
        let mut x = text_x;
        for (text, ink) in *spans {
            x = r.text(x, y, text, sample_color(theme, *ink), false);
        }
        if current && x + r.cell + 2 < rect_right(inner) {
            r.rect(Rect::new(x + 1, y, r.cell.max(5), code_h), theme.ink);
        }
    }
    r.clip = clip;

    // Mini status line in the theme's raised colour.
    let status = Rect::new(inner.x, rect_bottom(inner) - status_h, inner.w, status_h);
    r.clip = intersect(status, screen);
    let status_card = Rect::new(status.x, status.y, status.w, status.h + 12);
    chrome::round_rect(r, status_card, 11, theme.card);
    r.rect(Rect::new(status.x, status.y, status.w, 1), border);
    let ty = status.y + (status.h - code_h) / 2;
    let col: usize = SAMPLE_LINES[SAMPLE_CURRENT_LINE]
        .iter()
        .map(|(text, _)| text.chars().count())
        .sum::<usize>()
        + 1;
    let left = format!("Ln {}, Col {col}", SAMPLE_CURRENT_LINE + 1);
    r.text(status.x + 8, ty, &left, theme.ink2, false);
    let nw = r.measure(name, false);
    let nx = rect_right(status) - 8 - nw;
    if nx > status.x + 8 + r.measure(&left, false) + 8 {
        r.text(nx, ty, name, theme.pop, false);
    }
    r.clip = clip;
}

fn rect_right(rect: Rect) -> i32 {
    rect.x + rect.w
}

fn rect_bottom(rect: Rect) -> i32 {
    rect.y + rect.h
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with_bindings() -> Editor {
        let cfg = Config::parse(include_str!("../../../ship_files/bindings.5ed")).unwrap();
        let (bindings, errors) = Bindings::load(&cfg);
        assert!(errors.is_empty());
        Editor::new(&Config::default(), bindings, Config::default(), "")
    }

    #[test]
    fn cached_menu_reuses_rows_and_follows_input_changes() {
        let mut e = editor_with_bindings();
        e.run(CommandLister).unwrap();
        let q = e.query.as_ref().unwrap();
        assert!(q.is_lister());
        let count = match q {
            Query::Command(cq) => cq.choices_len(&e),
            _ => panic!("command lister"),
        };
        let all = match q {
            Query::Command(cq) => cq.choices(&e).len(),
            _ => panic!("command lister"),
        };
        assert_eq!(count, all);
        let first = e.cached_menu(q).unwrap();
        assert_eq!(first.rows.len(), count);
        let ptr = &*first as *const Menu;
        let second = e.cached_menu(e.query.as_ref().unwrap()).unwrap();
        assert!(std::ptr::eq(ptr, &*second));
        assert!(std::ptr::eq(&*first, &*second));
        drop(first);
        drop(second);
        e.input("X", 0, Some("kill"));
        let q = e.query.as_ref().unwrap();
        let filtered = e.cached_menu(q).unwrap();
        let filtered_count = match q {
            Query::Command(cq) => cq.choices_len(&e),
            _ => panic!("command lister"),
        };
        assert_eq!(filtered.rows.len(), filtered_count);
        assert!(filtered.rows.len() < count);
        assert!(filtered.rows.iter().all(|r| r.text.contains("kill")));
        drop(filtered);
        let _ = e.command_keycap(KillBuffer);
        assert_eq!(e.command_keycap(KillBuffer), "CTRL SHIFT K");
    }

    #[test]
    fn menu_exists_exactly_when_query_is_a_lister() {
        let mut e = editor_with_bindings();
        e.run(Search).unwrap();
        let q = e.query.as_ref().unwrap();
        assert!(!q.is_lister() && e.menu(q).is_none());
        e.input("Escape", 0, None);
        e.run(CommandLister).unwrap();
        let q = e.query.as_ref().unwrap();
        assert!(q.is_lister() && e.menu(q).is_some());
    }

    #[test]
    fn matched_runs_handles_unicode_case_folding_without_panicking() {
        for (text, key) in [
            ("ordinary text", "text"),
            ("İstanbul office", "istanbul"),
            ("Kelvin \u{212A} sign", "k"),
            ("Straße", "STRASSE"),
            ("файл имя", "имя"),
            ("", "x"),
            ("abc", ""),
            ("ééé", "ÉÉ"),
        ] {
            let runs = matched_runs(text, key);
            for (part, _) in &runs {
                assert!(text.contains(part));
            }
        }
        assert_eq!(
            matched_runs("Hello world", "wor"),
            vec![("Hello ", false), ("wor", true), ("ld", false)]
        );
    }

    #[test]
    fn cached_menu_is_none_for_a_query_bar() {
        let mut e = editor_with_bindings();
        e.run(Search).unwrap();
        let q = e.query.as_ref().unwrap();
        assert!(e.cached_menu(q).is_none());
    }

    #[test]
    fn long_config_names_are_bounded_in_listers_but_kept_for_opening() {
        let name = "x".repeat(4 * 1024 * 1024);
        let expected = name.len();
        let cfg = Config::parse(&format!(r#"agents={{.{name}={{.command="/bin/sh"}}}};"#)).unwrap();
        let mut e = Editor::new(&cfg, Bindings::default(), Config::default(), "");
        assert_eq!(e.agents.definitions.len(), 1);
        assert_eq!(e.agents.definitions[0].name.len(), expected);
        e.ask(AgentOpen);
        let q = e.query.as_ref().unwrap();
        let started = std::time::Instant::now();
        let choices = match q {
            Query::Command(cq) => {
                let len = cq.choices_len(&e);
                let rows = cq.choices(&e);
                assert_eq!(len, rows.len());
                rows
            }
            _ => panic!("agent lister"),
        };
        let menu = e.cached_menu(q).expect("agent lister menu");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "long agent name lister build took {:?}",
            started.elapsed()
        );
        assert_eq!(choices.len(), 1);
        assert_eq!(menu.rows.len(), 1);
        let row = &menu.rows[0];
        assert!(row.shown().len() <= MAX_CHOICE_LABEL + 3);
        assert!(!row.shown().chars().any(char::is_control));
        assert!(matches!(row.action, ChoiceAction::Agent(0)));
        drop(menu);

        let dir = tempfile::tempdir().unwrap();
        let project_name = "y".repeat(1 << 20);
        let project_len = project_name.len();
        let mut source = String::new();
        source.push_str("version(2);\nproject_name = \"p\";\n");
        source.push_str("patterns = { \"*.none\" };\n");
        source.push_str("load_paths = { .linux = { { .path = \".\", .relative = true } } };\n");
        source.push_str(&format!(
            "commands = {{ .{project_name} = {{ .linux = \"true\", .out = \"*out*\" }} }};\n"
        ));
        std::fs::write(dir.path().join("project.5ed"), source).unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        e.load_project(dir.path()).unwrap();
        e.ask(ProjectCommandLister);
        let q = e.query.as_ref().unwrap();
        let started = std::time::Instant::now();
        let choices = match q {
            Query::Command(cq) => {
                let len = cq.choices_len(&e);
                let rows = cq.choices(&e);
                assert_eq!(len, rows.len());
                rows
            }
            _ => panic!("project command lister"),
        };
        let menu = e.cached_menu(q).expect("project command lister menu");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "long project name lister build took {:?}",
            started.elapsed()
        );
        assert_eq!(choices.len(), 1);
        assert_eq!(menu.rows.len(), 1);
        let row = &menu.rows[0];
        assert_eq!(row.text.len(), project_len, "full name kept for opening");
        assert!(row.shown().len() <= MAX_CHOICE_LABEL + 3);
        assert!(!row.shown().chars().any(char::is_control));
        assert!(matches!(row.action, ChoiceAction::Project));
    }

    #[test]
    fn match_runs_bound_work_on_huge_row_text() {
        let text = "x".repeat(4 * 1024 * 1024);
        let parts = vec!["x".to_string()];
        let started = std::time::Instant::now();
        let runs = matched_runs_parts(&text, &parts);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "matching huge text took {:?}",
            started.elapsed()
        );
        let total: usize = runs.iter().map(|(part, _)| part.len()).sum();
        assert!(total <= MAX_MATCH_BYTES);
        assert!(runs.iter().any(|(_, matched)| *matched));
        assert!(runs.iter().all(|(part, _)| part.len() <= MAX_MATCH_BYTES));
    }
}
