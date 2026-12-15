//! Pane painting: file bars, code text, selection/cursor painting.
use super::super::*;
use super::{Bar, Frame, gutter, keep_visible, markers};
use fiveed_render::{Rect, Renderer};

pub(super) fn draw(
    ctx: &mut ViewContext<'_>,
    i: usize,
    r: &mut Renderer,
    frame: &Frame,
) -> Option<Bar> {
    let palette = frame.palette;
    let back = palette.back;
    let bar = palette.bar;
    let margin = palette.margin;
    let ink = palette.ink;
    let dim = palette.dim;
    let selected_ink = palette.selected_ink;
    let accent = palette.accent;
    let cursor_color = palette.cursor;
    let mark_color = palette.mark;
    let at_cursor = palette.at_cursor;
    let pop = palette.pop;
    let select = palette.select;
    let ghost = palette.ghost;
    let deck = frame.deck;
    let follow = frame.follow;
    let query_height = frame.query_height;
    let cursor_style = frame.cursor_style;
    let cursor_shape = frame.cursor_shape;
    let roundness = frame.roundness;
    let stroke = frame.stroke;
    let colors = &frame.colors;
    let mut pane = ctx.panes[i];
    let size = ctx.files[pane.file].font_size.unwrap_or(ctx.font_size);
    if let Err(e) = r.code_size(size) {
        ctx.session.message = e;
    }
    pane.metrics = Some((r.cell, r.height));
    let rounding = r.cell * roundness / 100;
    let area = pane.rect.unwrap();
    let active = i == ctx.active;
    let x = area.x;
    let width = area.w;
    let top = area.y;
    let bottom = top + area.h - metrics::STATUS_BAR_H;
    let content_y = top + pane.inset() + if active { query_height } else { 0 };
    let rows = ((bottom - content_y) / r.height).max(1) as usize;
    if width < 4 || bottom <= content_y {
        ctx.panes[i] = pane;
        return None;
    }
    let f = &ctx.files[pane.file];
    let replay = ctx.replay.as_ref().filter(|r| {
        Some(i) == follow && r.file == pane.file && r.revision == f.doc.buffer.revision()
    });
    let b = replay.map_or(&f.doc.buffer, |r| &r.image);
    let v = replay.map_or(f.views[i], |r| View {
        cursor: r.cursor,
        mark: None,
    });
    let offset = gutter(ctx.view.numbers, b, r.cell);
    let track = if pane.show_scrollbar {
        layout::TRACK
    } else {
        0
    };
    let cols = ((width - track - offset) / r.cell).max(1) as usize;
    if active {
        ctx.session.cols = cols;
        ctx.session.rows = rows;
    }
    pane.cols = cols;
    let wrapping = f.wraps(ctx.view.wrap_code, ctx.view.wrap_output);
    let shape = if replay.is_some() {
        wrap::Shape {
            b,
            tab: ctx.view.tab,
            width: wrapping.then_some(cols.max(2)),
            indents: None,
            tokens: &[],
            regular: ctx.view.regular_indent,
        }
    } else {
        f.shape(wrapping, cols, ctx.view.tab, ctx.view.regular_indent)
    };
    let (row, sub, visual_col) = shape.locate(v.cursor);
    let col = column(b, b.start(row), v.cursor, ctx.view.tab);
    let mut first = (pane.top.min(b.line_count() - 1), 0);
    first.1 = pane.sub.min(shape.rows(first.0).len() - 1);
    if !pane.scrolled {
        shape.keep_visible(&mut first, row, sub, rows);
    }
    (pane.top, pane.sub) = first;
    if wrapping {
        pane.left = 0
    } else {
        keep_visible(&mut pane.left, visual_col, cols);
    }
    let mut visual = Vec::with_capacity(rows);
    let (mut n, mut skip) = first;
    while visual.len() < rows && n < b.line_count() {
        let line_rows = shape.rows(n);
        for (k, row) in line_rows.into_iter().enumerate().skip(skip) {
            if visual.len() == rows {
                break;
            }
            visual.push((n, k, row));
        }
        n += 1;
        skip = 0;
    }
    let index_of = |line: usize| visual.partition_point(|(l, _, _)| *l < line);
    r.clip = Rect::new(x, top, width - 1, area.h - 1);
    r.rect(r.clip, back);
    if !pane.hide_bar {
        r.rect(Rect::new(x, top, width, metrics::FILE_BAR_H), margin);
        r.rect(Rect::new(x, top + 1, width, metrics::FILE_BAR_H - 2), bar);
    }
    if ctx.agents.session(i).is_some() {
        r.rect(Rect::new(x, bottom, width, metrics::STATUS_BAR_H), bar);
        agents::draw(
            ctx.agents,
            i,
            r,
            Rect::new(x + 8, content_y, width - 16, bottom - content_y),
            active,
            [back, ink, accent, pop, select, selected_ink],
        );
        ctx.panes[i] = pane;
        return deck.then_some((i, area, pane.hide_bar, None));
    }
    let deck_bar = if deck {
        Some((i, area, pane.hide_bar, Some((b.line_count(), row, col))))
    } else {
        if !pane.hide_bar {
            let end = r.text(
                x + metrics::FILE_BAR_PAD_X,
                top + metrics::FILE_BAR_TEXT_Y,
                &format!("{}{}", f.label, if b.is_dirty() { " *" } else { "" }),
                if active { ink } else { dim },
                true,
            );
            if active {
                r.rect(
                    Rect::new(
                        x,
                        top + metrics::FILE_BAR_H - metrics::RULE_H,
                        end - x + metrics::FILE_BAR_PAD_X,
                        metrics::RULE_H,
                    ),
                    accent,
                )
            }
            if f.code {
                r.text(
                    x + width - metrics::FILE_BAR_KIND_OFFSET,
                    top + metrics::FILE_BAR_TEXT_Y,
                    "C++",
                    dim,
                    true,
                );
            }
        }
        r.rect(Rect::new(x, bottom, width, metrics::STATUS_BAR_H), bar);
        if active {
            r.rect(
                Rect::new(x, bottom, metrics::STATUS_MODE_W, metrics::STATUS_BAR_H),
                pop,
            );
            r.text(
                x + metrics::STATUS_MODE_TEXT_X,
                bottom + metrics::STATUS_TEXT_Y,
                "5ED",
                back,
                true,
            );
        }

        if Some(i) == follow
            && let Some((name, _)) = &ctx.agents.activity
        {
            r.text(
                x + metrics::STATUS_FOLLOW_X,
                bottom + metrics::STATUS_TEXT_Y,
                name,
                pop,
                true,
            );
        }
        r.text(
            x + width - metrics::STATUS_POSITION_OFFSET,
            bottom + metrics::STATUS_TEXT_Y,
            &format!(
                "{} LINES     LN {}    COL {}",
                b.line_count(),
                row + 1,
                col + 1
            ),
            ink,
            true,
        );
        None
    };
    if let Some(scroll) = pane.scrollbar(b.line_count()) {
        r.rect(scroll.track, bar);
        r.rounded(scroll.thumb, if active { accent } else { dim }, 3);
    }
    r.clip = Rect::new(x, content_y, (width - track - 1).max(0), bottom - content_y);
    let markers = markers::jump_markers(ctx, pane.file, b, &visual, rows, &index_of);
    let matching = markers::scopes(
        f,
        b,
        v,
        r,
        frame,
        markers::ScopeArea {
            x,
            offset,
            content_y,
            width,
            live: replay.is_none(),
            braces: ctx.view.highlight_scopes,
            parens: ctx.view.highlight_parens,
        },
        &index_of,
    );
    // The cursor line and the active cursor go under all text, so a moving cursor never
    // hides a character.
    if active && ctx.view.highlight_line {
        for (visible, &(n, _, _)) in visual.iter().enumerate() {
            if n == row {
                r.rect(
                    Rect::new(
                        x + offset,
                        content_y + visible as i32 * r.height,
                        width - offset,
                        r.height,
                    ),
                    palette.cursor_line,
                )
            }
        }
    }
    if active
        && !ctx.session.notepad
        && let Some(n) = visual.iter().position(|&(l, k, _)| l == row && k == sub)
        && (pane.left..pane.left + cols).contains(&visual_col)
    {
        let left = x + offset + (visual_col - pane.left) as i32 * r.cell;
        let cell = Rect::new(left, content_y + n as i32 * r.height, r.cell, r.height);
        let place = (i, v.cursor);
        (ctx.cursors).draw(r, cursor_style, place, cell, (cursor_color, rounding));
    }
    for (visible, &(n, k, vrow)) in visual.iter().enumerate() {
        let y = content_y + visible as i32 * r.height;
        if ctx.view.numbers && k == 0 {
            let number = (n + 1).to_string();
            r.text(
                x + offset - 17 - number.len() as i32 * r.cell,
                y,
                &number,
                if n == row && active { accent } else { dim },
                false,
            );
            r.rect(
                Rect::new(x + offset - 10, y, 1, r.height),
                if n == row && active { accent } else { margin },
            );
        }
        if let Some(severity) = markers[visible] {
            let color = match severity {
                fiveed_project::Severity::Error => 0xffff7c78,
                fiveed_project::Severity::Warning => accent,
                _ => dim,
            };
            r.rect(Rect::new(x + 2, y, 4, r.height), color);
        }
        if ctx.view.numbers && k > 0 {
            r.rect(Rect::new(x + offset - 10, y, 1, r.height), margin);
        }
        if vrow.wrapped && cols > 1 {
            r.text(
                x + offset + (cols - 1) as i32 * r.cell,
                y,
                "\\",
                ghost,
                false,
            );
        }
        let mut token = f.syntax.tokens.partition_point(|t| t.end <= vrow.skip);
        // Blanks hidden by virtual indentation draw at the first cell.
        let hidden = vrow.start..vrow.skip;
        for (pos, at) in shape.cells(&vrow) {
            if pos == vrow.end && vrow.wrapped {
                break;
            }
            if at < pane.left {
                continue;
            }
            if at >= pane.left + cols {
                break;
            }
            let left = x + offset + (at - pane.left) as i32 * r.cell;
            let at_first = pos == vrow.skip;
            let cursor = pos == v.cursor || (at_first && hidden.contains(&v.cursor));
            let marked = v
                .mark
                .is_some_and(|m| m == pos || (at_first && hidden.contains(&m)));
            let selected = v.selection().is_some_and(|s| s.contains(&pos));
            if ctx.session.notepad {
                if selected {
                    r.rect(Rect::new(left, y, r.cell, r.height), select)
                }
                if cursor {
                    r.rect(Rect::new(left, y, 1, r.height), cursor_color)
                }
            } else {
                // As 5ed: the mark and an inactive cursor are outlines and the range
                // between cursor and mark is not filled.
                let cell = Rect::new(left, y, r.cell, r.height);
                if marked {
                    r.outline(cell, mark_color, rounding, stroke)
                }
                if cursor && !active {
                    r.outline(cell, cursor_color, rounding, stroke)
                }
            }
            if cursor && let Some(rp) = replay {
                r.text(left + 12, y, &rp.name, pop, true);
            }
            if pos >= vrow.end {
                break;
            }
            let next = b.next(pos);
            if b.byte(pos) == Some(b'\t') {
                if f.whitespace {
                    r.text(left, y, "→", dim, false);
                }
            } else {
                let mut foreground = ink;
                if replay.is_none() && f.indexed == Some(b.revision()) {
                    while f.syntax.tokens.get(token).is_some_and(|t| t.end <= pos) {
                        token += 1
                    }
                    if let Some(t) = f.syntax.tokens.get(token)
                        && let Some((_, color)) =
                            colors.iter().find(|(k, _)| *k == t.kind.category())
                    {
                        foreground = *color
                    }
                }
                if let Some(c) = matching.get(&pos) {
                    foreground = *c
                }
                if f.whitespace && b.byte(pos) == Some(b' ') {
                    r.text(left, y, "·", dim, false);
                }
                let bytes = b.slice(pos..next);
                let glyph = std::str::from_utf8(&bytes).unwrap_or("�");
                r.text(
                    left,
                    y,
                    glyph,
                    if ctx.session.notepad && selected {
                        selected_ink
                    } else if active && cursor && !ctx.session.notepad && cursor_shape == 0 {
                        at_cursor
                    } else {
                        foreground
                    },
                    false,
                );
            }
            if replay.is_some_and(|r| r.deleting(pos)) {
                r.rect(Rect::new(left, y + r.height / 2, r.cell, 1), 0xffff7c78)
            }
        }
    }
    ctx.panes[i] = pane;
    deck_bar
}
