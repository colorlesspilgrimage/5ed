//! Command Deck chrome primitives shared by the bars, the key-hint row and the listers.
use super::faces;
pub(super) use super::faces::Mood;
use super::{Editor, ViewContext};
use fiveed_render::{Rect, Renderer};

/// A tag drawn as a block of colour with the text in the ground colour.
pub(super) const FILLED: u8 = 1;
/// The small tag: a 1px outline at radius 3, for keycaps and flags.
pub(super) const THIN: u8 = 2;
/// A pill tag: radius = height / 2, with a 1px border when outlined.
pub(super) const PILL: u8 = 4;
/// The ink colour on a mint-filled pill (the `5ED` / `GIT` pill).
pub(super) const ON_MINT: u32 = 0xff06231a;

/// The workspace chrome variant selected by `style_workspace_chrome`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ChromeStyle {
    /// No workspace chrome (`0` or unset).
    #[default]
    Plain,
    /// Workspace chrome with roomier plain listers (`1`, and other non-deck values).
    Workspace,
    /// Command Deck chrome: title strip, file/status bars and deck listers (`2`).
    Framed,
}

impl ChromeStyle {
    pub(super) fn is_framed(self) -> bool {
        matches!(self, Self::Framed)
    }

    /// Whether any workspace chrome is active (plain listers add the extra spacing).
    pub(super) fn has_workspace(self) -> bool {
        !matches!(self, Self::Plain)
    }
}

impl ViewContext<'_> {
    /// Whether the current theme draws the framed (Command Deck) workspace chrome.
    pub(super) fn framed(&self) -> bool {
        self.style("workspace_chrome", 0, 2) == 2
    }
}

impl Editor {
    /// The workspace chrome style for the current theme, resolved in one place.
    pub(super) fn chrome_style(&self) -> ChromeStyle {
        match self.theme.number("style_workspace_chrome") {
            Some(2) => ChromeStyle::Framed,
            Some(n) if n > 0 => ChromeStyle::Workspace,
            _ => ChromeStyle::Plain,
        }
    }
}

impl Editor {
    /// The bindings map for the focused context: agent panes, code files or plain files.
    pub(super) fn key_map(&self) -> &'static str {
        if self.agent_focused() {
            "keys_agent"
        } else {
            self.file_key_map()
        }
    }
    /// The bindings map of the active buffer: code or plain file.
    pub(super) fn file_key_map(&self) -> &'static str {
        if self.file().code {
            "keys_code"
        } else {
            "keys_file"
        }
    }
}

/// Punctuation key names as printed on a keycap: "Comma" -> ",", "ForwardSlash" -> "/".
pub(super) const KEY_SYMBOLS: &[(&str, &str)] = &[
    ("Comma", ","),
    ("Period", "."),
    ("Semicolon", ";"),
    ("Quote", "'"),
    ("Tick", "`"),
    ("Minus", "-"),
    ("Equal", "="),
    ("LeftBracket", "["),
    ("RightBracket", "]"),
    ("ForwardSlash", "/"),
    ("BackwardSlash", "\\"),
];

pub(super) fn key_symbol(key: &str) -> Option<&'static str> {
    KEY_SYMBOLS
        .iter()
        .find(|&&(name, _)| name == key)
        .map(|&(_, symbol)| symbol)
}

pub(super) fn key_name(symbol: &str) -> Option<&'static str> {
    KEY_SYMBOLS
        .iter()
        .find(|&&(_, value)| value == symbol)
        .map(|&(name, _)| name)
}

fn key_label(key: &str) -> &str {
    if let Some(symbol) = key_symbol(key) {
        return symbol;
    }
    match key {
        "Control" => "CTRL",
        "Return" => "ENTER",
        "Escape" => "ESC",
        "PageUp" => "PGUP",
        "PageDown" => "PGDN",
        "Delete" => "DEL",
        "Insert" => "INS",
        "Backspace" => "BKSP",
        other => other,
    }
}

/// A chord as it is printed on a keycap: "CTRL SHIFT K", "CTRL ,", "BKSP".
pub(super) fn keycap(key: &str, mods: u8) -> String {
    use fiveed_config::{ALT, CONTROL, SHIFT, SUPER};
    let mut out = String::new();
    for (bit, name) in [
        (CONTROL, "CTRL"),
        (ALT, "ALT"),
        (SUPER, "COMMAND"),
        (SHIFT, "SHIFT"),
    ] {
        if mods & bit != 0 {
            out.push_str(name);
            out.push(' ');
        }
    }
    let label = crate::clean_limited(key_label(key), 64);
    for c in label.chars() {
        out.extend(c.to_uppercase());
    }
    out
}

