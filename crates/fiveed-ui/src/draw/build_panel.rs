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

pub(super) fn draw(
    ctx: &ViewContext,
    r: &mut Renderer,
    w: i32,
    footer: i32,
    build_height: i32,
    screen: Rect,
    palette: &Palette,
) {
    let back = palette.back;
    let bar = palette.bar;
    let ink = palette.ink;
    let pop = palette.pop;
    let accent = palette.accent;
    if ctx.build.visible
        && let Some(id) = ctx.build.output
    {
        let file = &ctx.files[id];
        let top = footer - build_height;
        r.clip = Rect::new(0, top, w, build_height);
        let deck = ctx.theme.number("style_workspace_chrome") == Some(2);
        if deck {
            r.rect(r.clip, palette.panel);
            draw_verdict(ctx, r, w, top, palette);
            draw_output(ctx, r, id, top, w, build_height, palette);
        } else {
            let b = &file.doc.buffer;
            r.rect(r.clip, back);
            r.rect(Rect::new(0, top, w, metrics::BUILD_BAR_H), bar);
            let color = match ctx.build.status.as_str() {
                "PASSED" => pop,
                "RUNNING" => accent,
                _ => 0xffff7c78,
            };
            r.text(
                metrics::BUILD_PAD_X,
                top + metrics::STATUS_TEXT_Y,
                &format!("{}    {}", file.label, ctx.build.status),
                color,
                true,
            );
            let rows = ((build_height - metrics::BUILD_BODY_Y) / r.height).max(1) as usize;
            let end =
                b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
            for (i, row) in (end.saturating_sub(rows)..end).enumerate() {
                let bytes = b.slice(b.line(row));
                r.text(
                    metrics::BUILD_PAD_X,
                    top + metrics::BUILD_BODY_Y + i as i32 * r.height,
                    &String::from_utf8_lossy(&bytes),
                    ink,
                    false,
                );
            }
        }
        r.clip = screen;
    }
}

/// The reworked 44 px verdict row: mood pill, counts, build-again keycap and
/// the 2 px rule in the verdict colour.
fn draw_verdict(ctx: &ViewContext, r: &mut Renderer, w: i32, top: i32, palette: &Palette) {
    let mood = verdict_mood(&ctx.build.status);
    let color = verdict_color(mood, palette);
    r.rect(Rect::new(0, top, w, VERDICT_H), chrome::alpha(color, 0.05));
    let line = r.ui_height();
    let pill_h = 28.max(line + 8);
    let pill_y = top + (VERDICT_H - pill_h) / 2;
    let pill_w = chrome::mood_pill(r, VERDICT_PAD_X, pill_y, verdict_label(mood), mood, false);
    let ty = top + (VERDICT_H - line) / 2;
    let (errors, warnings) = ctx.build_counts();
    let counts = counts_text(errors, warnings, None);
    let end = r.text(
        VERDICT_PAD_X + pill_w + VERDICT_GAP,
        ty,
        &counts,
        palette.ink,
        true,
    );
    if let Some(code) = ctx.build_exit() {
        r.text(end, ty, &format!(" · exit {code}"), palette.ink2, true);
    }
    let key = ctx.build.again.as_str();
    if !key.is_empty() {
        let label = "builds again";
        let key_w = chrome::tag_size(r, key, chrome::THIN).0;
        let label_w = r.measure(label, true);
        let x = (w - VERDICT_PAD_X - key_w - KEYCAP_GAP - label_w).max(0);
        let cap = chrome::pill_keycap_box(
            r,
            Rect::new(0, top, w, VERDICT_H),
            x,
            key,
            palette.hover,
            palette.card,
            palette.ink,
        );
        r.text(cap.x + cap.w + KEYCAP_GAP, ty, label, palette.pop, true);
    }
    r.rect(
        Rect::new(0, top + VERDICT_H - 2, w, 2),
        chrome::alpha(color, 0.55),
    );
}

fn draw_output(
    ctx: &ViewContext,
    r: &mut Renderer,
    id: FileId,
    top: i32,
    w: i32,
    build_height: i32,
    palette: &Palette,
) {
    let file = &ctx.files[id];
    let b = &file.doc.buffer;
    let body_y = top + VERDICT_H + BODY_PAD_TOP;
    let rows = ((build_height - VERDICT_H - BODY_PAD_TOP) / r.height).max(1) as usize;
    let end = b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
    let selected = file.list.selected_row();
    for (i, row) in (end.saturating_sub(rows)..end).enumerate() {
        let bytes = b.slice(b.line(row));
        let text = String::from_utf8_lossy(&bytes);
        draw_line(
            r,
            BODY_PAD_X,
            body_y + i as i32 * r.height,
            w,
            text.as_ref(),
            selected == Some(row),
            palette,
        );
    }
}

fn draw_line(
    r: &mut Renderer,
    x: i32,
    y: i32,
    w: i32,
    text: &str,
    selected: bool,
    palette: &Palette,
) {
    let height = r.height;
    if selected {
        chrome::round_rect(
            r,
            Rect::new(x, y, (w - 2 * x).max(0), height),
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
}
