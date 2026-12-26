//! Build output panel painted above the footer.
use super::super::*;
use crate::chrome;
use crate::palette::Palette;
use fiveed_project::{Diagnostic, Severity};
use fiveed_render::{Rect, Renderer};

/// Rework geometry of the playfully functional build panel.
const VERDICT_H: i32 = 44;
const VERDICT_PAD_X: i32 = 14;
const VERDICT_GAP: i32 = 12;
const BODY_PAD_TOP: i32 = 10;
const BODY_PAD_X: i32 = 14;
const FLAG_GAP: i32 = 6;
const KEYCAP_GAP: i32 = 6;
const HIGHLIGHT_RADIUS: i32 = 4;
/// Upper bound on rendered build output rows in one frame; the card height is
/// already bounded, but the deck path must not depend on that alone.
const MAX_OUTPUT_ROWS: usize = 512;

pub(super) fn draw(
    ctx: &ViewContext,
    r: &mut Renderer,
    w: i32,
    footer: i32,
    build_height: i32,
    screen: Rect,
    palette: &Palette,
) {
    if ctx.build.visible
        && let Some(id) = ctx.build.output
    {
        let top = footer - build_height;
        r.clip = Rect::new(0, top, w, build_height);
        let deck = ctx.theme.number("style_workspace_chrome") == Some(2);
        if deck {
            // Rework frame: the panel is a rounded card floating on the ground
            // with the same side/bottom inset as the panes (the 10 px bottom
            // margin lines up with the pane gap above the footer).
            let card = Rect::new(
                metrics::WINDOW_PAD,
                top,
                (w - 2 * metrics::WINDOW_PAD).max(0),
                (build_height - metrics::WINDOW_PAD).max(0),
            );
            draw_deck_card(ctx, r, id, card, screen, palette);
        } else {
            draw_plain_panel(ctx, r, id, w, top, build_height, palette);
        }
        r.clip = screen;
    }
}

