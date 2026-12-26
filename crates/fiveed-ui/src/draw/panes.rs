//! Pane painting: file bars, code text, selection/cursor painting.
use super::super::*;
use super::{Bar, Frame, gutter, keep_visible, markers};
use crate::chrome;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};
use std::borrow::Cow;

/// The visible ASCII, tab-free prefix of a plain row, bounded to the columns
/// that can be drawn so a giant line is never copied or scanned whole.
fn plain_row_prefix<'a>(b: &'a Buffer, row: &wrap::Row, cols: usize) -> Option<Cow<'a, [u8]>> {
    let room = cols.saturating_sub(row.indent);
    let end = row.skip.saturating_add(room).min(row.end);
    if end <= row.skip {
        return Some(Cow::Borrowed(&[]));
    }
    let cow = b.slice(row.skip..end);
    let bytes = cow.as_ref();
    (bytes.is_ascii() && !bytes.contains(&b'\t')).then_some(cow)
}

pub(super) fn draw(
    ctx: &mut ViewContext<'_>,
    i: usize,
    r: &mut Renderer,
    frame: &Frame,
    wrap_scratch: &mut wrap::Scratch,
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
    let Some(area) = pane.rect else {
        debug_assert!(false, "pane drawn before layout arranged its rect");
        ctx.panes[i] = pane;
        return None;
    };
    let rounding = r.cell * roundness / 100;
    let active = i == ctx.active;
    let x = area.x;
    let width = area.w;
    let top = area.y;
    // Notepad-like editor panes reserve a one-line explainer strip above the status bar.
    let notepad_strip = deck && ctx.session.notepad && ctx.agents.session(i).is_none();
    let bottom = top + area.h
        - metrics::STATUS_BAR_H
        - if notepad_strip {
            metrics::NOTEPAD_STRIP_H
        } else {
            0
        };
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
    let wrap::Scratch {
        rows: row_buf,
        visual,
    } = wrap_scratch;
    let (row, sub, visual_col) = shape.locate_into(v.cursor, row_buf);
    let col = column(b, b.start(row), v.cursor, ctx.view.tab);
    let mut first = (pane.top.min(b.line_count() - 1), 0);
    shape.rows_into(first.0, row_buf);
    first.1 = pane.sub.min(row_buf.len().saturating_sub(1));
    if !pane.scrolled {
        shape.keep_visible(&mut first, row, sub, rows);
    }
    (pane.top, pane.sub) = first;
    if wrapping {
        pane.left = 0
    } else {
        keep_visible(&mut pane.left, visual_col, cols);
    }
    visual.clear();
    let (mut n, mut skip) = first;
    while visual.len() < rows && n < b.line_count() {
        shape.rows_into(n, row_buf);
        for (k, row) in row_buf.iter().copied().enumerate().skip(skip) {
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
        // The pane card surface through the SDF shader; the rim is painted after the bars.
        r.clip = Rect::new(x, top, width, area.h);
        r.rounded(r.clip, palette.panel, metrics::PANE_RADIUS);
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
            // The pane card is already the panel colour; the hairline separates the strip.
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
            !deck,
        );
        if deck {
            let wave = Rect::new(
                x,
                bottom - metrics::HINT_WAVE_H,
                width,
                metrics::HINT_WAVE_H,
            );
            wave_snapshot(r, wave, palette);
        }
        ctx.panes[i] = pane;
        return deck.then_some((i, area, pane.hide_bar, None));
    }
    let deck_bar = if deck {
        Some((i, area, pane.hide_bar, Some((b.line_count(), row, col))))
    } else {
        if !pane.hide_bar {
            let file_y = top + metrics::FILE_BAR_TEXT_Y;
            let label = format!("{}{}", f.label, if b.is_dirty() { " *" } else { "" });
            let ink = if active { ink } else { dim };
            let end = r.text(x + metrics::FILE_BAR_PAD_X, file_y, &label, ink, true);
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
                let kind_x = x + width - metrics::FILE_BAR_KIND_OFFSET;
                r.text(kind_x, file_y, "C++", dim, true);
            }
        }
        r.rect(Rect::new(x, bottom, width, metrics::STATUS_BAR_H), bar);
        let status_y = bottom + metrics::STATUS_TEXT_Y;
        if active {
            let mode = Rect::new(x, bottom, metrics::STATUS_MODE_W, metrics::STATUS_BAR_H);
            r.rect(mode, pop);
            let mode_x = x + metrics::STATUS_MODE_TEXT_X;
            r.text(mode_x, status_y, "5ED", back, true);
        }

        if Some(i) == follow
            && let Some((name, _)) = &ctx.agents.activity
        {
            let follow_x = x + metrics::STATUS_FOLLOW_X;
            let name = clean_limited(name, 1024);
            r.text(follow_x, status_y, &name, pop, true);
        }
        let text = format!(
            "{} LINES     LN {}    COL {}",
            b.line_count(),
            row + 1,
            col + 1
        );
        let px = x + width - metrics::STATUS_POSITION_OFFSET;
        r.text(px, status_y, &text, ink, true);
        None
    };
    if let Some(scroll) = pane.scrollbar(b.line_count()) {
        r.rect(scroll.track, bar);
        r.rounded(scroll.thumb, if active { accent } else { dim }, 3);
    }
    r.clip = Rect::new(x, content_y, (width - track - 1).max(0), bottom - content_y);
    let markers = markers::jump_markers(ctx, pane.file, b, visual, rows);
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
                let y = content_y + visible as i32 * r.height;
                let line = Rect::new(x + offset, y, width - offset, r.height);
                r.rect(line, palette.cursor_line)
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
    let mut number_buf = String::with_capacity(8);
    for (visible, &(n, k, vrow)) in visual.iter().enumerate() {
        let y = content_y + visible as i32 * r.height;
        if ctx.view.numbers && k == 0 {
            let current = n == row && active;
            number_buf.clear();
            use std::fmt::Write as _;
            let _ = write!(&mut number_buf, "{}", n + 1);
            r.text(
                x + offset - 17 - number_buf.len() as i32 * r.cell,
                y,
                &number_buf,
                if current { pop } else { dim },
                false,
            );
            r.rect(
                Rect::new(x + offset - 10, y, 1, r.height),
                if current { pop } else { margin },
            );
            if current {
                // The active pane's gutter marker: a 4 px mint bar left of the cursor line number.
                r.rect(Rect::new(x + 2, y, 4, r.height), pop);
            }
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
            let wrap_x = x + offset + (cols - 1) as i32 * r.cell;
            r.text(wrap_x, y, "\\", ghost, false);
        }
        let has_matching = !matching.is_empty();
        let has_tokens = replay.is_none() && f.indexed == Some(b.revision());
        let mark = v.mark;
        let plain_row = !(ctx.session.notepad
            || replay.is_some()
            || f.whitespace
            || has_matching
            || pane.left != 0
            || (v.cursor >= vrow.start && v.cursor <= vrow.end)
            || mark.is_some_and(|m| m >= vrow.start && m <= vrow.end));
        if plain_row && let Some(prefix) = plain_row_prefix(b, &vrow, cols) {
            let data = prefix.as_ref();
            if !data.is_empty() {
                let base = x + offset + vrow.indent as i32 * r.cell;
                let text = std::str::from_utf8(data).unwrap_or("");
                if !has_tokens {
                    r.text_run(base, y, text, ink);
                } else {
                    let mut token = f.syntax.tokens.partition_point(|t| t.end() <= vrow.skip);
                    let mut at = 0usize;
                    while at < data.len() {
                        let abs = vrow.skip + at;
                        while f.syntax.tokens.get(token).is_some_and(|t| t.end() <= abs) {
                            token += 1
                        }
                        let color = f
                            .syntax
                            .tokens
                            .get(token)
                            .and_then(|t| {
                                colors
                                    .iter()
                                    .find(|(k, _)| *k == t.kind().category())
                                    .map(|(_, c)| *c)
                            })
                            .unwrap_or(ink);
                        let end = f
                            .syntax
                            .tokens
                            .get(token)
                            .map_or(data.len(), |t| {
                                t.end().min(vrow.skip + data.len()) - vrow.skip
                            })
                            .max(at + 1)
                            .min(data.len());
                        r.text_run(base + at as i32 * r.cell, y, &text[at..end], color);
                        at = end;
                    }
                }
            }
            continue;
        }
        let mut token = f.syntax.tokens.partition_point(|t| t.end() <= vrow.skip);
        // Blanks hidden by virtual indentation draw at the first cell.
        let hidden = vrow.start..vrow.skip;
        let selection = v.selection();
        // Consecutive plain ASCII cells with the same colour are drawn as one run.
        let mut run = String::new();
        let mut run_left = 0;
        let mut run_color = 0;
        let mut run_end_col = 0usize;
        macro_rules! flush_run {
            () => {
                if !run.is_empty() {
                    r.text_run(run_left, y, &run, run_color);
                    run.clear();
                }
            };
        }
        for (pos, at) in shape.cells_from(&vrow, pane.left) {
            if pos == vrow.end && vrow.wrapped {
                flush_run!();
                break;
            }
            if at < pane.left {
                continue;
            }
            if at >= pane.left + cols {
                flush_run!();
                break;
            }
            let left = x + offset + (at - pane.left) as i32 * r.cell;
            let at_first = pos == vrow.skip;
            let cursor = pos == v.cursor || (at_first && hidden.contains(&v.cursor));
            let marked = mark.is_some_and(|m| m == pos || (at_first && hidden.contains(&m)));
            let selected = selection.as_ref().is_some_and(|s| s.contains(&pos));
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
                flush_run!();
                r.text(left + 12, y, &rp.name, pop, true);
            }
            if pos >= vrow.end {
                flush_run!();
                break;
            }
            let byte = b.byte(pos);
            if byte == Some(b'\t') {
                flush_run!();
                if f.whitespace {
                    r.text(left, y, "→", dim, false);
                }
            } else {
                let mut foreground = ink;
                if replay.is_none() && f.indexed == Some(b.revision()) {
                    while f.syntax.tokens.get(token).is_some_and(|t| t.end() <= pos) {
                        token += 1
                    }
                    if let Some(t) = f.syntax.tokens.get(token)
                        && let Some((_, color)) =
                            colors.iter().find(|(k, _)| *k == t.kind().category())
                    {
                        foreground = *color
                    }
                }
                if has_matching && let Some(c) = matching.get(&pos) {
                    foreground = *c
                }
                let plain = replay.is_none()
                    && !ctx.session.notepad
                    && !cursor
                    && !marked
                    && byte.is_some_and(|c| {
                        (0x21..=0x7e).contains(&c) || (c == b' ' && !f.whitespace)
                    });
                if let (true, Some(byte)) = (plain, byte) {
                    let c = char::from(byte);
                    if !run.is_empty() && foreground == run_color && at == run_end_col {
                        run.push(c);
                        run_end_col += 1;
                        continue;
                    }
                    flush_run!();
                    run_left = left;
                    run_color = foreground;
                    run_end_col = at + 1;
                    run.push(c);
                    continue;
                }
                flush_run!();
                if f.whitespace && byte == Some(b' ') {
                    r.text(left, y, "·", dim, false);
                }
                let next = b.next(pos);
                let bytes = b.slice(pos..next);
                let glyph = std::str::from_utf8(&bytes).unwrap_or("\u{fffd}");
                let color = if ctx.session.notepad && selected {
                    selected_ink
                } else if active && cursor && !ctx.session.notepad && cursor_shape == 0 {
                    at_cursor
                } else {
                    foreground
                };
                r.text(left, y, glyph, color, false);
            }
            if replay.is_some_and(|r| r.deleting(pos)) {
                r.rect(Rect::new(left, y + r.height / 2, r.cell, 1), 0xffff7c78)
            }
        }
        flush_run!();
    }
    ctx.panes[i] = pane;
    deck_bar
}