struct Layout {
    border: i32,
    radius: i32,
    pad: (i32, i32),
    size: (i32, i32),
}

fn layout(r: &mut Renderer, text: &str, flags: u8) -> Layout {
    // The text inset is .3em by .12em (.2em by .06em when thin, .45em by .16em for
    // pills); the line height stands in for the em.
    let em = r.ui_height() as f32;
    let thin = flags & THIN != 0;
    let pill = flags & PILL != 0;
    let (px, py, border, base_radius) = if pill {
        (0.45, 0.16, 1, 0)
    } else if thin {
        (0.2, 0.06, 1, 3)
    } else {
        (0.3, 0.12, 2, 4)
    };
    let pad = ((em * px).round() as i32, (em * py).round() as i32);
    let size = (
        r.measure(text, true) + (pad.0 + border) * 2,
        r.ui_height() + (pad.1 + border) * 2,
    );
    Layout {
        border,
        radius: if pill { size.1 / 2 } else { base_radius },
        pad,
        size,
    }
}

pub(super) fn tag_size(r: &mut Renderer, text: &str, flags: u8) -> (i32, i32) {
    layout(r, text, flags).size
}

/// A rounded rectangle through the renderer's signed-distance shader, which
/// anti-aliases the 1 px edge (`ship_files/shaders/ui.frag`). `radius` is
/// clamped to half the short side, so passing `rect.h / 2` makes a pill.
pub(super) fn round_rect(r: &mut Renderer, rect: Rect, radius: i32, color: u32) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    r.rounded(rect, color, radius.max(0));
}

/// A framed label with its top left corner at (x, y). An outlined tag is filled with `ground`
/// inside its frame; a filled tag draws its text in `ground`. Returns the rectangle it covers.
pub(super) fn tag(
    r: &mut Renderer,
    x: i32,
    y: i32,
    text: &str,
    color: u32,
    ground: u32,
    flags: u8,
) -> Rect {
    let l = layout(r, text, flags);
    let b = l.border;
    let rect = Rect::new(x, y, l.size.0, l.size.1);
    round_rect(r, rect, l.radius, color);
    let ink = if flags & FILLED != 0 {
        ground
    } else {
        // A filled shape with the ground inside keeps straight 1px edges, unlike an outline.
        let inner = Rect::new(x + b, y + b, rect.w - 2 * b, rect.h - 2 * b);
        round_rect(r, inner, (l.radius - b).max(0), ground);
        color
    };
    r.text(x + b + l.pad.0, y + b + l.pad.1, text, ink, true);
    rect
}

/// A filled mint pill with `text` in `ON_MINT`, such as the `5ED`, `GIT` and `START` tags.
pub(super) fn mint_pill(r: &mut Renderer, x: i32, y: i32, text: &str, tint: u32) -> Rect {
    tag(r, x, y, text, tint, ON_MINT, FILLED | PILL)
}

/// The filled mint `5ED` pill in the title strip and the start screen.
pub(super) fn logo(r: &mut Renderer, x: i32, y: i32, tint: u32) -> Rect {
    mint_pill(r, x, y, "5ED", tint)
}

/// A thin keycap centred on `bar` with a `frame` outline around `inside` and the text in `ink`.
/// The key-hint row, the listers and the build verdict share it.
pub(super) fn pill_keycap_box(
    r: &mut Renderer,
    bar: Rect,
    x: i32,
    text: &str,
    frame: u32,
    inside: u32,
    ink: u32,
) -> Rect {
    let l = layout(r, text, THIN);
    let rect = Rect::new(x, bar.y + (bar.h - l.size.1) / 2, l.size.0, l.size.1);
    let radius = rect.h / 2;
    let b = l.border;
    boxed(r, rect, radius, frame, inside);
    r.text(rect.x + b + l.pad.0, rect.y + b + l.pad.1, text, ink, true);
    rect
}

/// The pastel colours of a mood pill: `(ink, fill base, fill alpha, border base,
/// border alpha)` from the mockup CSS.
fn mood_tint(kind: Mood) -> (u32, u32, f32, u32, f32) {
    const MINT: u32 = 0xff7ff2c4;
    const BUTTER: u32 = 0xffffd772;
    const LAVENDER: u32 = 0xffc8a5ff;
    const RED: u32 = 0xffff7d73;
    const INK2: u32 = 0xffa2a8b3;
    const WHITE: u32 = 0xffffffff;
    match kind {
        Mood::Saved => (MINT, MINT, 0.12, MINT, 0.28),
        Mood::Listening => (LAVENDER, LAVENDER, 0.12, LAVENDER, 0.28),
        Mood::Thinking => (BUTTER, BUTTER, 0.12, BUTTER, 0.28),
        Mood::Failed => (RED, RED, 0.13, RED, 0.30),
        Mood::Idle => (INK2, WHITE, 0.05, WHITE, 0.075),
    }
}