/// The deck build panel: a rounded card floating on the ground.
fn draw_deck_card(
    ctx: &ViewContext,
    r: &mut Renderer,
    id: FileId,
    card: Rect,
    screen: Rect,
    palette: &Palette,
) {
    if card.w < 40 || card.h < VERDICT_H {
        return;
    }
    let rad = metrics::PANE_RADIUS.min(card.w.min(card.h) / 2).max(0);
    r.clip = card.intersect(screen);
    r.rect(card, palette.panel);
    let iw = (card.w - 2).max(0);
    let ih = (card.h - 2).max(0);
    let inner = Rect::new(card.x + 1, card.y + 1, iw, ih);
    r.clip = inner.intersect(screen);
    draw_verdict(ctx, r, card, palette);
    draw_output(ctx, r, id, card, palette);
    r.clip = screen;
    for &(sx, sy) in &[(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        round_corner(r, card, rad, sx, sy, palette);
    }
    // Straight edges of the hairline between the rounded corners.
    let edge = palette.margin;
    let span_w = card.w - 2 * rad;
    let span_h = card.h - 2 * rad;
    if span_w > 0 {
        r.rect(Rect::new(card.x + rad, card.y, span_w, 1), edge);
        let bottom = Rect::new(card.x + rad, card.y + card.h - 1, span_w, 1);
        r.rect(bottom, edge);
    }
    if span_h > 0 {
        r.rect(Rect::new(card.x, card.y + rad, 1, span_h), edge);
        let right = Rect::new(card.x + card.w - 1, card.y + rad, 1, span_h);
        r.rect(right, edge);
    }
}

/// The plain (non-deck) build panel: a status strip over the latest output rows.
fn draw_plain_panel(
    ctx: &ViewContext,
    r: &mut Renderer,
    id: FileId,
    w: i32,
    top: i32,
    build_height: i32,
    palette: &Palette,
) {
    let back = palette.back;
    let bar = palette.bar;
    let ink = palette.ink;
    let pop = palette.pop;
    let accent = palette.accent;
    let file = &ctx.files[id];
    let b = &file.doc.buffer;
    r.rect(r.clip, back);
    r.rect(Rect::new(0, top, w, metrics::BUILD_BAR_H), bar);
    let color = match ctx.build.status.as_str() {
        "PASSED" => pop,
        "RUNNING" => accent,
        _ => 0xffff7c78,
    };
    let status = clean_limited(&ctx.build.status, 512);
    let status = format!("{}    {status}", file.label);
    let text_y = top + metrics::STATUS_TEXT_Y;
    r.text(metrics::BUILD_PAD_X, text_y, &status, color, true);
    let rows = ((build_height - metrics::BUILD_BODY_Y) / r.height).max(1) as usize;
    let end = b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
    for (i, row) in (end.saturating_sub(rows)..end).enumerate() {
        let text = display_line(b, row);
        let y = top + metrics::BUILD_BODY_Y + i as i32 * r.height;
        r.text(metrics::BUILD_PAD_X, y, &text, ink, false);
    }
}

/// The reworked 44 px verdict row: mood pill, counts, build-again keycap and
/// the 2 px rule in the verdict colour.
fn draw_verdict(ctx: &ViewContext, r: &mut Renderer, card: Rect, palette: &Palette) {
    let mood = verdict_mood(&ctx.build.status);
    let color = verdict_color(mood, palette);
    let verdict = Rect::new(card.x, card.y, card.w, VERDICT_H);
    r.rect(verdict, chrome::alpha(color, 0.05));
    let line = r.ui_height();
    let label = verdict_label(mood);
    let (_, pill_h) = chrome::mood_pill_size(r, label, mood, false);
    let pill_y = card.y + (VERDICT_H - pill_h) / 2;
    let pill_w = chrome::mood_pill(r, card.x + VERDICT_PAD_X, pill_y, label, mood, false);
    let ty = card.y + (VERDICT_H - line) / 2;
    let (errors, warnings) = ctx.build_counts();
    let counts = counts_text(errors, warnings, None);
    let text_x = card.x + VERDICT_PAD_X + pill_w + VERDICT_GAP;
    let end = r.text(text_x, ty, &counts, palette.ink, true);
    if let Some(code) = ctx.build_exit() {
        r.text(end, ty, &format!(" · exit {code}"), palette.ink2, true);
    }
    let key = ctx.build.again.as_str();
    if !key.is_empty() {
        let label = "builds again";
        let key_w = chrome::tag_size(r, key, chrome::THIN).0;
        let label_w = r.measure(label, true);
        let x = (card.x + card.w - VERDICT_PAD_X - key_w - KEYCAP_GAP - label_w).max(card.x);
        let cap = chrome::pill_keycap_box(
            r,
            Rect::new(card.x, card.y, card.w, VERDICT_H),
            x,
            key,
            palette.hover,
            palette.card,
            palette.ink,
        );
        r.text(cap.x + cap.w + KEYCAP_GAP, ty, label, palette.pop, true);
    }
    let rule = Rect::new(card.x, card.y + VERDICT_H - 2, card.w, 2);
    r.rect(rule, chrome::alpha(color, 0.55));
}

fn output_rows(card: Rect, line_h: i32) -> usize {
    (((card.h - VERDICT_H - BODY_PAD_TOP) / line_h.max(1)).max(1) as usize).min(MAX_OUTPUT_ROWS)
}

/// One build-output row as drawn by the deck panel: control characters removed
/// and the line clipped to 4 KiB, matching the non-deck display path.
fn output_line(b: &fiveed_core::Buffer, row: usize) -> String {
    display_line(b, row)
}

fn draw_output(ctx: &ViewContext, r: &mut Renderer, id: FileId, card: Rect, palette: &Palette) {
    let file = &ctx.files[id];
    let b = &file.doc.buffer;
    let body_y = card.y + VERDICT_H + BODY_PAD_TOP;
    let rows = output_rows(card, r.height);
    let end = b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
    let selected = file.list.selected_row();
    let x = card.x + BODY_PAD_X;
    let right = card.x + card.w - BODY_PAD_X;
    for (i, row) in (end.saturating_sub(rows)..end).enumerate() {
        let text = output_line(b, row);
        draw_line(
            r,
            x,
            body_y + i as i32 * r.height,
            right,
            &text,
            selected == Some(row),
            palette,
        );
    }
}

fn draw_line(
    r: &mut Renderer,
    x: i32,
    y: i32,
    right: i32,
    text: &str,
    selected: bool,
    palette: &Palette,
) {
    let height = r.height;
    if selected {
        chrome::round_rect(
            r,
            Rect::new(x, y, (right - x).max(0), height),
            HIGHLIGHT_RADIUS,
            chrome::alpha(palette.pop, 0.16),
        );
    }
    let diagnostic = Diagnostic::parse(text);
    let severity = diagnostic.as_ref().map(|d| d.severity);
    let mut tx = x;
    if matches!(severity, Some(Severity::Error | Severity::Warning))
        && let Some(severity) = severity
    {
        let color = flag_color(severity, palette);
        let d = (height - 2).clamp(10, 14);
        draw_flag(r, x, y + (height - d) / 2, d, color);
        tx = x + d + FLAG_GAP;
    }
    let base = if selected {
        palette.ink
    } else if is_dim(text, diagnostic.is_none()) {
        palette.comment
    } else {
        palette.ink2
    };
    let Some(severity) = severity else {
        r.text(tx, y, text, base, false);
        return;
    };
    let Some((at, end)) = keyword_span(text, severity) else {
        r.text(tx, y, text, base, false);
        return;
    };
    let color = flag_color(severity, palette);
    if at > 0 {
        tx = r.text(tx, y, &text[..at], base, false);
    }
    let keyword = &text[at..end];
    let after = r.text(tx, y, keyword, color, false);
    r.text(tx + 1, y, keyword, color, false);
    if end < text.len() {
        r.text(after, y, &text[end..], base, false);
    }
}

/// Rasterise one rounded corner of the build card: trim the outside with the
/// ground and stroke the 1 px hairline ring, leaving the interior untouched.
///
/// Left distinct from `chrome::boxed`/`round_rect` (dedup #5): those paint an
/// anti-aliased signed-distance border/fill through the renderer shader, while
/// this card mask and ring are crisp integer pixels painted after the panel
/// content. Replacing it would change corner pixels and paint order, so keep
/// this until screenshot comparison can verify equivalence.
fn round_corner(r: &mut Renderer, rect: Rect, rad: i32, sx: i32, sy: i32, palette: &Palette) {
    let radf = rad as f32;
    let inner = radf - 1.0;
    for row in 0..rad {
        let py = if sy > 0 {
            rect.y + row
        } else {
            rect.y + rect.h - 1 - row
        };
        let dy = radf - (row as f32 + 0.5);
        let mut outside = 0;
        let mut ring = vec![];
        for x in 0..rad {
            let dx = radf - (x as f32 + 0.5);
            let d2 = dx * dx + dy * dy;
            let px = if sx > 0 {
                rect.x + x
            } else {
                rect.x + rect.w - 1 - x
            };
            if d2 > radf * radf {
                outside = x + 1;
            } else if d2 > inner * inner && x >= outside {
                ring.push(px);
            }
        }
        if outside > 0 {
            let left = if sx > 0 {
                rect.x
            } else {
                rect.x + rect.w - outside
            };
            r.rect(Rect::new(left, py, outside, 1), palette.back);
        }
        for px in ring {
            r.rect(Rect::new(px, py, 1, 1), palette.margin);
        }
    }
}

fn draw_flag(r: &mut Renderer, x: i32, y: i32, d: i32, color: u32) {
    let rect = Rect::new(x, y, d, d);
    r.rounded(rect, chrome::alpha(color, 0.2), d / 2);
    r.outline(rect, chrome::alpha(color, 0.52), d / 2, 1);
    let bar_x = x + (d - 2) / 2;
    let pad = (d * 3 / 12).max(2);
    let bar_h = (d / 2 - 1).max(2);
    r.rect(Rect::new(bar_x, y + pad, 2, bar_h), color);
    r.rect(Rect::new(bar_x, y + d - 3, 2, 2), color);
}

fn flag_color(severity: Severity, palette: &Palette) -> u32 {
    match severity {
        Severity::Error => palette.special,
        Severity::Warning => palette.accent,
        Severity::Other => palette.ink2,
    }
}

fn is_dim(text: &str, unparsed: bool) -> bool {
    unparsed && (text.starts_with(' ') || text.starts_with('\t') || text.contains(" | "))
}

fn verdict_mood(status: &str) -> chrome::Mood {
    match status {
        "PASSED" => chrome::Mood::Saved,
        "RUNNING" => chrome::Mood::Thinking,
        _ => chrome::Mood::Failed,
    }
}

fn verdict_label(mood: chrome::Mood) -> &'static str {
    match mood {
        chrome::Mood::Saved => "Passed",
        chrome::Mood::Thinking => "Running",
        chrome::Mood::Failed => "Failed",
        _ => "Build",
    }
}

