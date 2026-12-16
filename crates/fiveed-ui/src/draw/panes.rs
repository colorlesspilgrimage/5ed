//! Pane painting: file bars, code text, selection/cursor painting.
use super::super::*;
use super::{Bar, Frame, gutter, keep_visible, markers};
use crate::chrome;
use crate::palette::Palette;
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
    if deck {
        // The pane card surface; corners are rounded and the active rim painted after the bars.
        r.clip = Rect::new(x, top, width, area.h);
        r.rect(r.clip, palette.panel);
    } else {
        r.clip = Rect::new(x, top, width - 1, area.h - 1);
        r.rect(r.clip, back);
        if !pane.hide_bar {
            r.rect(Rect::new(x, top, width, metrics::FILE_BAR_H), margin);
            r.rect(Rect::new(x, top + 1, width, metrics::FILE_BAR_H - 2), bar);
        }
    }
    if ctx.agents.session(i).is_some() {
        if deck {
            r.rect(
                Rect::new(x, bottom, width, metrics::STATUS_BAR_H),
                palette.panel,
            );
            r.rect(Rect::new(x, bottom, width, metrics::HAIRLINE_H), margin);
        } else {
            r.rect(Rect::new(x, bottom, width, metrics::STATUS_BAR_H), bar);
        }
        agents::draw(
            ctx.agents,
            i,
            r,
            Rect::new(x + 8, content_y, width - 16, bottom - content_y),
            active,
            if deck {
                [palette.panel, ink, accent, pop, select, selected_ink]
            } else {
                [back, ink, accent, pop, select, selected_ink]
            },
        );
        if deck {
            wave_snapshot(
                r,
                Rect::new(
                    x,
                    bottom - metrics::HINT_WAVE_H,
                    width,
                    metrics::HINT_WAVE_H,
                ),
                palette,
            );
        }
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

/// The pink stop of the rework palette (the palette has no separate field for it).
const PINK: u32 = 0xffff87c2;

fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        ((x + (y - x) * t).round().clamp(0., 255.)) as u32
    };
    0xff00_0000 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Mint -> sky -> lavender -> pink along `t` (0..1).
fn iridescent(palette: &Palette, t: f32) -> u32 {
    let stops = [palette.pop, palette.preproc, palette.keyword, PINK];
    let s = (t.clamp(0., 1.) * 3.0).min(3.0);
    let i = (s.floor() as usize).min(2);
    lerp_color(stops[i], stops[i + 1], s - i as f32)
}

fn diagonal(rect: Rect, x: i32, y: i32) -> f32 {
    let u = (x - rect.x) as f32 / rect.w.max(1) as f32;
    let v = (y - rect.y) as f32 / rect.h.max(1) as f32;
    ((u + v) * 0.5).clamp(0., 1.)
}

/// A static, non-animated snapshot of the dithered equalizer along the bottom of the
/// agent pane: tiny 3 px cells, a hill envelope, mint -> pink gradient and faded edges.
fn wave_snapshot(r: &mut Renderer, band: Rect, palette: &Palette) {
    if band.w < 30 || band.h < 8 {
        return;
    }
    let saved = r.clip;
    r.clip = band.intersect(saved);
    let max_cols = 46;
    let pitch = 5;
    let cols = ((band.w - 32 + 2) / pitch).clamp(6, max_cols);
    let total_w = cols * pitch - 2;
    let start_x = band.x + (band.w - total_w) / 2;
    let rows = 5;
    let cell = 3;
    let vpitch = 4;
    let bottom = band.y + band.h;
    for c in 0..cols {
        let u = if cols <= 1 {
            0.5
        } else {
            c as f32 / (cols - 1) as f32
        };
        let env = (std::f32::consts::PI * u).sin().clamp(0., 1.).powf(0.9);
        let t = 1.1;
        let wave = 0.55 + 0.45 * (t * 2.0 + u * 9.0).sin() * (t * 0.85 + u * 2.6).sin();
        let h = (0.06 + env * 0.85 * wave * rows as f32)
            .round()
            .clamp(0., rows as f32) as i32;
        let edge = ((c as f32 / (cols as f32 * 0.16))
            .min((cols - 1 - c) as f32 / (cols as f32 * 0.16)))
        .clamp(0., 1.);
        if edge <= 0.01 {
            continue;
        }
        let color = iridescent(palette, u);
        let x = start_x + c * pitch;
        for row in 0..rows {
            let on = row < h;
            let alpha = if on { edge } else { 0.10 * edge };
            let y = bottom - cell - row * vpitch;
            r.rect(Rect::new(x, y, cell, cell), chrome::alpha(color, alpha));
        }
    }
    r.clip = saved;
}