/// The fixed parts of a mood pill's geometry for the small or normal variant.
#[derive(Clone, Copy)]
struct MoodPillShape {
    face: i32,
    pad_left: i32,
    pad_right: i32,
    gap: i32,
    base_h: i32,
    extra_h: i32,
}

impl MoodPillShape {
    fn new(small: bool) -> Self {
        if small {
            Self {
                face: faces::SMALL_PX,
                pad_left: 5,
                pad_right: 9,
                gap: 5,
                base_h: 22,
                extra_h: 4,
            }
        } else {
            Self {
                face: faces::NORMAL_PX,
                pad_left: 7,
                pad_right: 13,
                gap: 7,
                base_h: 28,
                extra_h: 8,
            }
        }
    }

    /// Pill height for `line` (the UI line height).
    fn height(self, line: i32) -> i32 {
        self.base_h.max(line + self.extra_h)
    }

    /// Width and height for `line` and measured `text_w`.
    fn size(self, line: i32, text_w: i32) -> (i32, i32) {
        (
            self.pad_left + self.face + self.gap + text_w + self.pad_right,
            self.height(line),
        )
    }
}

struct MoodPillLayout {
    text: String,
    shape: MoodPillShape,
    width: i32,
    height: i32,
}

fn mood_pill_layout(r: &mut Renderer, label: &str, kind: Mood, small: bool) -> MoodPillLayout {
    let text = if label.is_empty() {
        kind.label()
    } else {
        label
    }
    .to_uppercase();
    let shape = MoodPillShape::new(small);
    let line = r.ui_height();
    let (width, height) = shape.size(line, r.measure(&text, true));
    MoodPillLayout {
        text,
        shape,
        width,
        height,
    }
}

/// The width and height of the mood pill [`mood_pill`] draws, without painting it.
pub(super) fn mood_pill_size(r: &mut Renderer, label: &str, kind: Mood, small: bool) -> (i32, i32) {
    let layout = mood_pill_layout(r, label, kind, small);
    (layout.width, layout.height)
}

/// The height of a mood pill, which depends only on the variant and UI line height.
pub(super) fn mood_pill_height(r: &mut Renderer, small: bool) -> i32 {
    MoodPillShape::new(small).height(r.ui_height())
}

/// A mood pill with a dashed-ring face, tinted fill and tinted 1px border.
/// Top left is `(x, y)`; `small` selects the 14 px face / 22 px pill variant.
/// The label is drawn uppercased; an empty label falls back to `kind.label()`.
/// Returns the pill's width.
pub(super) fn mood_pill(
    r: &mut Renderer,
    x: i32,
    y: i32,
    label: &str,
    kind: Mood,
    small: bool,
) -> i32 {
    let (ink, fill_base, fill_alpha, border_base, border_alpha) = mood_tint(kind);
    let layout = mood_pill_layout(r, label, kind, small);
    let line = r.ui_height();
    let shape = layout.shape;
    boxed(
        r,
        Rect::new(x, y, layout.width, layout.height),
        layout.height / 2,
        alpha(border_base, border_alpha),
        alpha(fill_base, fill_alpha),
    );
    faces::draw(
        r,
        x + shape.pad_left,
        y + (layout.height - shape.face) / 2,
        shape.face,
        kind,
        ink,
    );
    let tx = x + shape.pad_left + shape.face + shape.gap;
    let ty = y + (layout.height - line) / 2;
    r.text(tx, ty, &layout.text, ink, true);
    layout.width
}

/// Interface text centred on the middle of `bar`'s height. Returns the x after it.
pub(super) fn text_in_bar(r: &mut Renderer, bar: Rect, x: i32, text: &str, color: u32) -> i32 {
    let y = bar.y + (bar.h - r.ui_height()) / 2;
    r.text(x, y, text, color, true)
}

/// `color` at `alpha` (0 to 1) opacity.
pub(super) fn alpha(color: u32, alpha: f32) -> u32 {
    let a = (alpha.clamp(0., 1.) * 255. + 0.5) as u32;
    (color & 0x00ff_ffff) | (a << 24)
}

