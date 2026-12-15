//! Build output panel painted above the footer.
use super::super::*;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

pub(super) fn draw(
    editor: &mut Editor,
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
    if editor.build.visible
        && let Some(id) = editor.build.output
    {
        let file = &editor.files[id];
        let b = &file.doc.buffer;
        let top = footer - build_height;
        r.clip = Rect::new(0, top, w, build_height);
        r.rect(r.clip, back);
        r.rect(Rect::new(0, top, w, metrics::BUILD_BAR_H), bar);
        let color = match editor.build.status.as_str() {
            "PASSED" => pop,
            "RUNNING" => accent,
            _ => 0xffff7c78,
        };
        r.text(
            metrics::BUILD_PAD_X,
            top + metrics::STATUS_TEXT_Y,
            &format!("{}    {}", file.label, editor.build.status),
            color,
            true,
        );
        let rows = ((build_height - metrics::BUILD_BODY_Y) / r.height).max(1) as usize;
        let end = b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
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
        r.clip = screen;
    }
}
