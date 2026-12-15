//! Scope/nesting highlights, matching bracket colours and jump markers.
use super::super::*;
use super::Frame;
use fiveed_project::Severity;
use fiveed_render::{Rect, Renderer};
use std::collections::HashMap;

pub(super) struct ScopeArea {
    pub x: i32,
    pub offset: i32,
    pub content_y: i32,
    pub width: i32,
    /// Replay frames do not use the live syntax index.
    pub live: bool,
    pub braces: bool,
    pub parens: bool,
}

/// Draw scope backgrounds and return the bracket match colours keyed by byte.
#[allow(clippy::too_many_arguments)]
pub(super) fn scopes(
    f: &File,
    b: &Buffer,
    v: View,
    r: &mut Renderer,
    frame: &Frame,
    area: ScopeArea,
    index_of: &dyn Fn(usize) -> usize,
) -> HashMap<usize, u32> {
    let mut matching = HashMap::new();
    if area.live && f.indexed == Some(b.revision()) && (area.parens || area.braces) {
        let palette = frame.palette;
        let mut nests = f.syntax.enclosing(v.cursor).collect::<Vec<_>>();
        nests.reverse();
        for (depth, nest) in nests.iter().enumerate() {
            let end = nest.close.unwrap();
            if nest.brace
                && area.braces
                && let Some(color) = palette.back_cycle(depth)
            {
                let first = index_of(b.row(nest.open));
                let after = index_of(b.row(end) + 1);
                r.rect(
                    Rect::new(
                        area.x + area.offset,
                        area.content_y + first as i32 * r.height,
                        area.width - area.offset,
                        (after - first) as i32 * r.height,
                    ),
                    color,
                )
            } else if !nest.brace
                && area.parens
                && let Some(color) = palette.text_cycle(depth)
            {
                matching.insert(nest.open, color);
                matching.insert(end, color);
            }
        }
    }
    matching
}

/// Severity marker per visible row from the open jump/build output list.
pub(super) fn jump_markers(
    editor: &Editor,
    target: FileId,
    b: &Buffer,
    visual: &[(usize, usize, wrap::Row)],
    rows: usize,
    index_of: &dyn Fn(usize) -> usize,
) -> Vec<Option<Severity>> {
    let mut markers = vec![None; rows];
    if let Some(slot) = editor.jump_list
        && editor.build.settings.flag(
            if editor.build.output == Some(slot) {
                "use_error_highlight"
            } else {
                "use_jump_highlight"
            },
            true,
        )
    {
        for hit in &editor.files[slot].list.hits {
            if hit.target == Some(target)
                && let Some(anchor) = &hit.anchor
                && let line = b.row(anchor.offset())
                && let n = index_of(line)
                && visual.get(n).is_some_and(|(l, _, _)| *l == line)
            {
                markers[n].get_or_insert(hit.severity);
            }
        }
    }
    markers
}
