use super::*;
use fiveed_render::{Rect, Renderer};
use fiveed_syntax::Category;
pub(super) fn gutter(numbers: bool, b: &Buffer, cell: i32) -> i32 {
    if numbers {
        (b.line_count().ilog10() as i32 + 1).max(2) * cell + metrics::GUTTER_RULE
    } else {
        metrics::GUTTER_MIN
    }
}
fn keep_visible(top: &mut usize, pos: usize, size: usize) {
    *top = (*top).min(pos).max((pos + 1).saturating_sub(size));
}
pub(super) struct Meter {
    start: std::time::Instant,
    frames: u32,
    fps: u32,
}
impl Meter {
    pub fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
            frames: 0,
            fps: 0,
        }
    }
    fn update(&mut self) -> String {
        self.frames += 1;
        let elapsed = self.start.elapsed().as_secs_f32();
        if elapsed >= 0.5 {
            self.fps = (self.frames as f32 / elapsed).round() as u32;
            self.frames = 0;
            self.start = std::time::Instant::now()
        }
        format!("{} FPS", self.fps)
    }
}
impl Editor {
    /// Queue geometry. The application calls Renderer::finish before presenting.
    pub fn draw(&mut self, r: &mut Renderer, w: i32, h: i32) {
        self.prepare_theme(r);
        let palette = self.palette();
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
        let cursor_style = cursor::Style::new(&self.theme);
        let cursor_shape = cursor_style.shape;
        let roundness = self.style("cursor_roundness", 0, 100) as i32;
        let stroke = self
            .style("mark_thickness", 1, 16)
            .min((r.cell / 2).max(0) as u32) as i32;
        r.begin(w, h, back);
        let screen = r.clip;
        let base_size = r.current_size();
        r.rect(screen, back);
        let deck = self.chrome_style().is_framed();
        if deck {
            self.draw_title_strip(r, Rect::new(0, 0, w, metrics::TITLE_STRIP_H), &palette);
        } else {
            r.rect(Rect::new(0, 0, w, metrics::TITLE_STRIP_H), bar);
            r.text(
                metrics::TITLE_LOGO_X,
                metrics::TITLE_TEXT_Y,
                "5ED",
                accent,
                false,
            );
            let heading = self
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
                    self.panes.len(),
                    self.files.iter().filter(|f| f.doc.path().is_some()).count()
                ),
                pop,
                true,
            );
        }
        if let Some(meter) = &mut self.fps {
            r.text(
                w - metrics::TITLE_FPS_OFFSET,
                metrics::TITLE_TEXT_Y,
                &meter.update(),
                accent,
                true,
            );
        }
        let footer = h - if self.hints || self.prompt.is_some() || !self.message.is_empty() {
            metrics::FOOTER_H
        } else {
            0
        };
        let build_height = if self.build.visible {
            (h / metrics::BUILD_DIVISOR).min(metrics::BUILD_MAX_H)
        } else {
            0
        };
        let area = Rect::new(
            0,
            metrics::TITLE_STRIP_H,
            w,
            (footer - build_height - metrics::TITLE_STRIP_H).max(0),
        );
        self.layout.arrange(&mut self.panes, area);
        r.rect(area, margin);
        let follow = self.agents.destination(self.panes.len());
        let colors = [
            (Category::Comment, palette.comment),
            (Category::LiteralString, palette.str_constant),
            (Category::Keyword, palette.keyword),
            (Category::LiteralInteger, palette.int_constant),
            (Category::LiteralFloat, palette.float_constant),
            (Category::Preprocessor, palette.preproc),
        ];
        // Command Deck bars, drawn once the panes no longer borrow the editor.
        let mut bars = vec![];
        self.cursors.frame(self.panes.len());
        let query_height = self.query_bar_height(r);
        let ghost = palette.ghost;
        self.refresh_indents();
        for (i, pane) in self.panes.iter_mut().enumerate() {
            let size = self.files[pane.file].font_size.unwrap_or(self.font_size);
            if let Err(e) = r.code_size(size) {
                self.message = e;
            }
            pane.metrics = Some((r.cell, r.height));
            let rounding = r.cell * roundness / 100;
            let area = pane.rect.unwrap();
            let active = i == self.active;
            let x = area.x;
            let width = area.w;
            let top = area.y;
            let bottom = top + area.h - metrics::STATUS_BAR_H;
            let content_y = top + pane.inset() + if active { query_height } else { 0 };
            let rows = ((bottom - content_y) / r.height).max(1) as usize;
            if width < 4 || bottom <= content_y {
                continue;
            }
            let f = &self.files[pane.file];
            let replay = self.replay.as_ref().filter(|r| {
                Some(i) == follow && r.file == pane.file && r.revision == f.doc.buffer.revision()
            });
            let b = replay.map_or(&f.doc.buffer, |r| &r.image);
            let v = replay.map_or(f.views[i], |r| View {
                cursor: r.cursor,
                mark: None,
            });
            let offset = gutter(self.numbers, b, r.cell);
            let track = if pane.show_scrollbar {
                layout::TRACK
            } else {
                0
            };
            let cols = ((width - track - offset) / r.cell).max(1) as usize;
            if active {
                self.cols = cols;
                self.rows = rows;
            }
            pane.cols = cols;
            let wrapping = f.wraps(self.wrap_code, self.wrap_output);
            let shape = if replay.is_some() {
                wrap::Shape {
                    b,
                    tab: self.tab,
                    width: wrapping.then_some(cols.max(2)),
                    indents: None,
                    tokens: &[],
                    regular: self.regular_indent,
                }
            } else {
                f.shape(wrapping, cols, self.tab, self.regular_indent)
            };
            let (row, sub, visual_col) = shape.locate(v.cursor);
            let col = column(b, b.start(row), v.cursor, self.tab);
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
            if self.agents.session(i).is_some() {
                r.rect(Rect::new(x, bottom, width, metrics::STATUS_BAR_H), bar);
                if deck {
                    bars.push((i, area, pane.hide_bar, None));
                }
                agents::draw(
                    &mut self.agents,
                    i,
                    r,
                    Rect::new(x + 8, content_y, width - 16, bottom - content_y),
                    active,
                    [back, ink, accent, pop, select, selected_ink],
                );
                continue;
            }
            if deck {
                bars.push((i, area, pane.hide_bar, Some((b.line_count(), row, col))));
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
                    && let Some((name, _)) = &self.agents.activity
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
            }
            if let Some(scroll) = pane.scrollbar(b.line_count()) {
                r.rect(scroll.track, bar);
                r.rounded(scroll.thumb, if active { accent } else { dim }, 3);
            }
            r.clip = Rect::new(x, content_y, (width - track - 1).max(0), bottom - content_y);
            let mut markers = vec![None; rows];
            let mut matching = std::collections::HashMap::new();
            if replay.is_none()
                && f.indexed == Some(b.revision())
                && (self.highlight_parens || self.highlight_scopes)
            {
                let mut nests = f.syntax.enclosing(v.cursor).collect::<Vec<_>>();
                nests.reverse();
                for (depth, nest) in nests.iter().enumerate() {
                    let end = nest.close.unwrap();
                    if nest.brace
                        && self.highlight_scopes
                        && let Some(color) = palette.back_cycle(depth)
                    {
                        let first = index_of(b.row(nest.open));
                        let after = index_of(b.row(end) + 1);
                        r.rect(
                            Rect::new(
                                x + offset,
                                content_y + first as i32 * r.height,
                                width - offset,
                                (after - first) as i32 * r.height,
                            ),
                            color,
                        )
                    } else if !nest.brace
                        && self.highlight_parens
                        && let Some(color) = palette.text_cycle(depth)
                    {
                        matching.insert(nest.open, color);
                        matching.insert(end, color);
                    }
                }
            }
            if let Some(slot) = self.jump_list
                && self.build.settings.flag(
                    if self.build.output == Some(slot) {
                        "use_error_highlight"
                    } else {
                        "use_jump_highlight"
                    },
                    true,
                )
            {
                for hit in &self.files[slot].list.hits {
                    if hit.target == Some(pane.file)
                        && let Some(anchor) = &hit.anchor
                        && let line = b.row(anchor.offset())
                        && let n = index_of(line)
                        && visual.get(n).is_some_and(|(l, _, _)| *l == line)
                    {
                        markers[n].get_or_insert(hit.severity);
                    }
                }
            }
            // The cursor line and the active cursor go under all text, so a moving cursor never
            // hides a character.
            if active && self.highlight_line {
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
                && !self.notepad
                && let Some(n) = visual.iter().position(|&(l, k, _)| l == row && k == sub)
                && (pane.left..pane.left + cols).contains(&visual_col)
            {
                let left = x + offset + (visual_col - pane.left) as i32 * r.cell;
                let cell = Rect::new(left, content_y + n as i32 * r.height, r.cell, r.height);
                let place = (i, v.cursor);
                (self.cursors).draw(r, cursor_style, place, cell, (cursor_color, rounding));
            }
            for (visible, &(n, k, vrow)) in visual.iter().enumerate() {
                let y = content_y + visible as i32 * r.height;
                if self.numbers && k == 0 {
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
                if self.numbers && k > 0 {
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
                    if self.notepad {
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
                            if self.notepad && selected {
                                selected_ink
                            } else if active && cursor && !self.notepad && cursor_shape == 0 {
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
        }
        if let Err(e) = r.code_size(base_size) {
            self.message = e;
        }
        for (i, area, hide_bar, position) in bars {
            let active = i == self.active;
            r.clip = Rect::new(area.x, area.y, area.w - 1, area.h - 1);
            if !hide_bar {
                self.draw_file_bar(
                    r,
                    i,
                    Rect::new(area.x, area.y, area.w, metrics::FILE_BAR_H),
                    active,
                    &palette,
                );
            }
            if let Some(position) = position {
                let activity = self.agents.activity.as_ref().filter(|_| Some(i) == follow);
                self.draw_status_bar(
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
                    &palette,
                );
            }
        }
        r.clip = screen;

        if self.build.visible
            && let Some(id) = self.build.output
        {
            let file = &self.files[id];
            let b = &file.doc.buffer;
            let top = footer - build_height;
            r.clip = Rect::new(0, top, w, build_height);
            r.rect(r.clip, back);
            r.rect(Rect::new(0, top, w, metrics::BUILD_BAR_H), bar);
            let color = match self.build.status.as_str() {
                "PASSED" => pop,
                "RUNNING" => accent,
                _ => 0xffff7c78,
            };
            r.text(
                metrics::BUILD_PAD_X,
                top + metrics::STATUS_TEXT_Y,
                &format!("{}    {}", file.label, self.build.status),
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
            r.clip = screen;
        }
        let prompt = self.prompt.is_some();
        if prompt {
            self.draw_menus(r, &palette);
        } else if !self.message.is_empty() {
            r.text(
                10,
                footer + metrics::HINT_TEXT_Y,
                &self.message,
                accent,
                false,
            );
        } else if self.hints && !deck {
            let mut x = 10;
            let hints = if self.agent_focused() {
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
        if self.hints && deck && (prompt || self.message.is_empty()) {
            self.draw_key_hints(r, Rect::new(0, footer, w, h - footer), &palette);
        }
        if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
            g.draw(r, w, footer, &palette)
        }
    }
}