/// The pink stop of the rework palette (the palette has no separate field for it).
const PINK: u32 = 0xffff87c2;

/// Mint -> sky -> lavender -> pink along `t` (0..1).
fn iridescent(palette: &Palette, t: f32) -> u32 {
    let stops = [palette.pop, palette.preproc, palette.keyword, PINK];
    let s = (t.clamp(0., 1.) * 3.0).min(3.0);
    let i = (s.floor() as usize).min(2);
    chrome::mix(stops[i], stops[i + 1], s - i as f32)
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

/// A focused panel's 1 px rim (the active pane and the git panel): the rounded outline
/// through the SDF shader, clipped to a grid of tiles so each tile samples the
/// mint -> sky -> lavender -> pink diagonal once.
/// Interior tiles are skipped; the outline band only lights pixels along the boundary.
pub(crate) fn rim_framed(r: &mut Renderer, rect: Rect, rad: i32, palette: &Palette, screen: Rect) {
    let cols = 64;
    let rows = 8;
    let right = rect.x + rect.w;
    let bottom = rect.y + rect.h;
    for row in 0..rows {
        let y0 = rect.y + rect.h * row / rows;
        let y1 = rect.y + rect.h * (row + 1) / rows;
        for col in 0..cols {
            let x0 = rect.x + rect.w * col / cols;
            let x1 = rect.x + rect.w * (col + 1) / cols;
            let interior =
                x0 >= rect.x + rad && x1 <= right - rad && y0 >= rect.y + rad && y1 <= bottom - rad;
            if interior {
                continue;
            }
            let tile = Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(screen);
            if tile.w <= 0 || tile.h <= 0 {
                continue;
            }
            r.clip = tile;
            let color = iridescent(palette, diagonal(rect, (x0 + x1) / 2, (y0 + y1) / 2));
            r.outline(rect, color, rad, 1);
        }
    }
    r.clip = screen;
}

/// Paint the framed pane outlines after their bars are drawn: a hairline ring on every
/// pane and the active pane's iridescent 1 px rim, both anti-aliased by the SDF shader so
/// the rounded corners stay smooth. A pane covered by the framed lister is skipped.
pub(super) fn finish_framed(
    r: &mut Renderer,
    panes: &[Pane],
    active: usize,
    covered: Option<usize>,
    palette: &Palette,
    screen: Rect,
) {
    let saved = r.clip;
    for (i, pane) in panes.iter().enumerate() {
        let Some(rect) = pane.rect else { continue };
        if Some(i) == covered {
            continue;
        }
        let rad = metrics::PANE_RADIUS.min(rect.w.min(rect.h) / 2).max(0);
        if i == active && rad > 0 {
            rim_framed(r, rect, rad, palette, screen);
        } else {
            r.clip = screen;
            r.outline(rect, palette.margin, rad, 1);
        }
    }
    r.clip = saved;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_row_prefix_is_bounded_to_the_visible_columns() {
        let bytes = vec![b'x'; 8 << 20];
        let b = Buffer::new(bytes.clone());
        let row = wrap::Row {
            start: 0,
            skip: 0,
            end: bytes.len(),
            indent: 0,
            wrapped: false,
        };
        let started = std::time::Instant::now();
        let prefix = plain_row_prefix(&b, &row, 80).expect("ascii plain row");
        assert_eq!(prefix.len(), 80);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        // A tab right after the visible prefix does not force a slow path.
        let mut tabbed = bytes;
        tabbed[80] = b'\t';
        let b = Buffer::new(tabbed);
        assert_eq!(plain_row_prefix(&b, &row, 80).unwrap().len(), 80);
        // A tab or non-ASCII byte inside the visible window falls back.
        let b = Buffer::new(vec![b'x'; 10]);
        let row = wrap::Row {
            start: 0,
            skip: 0,
            end: 10,
            indent: 0,
            wrapped: false,
        };
        let mut with_tab = vec![b'x'; 10];
        with_tab[3] = b'\t';
        assert!(plain_row_prefix(&Buffer::new(with_tab), &row, 8).is_none());
        let mut non_ascii = vec![b'x'; 10];
        non_ascii[3] = 0xc3;
        assert!(plain_row_prefix(&Buffer::new(non_ascii), &row, 8).is_none());
        let indented = wrap::Row { indent: 20, ..row };
        assert_eq!(plain_row_prefix(&b, &indented, 8).unwrap().len(), 0);
    }
}
