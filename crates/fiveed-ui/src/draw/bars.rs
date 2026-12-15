//! Title strip, Command Deck file/status bars and the footer.
use super::super::*;
use super::Bar;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

pub(super) fn draw_title(
    editor: &mut Editor,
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
        editor.draw_title_strip(r, Rect::new(0, 0, w, metrics::TITLE_STRIP_H), palette);
    } else {
        r.rect(Rect::new(0, 0, w, metrics::TITLE_STRIP_H), bar);
        r.text(
            metrics::TITLE_LOGO_X,
            metrics::TITLE_TEXT_Y,
            "5ED",
            accent,
            false,
        );
        let heading = editor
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
                editor.panes.len(),
                editor
                    .files
                    .iter()
                    .filter(|f| f.doc.path().is_some())
                    .count()
            ),
            pop,
            true,
        );
    }
    if let Some(meter) = &mut editor.fps {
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
    editor: &mut Editor,
    r: &mut Renderer,
    bars: &[Bar],
    follow: Option<usize>,
    palette: &Palette,
) {
    for &(i, area, hide_bar, position) in bars {
        let active = i == editor.active;
        r.clip = Rect::new(area.x, area.y, area.w - 1, area.h - 1);
        if !hide_bar {
            editor.draw_file_bar(
                r,
                i,
                Rect::new(area.x, area.y, area.w, metrics::FILE_BAR_H),
                active,
                palette,
            );
        }
        if let Some(position) = position {
            let activity = editor
                .agents
                .activity
                .as_ref()
                .filter(|_| Some(i) == follow);
            editor.draw_status_bar(
                r,
                Rect::new(
                    area.x,
                    area.y + area.h - metrics::STATUS_BAR_H,
                    area.w,
                    metrics::STATUS_BAR_H,
                ),
                active,
                activity.map(|(name, _)| name.as_str()),
                position,
                palette,
            );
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
    } else if !editor.message.is_empty() {
        r.text(
            10,
            footer + metrics::HINT_TEXT_Y,
            &editor.message,
            accent,
            false,
        );
    } else if editor.hints && !deck {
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
    if editor.hints && deck && (prompt || editor.message.is_empty()) {
        editor.draw_key_hints(r, Rect::new(0, footer, w, h - footer), palette);
    }
}