fn verdict_color(mood: chrome::Mood, palette: &Palette) -> u32 {
    match mood {
        chrome::Mood::Saved => palette.pop,
        chrome::Mood::Thinking => palette.accent,
        _ => palette.special,
    }
}

/// "2 errors · 1 warning", plus " · exit 1" when the exit code is known.
fn counts_text(errors: usize, warnings: usize, exit: Option<i32>) -> String {
    let mut text = format!(
        "{errors} error{} · {warnings} warning{}",
        if errors == 1 { "" } else { "s" },
        if warnings == 1 { "" } else { "s" }
    );
    if let Some(code) = exit {
        text.push_str(&format!(" · exit {code}"));
    }
    text
}

/// The `error:` / `warning:` keyword span inside a diagnostic line.
fn keyword_span(text: &str, severity: Severity) -> Option<(usize, usize)> {
    let word = match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Other => return None,
    };
    let at = text.find(word)?;
    let end = at + word.len();
    Some((
        at,
        if text[end..].starts_with(':') {
            end + 1
        } else {
            end
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_moods_and_labels_follow_the_status() {
        assert_eq!(verdict_mood("PASSED"), chrome::Mood::Saved);
        assert_eq!(verdict_label(verdict_mood("PASSED")), "Passed");
        assert_eq!(verdict_mood("RUNNING"), chrome::Mood::Thinking);
        assert_eq!(verdict_label(verdict_mood("RUNNING")), "Running");
        assert_eq!(
            verdict_mood("FAILED (exit status: 1)"),
            chrome::Mood::Failed
        );
        assert_eq!(
            verdict_label(verdict_mood("FAILED (exit status: 1)")),
            "Failed"
        );
    }

    #[test]
    fn counts_text_pluralises_and_appends_exit() {
        assert_eq!(counts_text(2, 1, Some(1)), "2 errors · 1 warning · exit 1");
        assert_eq!(counts_text(1, 0, None), "1 error · 0 warnings");
        assert_eq!(counts_text(0, 2, Some(0)), "0 errors · 2 warnings · exit 0");
    }

    #[test]
    fn keyword_spans_mark_error_and_warning_words() {
        let line = "slug.cpp:12:46: error: expected ')'";
        let (at, end) = keyword_span(line, Severity::Error).unwrap();
        assert_eq!(&line[at..end], "error:");
        let line = "slug_test.cpp:23:20: warning: unused variable";
        let (at, end) = keyword_span(line, Severity::Warning).unwrap();
        assert_eq!(&line[at..end], "warning:");
        assert!(keyword_span("plain output line", Severity::Error).is_none());
        assert!(keyword_span("error without colon", Severity::Other).is_none());
    }

    #[test]
    fn context_lines_are_dimmed_only_when_unparsed_and_indented() {
        assert!(is_dim("   12 |         if (x) {", true));
        assert!(is_dim("      |         ^", true));
        assert!(!is_dim("slug.cpp:12:46: error: bad", true));
        assert!(!is_dim("   12 | context", false));
        assert!(!is_dim("make: *** [build/x] Error 1", true));
    }

    #[test]
    fn deck_output_lines_are_sanitized_and_capped() {
        let buf =
            fiveed_core::Buffer::new(b"ok \x1b[31mred\x07 \xc2\x9b31m \xe2\x80\xa8end\n".to_vec());
        let line = output_line(&buf, 0);
        assert!(!line.chars().any(char::is_control), "{line:?}");
        assert!(line.contains("[31mred"), "{line:?}");
        assert!(line.contains('\u{fffd}'), "{line:?}");
        let long = fiveed_core::Buffer::new("x".repeat(10_000).into_bytes());
        let shown = output_line(&long, 0);
        assert!(shown.len() <= 4096, "{}", shown.len());
        assert!(!shown.chars().any(char::is_control));
    }

    #[test]
    fn deck_output_row_count_is_bounded() {
        assert_eq!(
            output_rows(Rect::new(0, 0, 100, 1_000_000), 10),
            MAX_OUTPUT_ROWS
        );
        assert_eq!(output_rows(Rect::new(0, 0, 100, 1), 10), 1);
        assert!(output_rows(Rect::new(0, 0, 100, 120), 20) <= MAX_OUTPUT_ROWS);
    }
}