/// Mixes two opaque colours; `t` = 0 is `a`, `t` = 1 is `b`.
pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let channel = |shift: u32| {
        let from = ((a >> shift) & 0xff) as f32;
        let to = ((b >> shift) & 0xff) as f32;
        ((from + (to - from) * t).round() as u32).min(255)
    };
    0xff00_0000 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Whether `(x, y)` is inside `rect` (half-open on the right and bottom).
pub(super) fn point_in(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h
}

/// A crisp box: outer border with an inner fill inset by one pixel.
pub(super) fn boxed(r: &mut Renderer, rect: Rect, radius: i32, border: u32, fill: u32) {
    round_rect(r, rect, radius, border);
    if rect.w > 2 && rect.h > 2 {
        round_rect(
            r,
            Rect::new(rect.x + 1, rect.y + 1, rect.w - 2, rect.h - 2),
            (radius - 1).max(0),
            fill,
        );
    }
}

/// A pill label with chosen border, fill and ink colours.
pub(super) fn pill(
    r: &mut Renderer,
    x: i32,
    y: i32,
    text: &str,
    border: u32,
    fill: u32,
    ink: u32,
) -> Rect {
    let (w, h) = tag_size(r, text, PILL);
    let rect = Rect::new(x, y, w, h);
    boxed(r, rect, h / 2, border, fill);
    let em = r.ui_height() as f32;
    let px = (em * 0.45).round() as i32;
    let py = (em * 0.16).round() as i32;
    r.text(x + 1 + px, y + 1 + py, text, ink, true);
    rect
}

/// Shorten `text` with an ellipsis so that it fits in `max_w` logical pixels.
pub(super) fn fit_text(r: &mut Renderer, text: &str, max_w: i32, ui: bool) -> String {
    fit_with(text, max_w, |candidate| r.measure(candidate, ui))
}

/// Binary search over character boundaries with a caller-supplied measure, so
/// fitting allocates one candidate buffer instead of cloning per character.
fn fit_with(text: &str, max_w: i32, mut measure: impl FnMut(&str) -> i32) -> String {
    if max_w <= 0 || text.is_empty() {
        return String::new();
    }
    if measure(text) <= max_w {
        return text.to_string();
    }
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    let chars = bounds.len() - 1;
    let mut lo = 0usize;
    let mut hi = chars;
    let mut candidate = String::with_capacity(text.len() + 3);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        candidate.clear();
        candidate.push_str(&text[..bounds[mid]]);
        candidate.push('…');
        if measure(&candidate) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out = String::with_capacity(bounds[lo] + 3);
    out.push_str(&text[..bounds[lo]]);
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::{MoodPillShape, faces, fit_with};

    fn width(s: &str) -> i32 {
        s.chars().map(|c| if c == '…' { 1 } else { 2 }).sum()
    }

    #[test]
    fn fit_with_matches_the_character_by_character_rule() {
        let reference = |text: &str, max_w: i32| {
            if max_w <= 0 || text.is_empty() {
                return String::new();
            }
            if width(text) <= max_w {
                return text.to_string();
            }
            let mut out = String::new();
            for ch in text.chars() {
                let mut candidate = out.clone();
                candidate.push(ch);
                candidate.push('…');
                if width(&candidate) > max_w {
                    break;
                }
                out.push(ch);
            }
            out.push('…');
            out
        };
        for text in ["", "a", "abcdef", "éééé", "aébcé", "日本語テキスト"] {
            for max_w in [0, 1, 2, 3, 5, 8, 20, 100] {
                assert_eq!(
                    fit_with(text, max_w, width),
                    reference(text, max_w),
                    "text {text:?} max {max_w}"
                );
            }
        }
    }

    #[test]
    fn fit_with_does_not_measure_quadratically_many_times() {
        let long = "x".repeat(20_000);
        let mut calls = 0usize;
        let out = fit_with(&long, 1001, |s| {
            calls += 1;
            s.chars().count() as i32
        });
        assert!(
            calls <= 17,
            "binary search plus the full-text check, got {calls}"
        );
        assert!(out.ends_with('…') && out.chars().count() <= 1001);
    }

    #[test]
    fn mood_pill_sizing_matches_the_small_and_normal_variants() {
        let small = MoodPillShape::new(true);
        let line = 14;
        let text_w = 20;
        assert_eq!(
            small.size(line, text_w),
            (5 + faces::SMALL_PX + 5 + text_w + 9, 22)
        );
        assert_eq!(small.size(30, text_w).1, 34);
        let normal = MoodPillShape::new(false);
        let text_w = 40;
        assert_eq!(
            normal.size(line, text_w),
            (7 + faces::NORMAL_PX + 7 + text_w + 13, 28)
        );
        assert_eq!(normal.size(30, text_w).1, 38);
    }
}