/// A 1 px gradient run along a straight edge of the active rim.
fn rim_edge(
    r: &mut Renderer,
    rect: Rect,
    horizontal: bool,
    start: i32,
    fixed: i32,
    len: i32,
    palette: &Palette,
) {
    if len <= 0 {
        return;
    }
    let mut done = 0;
    while done < len {
        let n = (len - done).min(4);
        let (x, y) = if horizontal {
            (start + done, fixed)
        } else {
            (fixed, start + done)
        };
        let mx = if horizontal { x + n / 2 } else { x };
        let my = if horizontal { y } else { y + n / 2 };
        r.rect(
            Rect::new(
                x,
                y,
                if horizontal { n } else { 1 },
                if horizontal { 1 } else { n },
            ),
            iridescent(palette, diagonal(rect, mx, my)),
        );
        done += n;
    }
}

/// Rasterise one rounded corner: trim the outside with the ground and stroke the
/// 1 px rim (iridescent on the active pane, a hairline on the others).
#[allow(clippy::too_many_arguments)]
fn rounded_corner(
    r: &mut Renderer,
    rect: Rect,
    rad: i32,
    sx: i32,
    sy: i32,
    palette: &Palette,
    active: bool,
) {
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
            let color = if active {
                iridescent(palette, diagonal(rect, px, py))
            } else {
                palette.margin
            };
            r.rect(Rect::new(px, py, 1, 1), color);
        }
    }
}

/// Finish the framed panes after their bars are drawn: round the corners onto the
/// ground and paint the active pane's iridescent 1 px rim (hairline on the others).
pub(super) fn finish_framed(
    r: &mut Renderer,
    panes: &[Pane],
    active: usize,
    covered: Option<usize>,
    palette: &Palette,
    screen: Rect,
) {
    let saved = r.clip;
    r.clip = screen;
    for (i, pane) in panes.iter().enumerate() {
        let Some(rect) = pane.rect else { continue };
        if Some(i) == covered {
            // The framed lister paints the pane's interior with the ground but
            // leaves the outer 1 px ring; clear it so no stray frame remains.
            r.rect(Rect::new(rect.x, rect.y, rect.w, 1), palette.back);
            r.rect(
                Rect::new(rect.x, rect.y + rect.h - 1, rect.w, 1),
                palette.back,
            );
            r.rect(Rect::new(rect.x, rect.y, 1, rect.h), palette.back);
            r.rect(
                Rect::new(rect.x + rect.w - 1, rect.y, 1, rect.h),
                palette.back,
            );
            continue;
        }
        let rad = metrics::PANE_RADIUS.min(rect.w.min(rect.h) / 2).max(0);
        if rad <= 0 {
            continue;
        }
        let hot = i == active;
        for &(sx, sy) in &[(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            rounded_corner(r, rect, rad, sx, sy, palette, hot);
        }
        let top = rect.y;
        let bottom = rect.y + rect.h - 1;
        let left = rect.x;
        let right = rect.x + rect.w - 1;
        let span_w = rect.w - rad * 2;
        let span_h = rect.h - rad * 2;
        if hot {
            rim_edge(r, rect, true, rect.x + rad, top, span_w, palette);
            rim_edge(r, rect, true, rect.x + rad, bottom, span_w, palette);
            rim_edge(r, rect, false, rect.y + rad, left, span_h, palette);
            rim_edge(r, rect, false, rect.y + rad, right, span_h, palette);
        } else {
            let ink = palette.margin;
            if span_w > 0 {
                r.rect(Rect::new(rect.x + rad, top, span_w, 1), ink);
                r.rect(Rect::new(rect.x + rad, bottom, span_w, 1), ink);
            }
            if span_h > 0 {
                r.rect(Rect::new(left, rect.y + rad, 1, span_h), ink);
                r.rect(Rect::new(right, rect.y + rad, 1, span_h), ink);
            }
        }
    }
    r.clip = saved;
}
