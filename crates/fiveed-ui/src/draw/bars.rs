//! Title strip, Command Deck file/status bars and the footer.
use super::super::*;
use super::Bar;
use crate::chrome;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

pub(super) fn draw_title(
    ctx: &mut ViewContext,
    r: &mut Renderer,
    w: i32,
    palette: &Palette,
    deck: bool,
) {
    let bar = palette.bar;
    let ink = palette.ink;
    let accent = palette.accent;
    let pop = palette.pop;
    if deck {
        ctx.draw_title_strip(r, Rect::new(0, 0, w, metrics::TITLE_STRIP_H), palette);
    } else {
        r.rect(Rect::new(0, 0, w, metrics::TITLE_STRIP_H), bar);
        r.text(
            metrics::TITLE_LOGO_X,
            metrics::TITLE_TEXT_Y,
            "5ED",
            accent,
            false,
        );
        let heading = ctx
            .build
            .project
            .as_ref()
            .map_or("WORKSPACE", |p| p.name.as_str());
        r.text(
            metrics::TITLE_HEADING_X,
            metrics::TITLE_TEXT_Y,
            &format!("|   RUST   /   {heading}"),
            ink,
            true,
        );
        r.text(
            w - metrics::TITLE_COUNTS_OFFSET,
            metrics::TITLE_TEXT_Y,
            &format!(
                "{} PANELS   ·   {} FILES",
                ctx.panes.len(),
                ctx.files.iter().filter(|f| f.doc.path().is_some()).count()
            ),
            pop,
            true,
        );
    }
    if let Some(meter) = &mut ctx.session.fps {
        r.text(
            w - metrics::TITLE_FPS_OFFSET,
            metrics::TITLE_TEXT_Y,
            &meter.update(),
            accent,
            true,
        );
    }
}

pub(super) fn draw_deck_bars(
    ctx: &ViewContext,
    r: &mut Renderer,
    bars: &[Bar],
    follow: Option<usize>,
    palette: &Palette,
) {
    for &(i, area, hide_bar, position) in bars {
        let active = i == ctx.active;
        r.clip = Rect::new(area.x, area.y, area.w, area.h);
        if !hide_bar {
            ctx.draw_file_bar(
                r,
                i,
                Rect::new(area.x, area.y, area.w, metrics::FILE_BAR_H),
                active,
                palette,
            );
        }
        if active {
            // The active pane's 2 px mint top rule, clipped to the card's rounded
            // top so the corners stay curved. The rim is painted over the outer pixel.
            let saved = r.clip;
            r.clip = Rect::new(area.x, area.y + 1, area.w, 2).intersect(saved);
            chrome::round_rect(r, area, metrics::PANE_RADIUS, palette.pop);
            r.clip = saved;
        }
        if let Some(position) = position {
            if ctx.session.notepad {
                draw_notepad_strip(ctx, r, area, palette);
            }
            let activity = ctx.agents.activity.as_ref().filter(|_| Some(i) == follow);
            let dirty = ctx.files[ctx.panes[i].file].doc.buffer.is_dirty();
            // The current theme name lives on `Editor::themes.current`, which
            // ViewContext does not carry; the THEME field appears once the
            // merger passes it in (see the stream summary).
            ctx.draw_status_bar(
                r,
                i,
                Rect::new(
                    area.x,
                    area.y + area.h - metrics::STATUS_BAR_H,
                    area.w,
                    metrics::STATUS_BAR_H,
                ),
                active,
                activity.map(|(name, _)| name.as_str()),
                position,
                dirty,
                None,
                palette,
            );
        }
    }
}

/// The one-line notepad-like explainer above a pane's status strip: a lavender
/// dot, the selection-based editing note and the real command names in lavender.
fn draw_notepad_strip(ctx: &ViewContext, r: &mut Renderer, area: Rect, palette: &Palette) {
    let strip = Rect::new(
        area.x,
        area.y + area.h - metrics::STATUS_BAR_H - metrics::NOTEPAD_STRIP_H,
        area.w,
        metrics::NOTEPAD_STRIP_H,
    );
    let saved = r.clip;
    r.clip = strip.intersect(saved);
    r.rect(strip, chrome::alpha(palette.keyword, 0.05));
    r.rect(
        Rect::new(strip.x, strip.y, strip.w, metrics::HAIRLINE_H),
        palette.margin,
    );
    let pad = ctx.style(
        "bar_text_inset",
        metrics::BAR_TEXT_INSET_DEFAULT,
        metrics::TEXT_INSET_MAX,
    ) as i32;
    let cy = strip.y + strip.h / 2;
    chrome::round_rect(
        r,
        Rect::new(strip.x + pad, cy - 4, 8, 8),
        4,
        palette.keyword,
    );
    let x = strip.x + pad + 8 + 8;
    let avail = (strip.x + strip.w - pad - x).max(0);
    let text = crate::deck::notepad_explainer(avail, |s| r.measure(s, true));
    draw_notepad_text(r, strip, x, text, palette);
    r.clip = saved;
}

/// Draw the notepad explainer with the command names in `palette.keyword`.
fn draw_notepad_text(r: &mut Renderer, strip: Rect, mut x: i32, text: &str, palette: &Palette) {
    let mut rest = text;
    loop {
        let next = ["set_mode_to_notepad_like", "set_mode_to_original"]
            .iter()
            .filter_map(|name| rest.find(name).map(|at| (at, *name)))
            .min_by_key(|&(at, _)| at);
        match next {
            Some((at, name)) => {
                if at > 0 {
                    x = chrome::text_in_bar(r, strip, x, &rest[..at], palette.ink2);
                }
                x = chrome::text_in_bar(r, strip, x, &rest[at..at + name.len()], palette.keyword);
                rest = &rest[at + name.len()..];
            }
            None => {
                chrome::text_in_bar(r, strip, x, rest, palette.ink2);
                break;
            }
        }
    }
}

pub(super) fn draw_footer(
    editor: &mut Editor,
    r: &mut Renderer,
    w: i32,
    h: i32,
    footer: i32,
    deck: bool,
    palette: &Palette,
) {
    let ink = palette.ink;
    let dim = palette.dim;
    let accent = palette.accent;
    let prompt = editor.query.is_some();
    if prompt {
        editor.draw_menus(r, palette);
    } else if !editor.session.message.is_empty() {
        r.text(
            10,
            footer + metrics::HINT_TEXT_Y,
            &editor.session.message,
            accent,
            false,
        );
    } else if editor.view.hints && !deck {
        let mut x = 10;
        let hints = if editor.agent_focused() {
            [
                ("CTRL ,", "EDITOR"),
                ("CTRL SHIFT F", "FOLLOW"),
                ("ALT A", "AGENTS"),
                ("CTRL SHIFT W", "CLOSE"),
                ("ALT X", "COMMANDS"),
            ]
        } else {
            [
                ("CTRL O", "OPEN"),
                ("CTRL I", "BUFFERS"),
                ("CTRL S", "SAVE"),
                ("CTRL F", "SEARCH"),
                ("ALT X", "COMMANDS"),
            ]
        };
        for (keys, label) in hints {
            let end = r.text(x + 6, footer + metrics::HINT_TEXT_Y, keys, accent, true);
            r.rect(
                Rect::new(x, footer + metrics::HINT_UNDERLINE_Y, end - x + 6, 1),
                dim,
            );
            x = r.text(end + 12, footer + metrics::HINT_TEXT_Y, label, ink, true) + 20;
        }
    }
    if editor.view.hints && deck && (prompt || editor.session.message.is_empty()) {
        editor.draw_key_hints(r, Rect::new(0, footer, w, h - footer), palette);
    }
}
