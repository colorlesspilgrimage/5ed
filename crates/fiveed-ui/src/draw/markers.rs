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

/// Maximum enclosing scopes painted per frame; deep nesting keeps its
/// innermost scopes instead of collecting the whole parent chain.
pub(super) const MAX_SCOPE_DEPTH: usize = 64;

/// Enclosing nests nearest-first, bounded to `MAX_SCOPE_DEPTH`.
fn scope_nests(
    index: &fiveed_syntax::index::Index,
    pos: usize,
) -> Vec<&fiveed_syntax::index::Nest> {
    let mut nests = index
        .enclosing(pos)
        .take(MAX_SCOPE_DEPTH)
        .collect::<Vec<_>>();
    nests.reverse();
    nests
}

/// Draw scope backgrounds and return the bracket match colours keyed by byte.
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
        for (depth, nest) in scope_nests(&f.syntax, v.cursor).into_iter().enumerate() {
            if !nest.close.is_some() {
                debug_assert!(false, "enclosing nests have a closing delimiter");
                continue;
            }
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct MarkerKey {
    list: FileId,
    generation: u64,
    hits_len: usize,
    target: FileId,
    document: u64,
    revision: u64,
}

/// Per-file severity rows derived from a jump list, reused while the list
/// and target buffer are unchanged.
#[derive(Default)]
pub(crate) struct MarkerCache {
    key: Option<MarkerKey>,
    lines: HashMap<usize, Severity>,
}

/// Severity marker per visible row from the open jump/build output list.
pub(super) fn jump_markers(
    ctx: &ViewContext,
    target: FileId,
    b: &Buffer,
    visual: &[(usize, usize, wrap::Row)],
    rows: usize,
) -> Vec<Option<Severity>> {
    let mut markers = vec![None; rows];
    if let Some(slot) = ctx.session.jump_list
        && ctx.build.settings.flag(
            if ctx.build.output == Some(slot) {
                "use_error_highlight"
            } else {
                "use_jump_highlight"
            },
            true,
        )
    {
        let list = &ctx.files[slot].list;
        let key = MarkerKey {
            list: slot,
            generation: list.generation,
            hits_len: list.hits.len(),
            target,
            document: ctx.files[target].doc.id(),
            revision: b.revision(),
        };
        let mut cache = list.marker_cache.borrow_mut();
        if cache.key != Some(key) {
            cache.lines.clear();
            for hit in &list.hits {
                if hit.target == Some(target)
                    && let Some(anchor) = &hit.anchor
                {
                    let line = b.row(anchor.offset());
                    cache.lines.entry(line).or_insert(hit.severity);
                }
            }
            cache.key = Some(key);
        }
        let mut last_line = None;
        for (visible, &(line, _, _)) in visual.iter().enumerate() {
            if last_line == Some(line) {
                continue;
            }
            last_line = Some(line);
            if let Some(&severity) = cache.lines.get(&line) {
                markers[visible] = Some(severity);
            }
        }
    }
    markers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Hit;
    use fiveed_config::{Bindings, Config};
    use fiveed_project::Diagnostic;

    fn markers_for(e: &mut Editor, target: FileId) -> Vec<Option<Severity>> {
        let b = &e.files[target].doc.buffer;
        let ctx = ViewContext {
            files: &e.files,
            panes: &mut e.panes,
            active: 0,
            view: &e.view,
            session: &mut e.session,
            replay: &e.replay,
            font_size: e.font_size,
            build: &e.build,
            agents: &mut e.agents,
            git: e.git.as_ref(),
            cursors: &mut e.cursors,
            theme: &e.theme,
            start: &e.start,
            bindings: &e.bindings,
            theme_name: &e.themes.current,
        };
        jump_markers(&ctx, target, b, &[], 1)
    }

    #[test]
    fn deeply_nested_scopes_are_capped() {
        let src = format!("{}x{}", "{".repeat(20_000), "}".repeat(20_000));
        let index = fiveed_syntax::index::Index::parse(src.as_bytes());
        let started = std::time::Instant::now();
        let nests = scope_nests(&index, 20_000);
        assert_eq!(nests.len(), MAX_SCOPE_DEPTH);
        assert!(nests.iter().all(|n| n.open <= 20_000));
        assert!(
            nests
                .iter()
                .all(|n| n.close.is_some_and(|end| end >= 20_000))
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        let parens = format!("{}x{}", "(".repeat(20_000), ")".repeat(20_000));
        let index = fiveed_syntax::index::Index::parse(parens.as_bytes());
        assert_eq!(scope_nests(&index, 20_000).len(), MAX_SCOPE_DEPTH);
    }

    #[test]
    fn marker_cache_uses_document_identity_not_buffer_address() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("target.c");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let target = e
            .files
            .push(File::new(Document::open(&path).unwrap(), "target.c", false));
        let list = e
            .files
            .push(File::new(Document::scratch(), "*build*", true));
        e.session.jump_list = Some(list);
        let diagnostic = Diagnostic::parse(&format!("{}:2:1: error: x", path.display())).unwrap();
        let hit = Hit::diagnostic(1, diagnostic, &mut e.files, 4);
        e.files[list].list.hits.push(hit);
        let _ = markers_for(&mut e, target);
        assert_eq!(
            e.files[list].list.marker_cache.borrow().lines.get(&1),
            Some(&Severity::Error)
        );

        // Replace the target document at the same FileId: the old buffer
        // address is reused, but the line layout and document id change.
        std::fs::write(&path, "abcdef\n").unwrap();
        e.files.replace(
            target,
            File::new(Document::open(&path).unwrap(), "target.c", false),
        );
        let _ = markers_for(&mut e, target);
        let cache = e.files[list].list.marker_cache.borrow();
        assert_eq!(cache.lines.get(&0), Some(&Severity::Error));
        assert!(!cache.lines.contains_key(&1));
    }
}
