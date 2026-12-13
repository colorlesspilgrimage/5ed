use super::*;
use fiveed_render::{Rect, Renderer};
use fiveed_syntax::Category;
pub(super) fn gutter(numbers: bool, b: &Buffer, cell: i32) -> i32 {
    if numbers {
        (b.line_count().ilog10() as i32 + 1).max(2) * cell + 34
    } else {
        10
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
        let back = self.theme.number("defcolor_back").unwrap_or(0xff0d1215);
        r.begin(w, h, back);
        let screen = r.clip;
        let base_size = r.current_size();
        let bar = self.theme.number("defcolor_bar").unwrap_or(0xff151d21);
        let margin = self.theme.number("defcolor_margin").unwrap_or(0xff2a373c);
        let ink = self
            .theme
            .number("defcolor_text_default")
            .unwrap_or(0xffd6e8e3);
        let dim = self
            .theme
            .number("defcolor_line_numbers_text")
            .unwrap_or(0xff71868c);
        let selected_ink = self.theme.number("defcolor_at_highlight").unwrap_or(ink);
        let accent = self.theme.number("defcolor_base").unwrap_or(0xffffb454);
        let cursor_color = self.theme.color("defcolor_cursor", 0).unwrap_or(accent);
        let mark_color = self.theme.color("defcolor_mark", 0).unwrap_or(accent);
        let at_cursor = self.theme.color("defcolor_at_cursor", 0).unwrap_or(back);
        let cursor_shape = self.theme.number("style_cursor_shape").unwrap_or(0).min(2);
        let thickness = self
            .theme
            .number("style_cursor_width")
            .unwrap_or(2)
            .clamp(1, 8) as i32;
        let style = |name: &str, default: u32| {
            self.theme
                .number(&format!("style_{name}"))
                .or_else(|| self.build.settings.number(name))
                .unwrap_or(default)
        };
        let roundness = style("cursor_roundness", 0).min(100) as i32;
        let stroke = (style("mark_thickness", 1).min(16) as i32).min(r.cell / 2);
        let list_radius = 28 * style("list_roundness", 0).min(100) as i32 / 100;
        let pop = self.theme.number("defcolor_pop1").unwrap_or(0xff62e5b2);
        let select = self
            .theme
            .number("defcolor_highlight")
            .unwrap_or(0xff245447);
        r.rect(screen, back);
        r.rect(Rect::new(0, 0, w, 43), bar);
        r.text(12, 12, "5ED", accent, false);
        let heading = self
            .build
            .project
            .as_ref()
            .map_or("WORKSPACE", |p| p.name.as_str());
        r.text(58, 12, &format!("|   RUST   /   {heading}"), ink, true);
        r.text(
            w - 152,
            12,
            &format!(
                "{} PANELS   ·   {} FILES",
                self.panes.len(),
                self.files.iter().filter(|f| f.doc.path().is_some()).count()
            ),
            pop,
            true,
        );
        if let Some(meter) = &mut self.fps {
            r.text(w - 230, 12, &meter.update(), accent, true);
        }
        let footer = h - if self.hints || self.prompt.is_some() || !self.message.is_empty() {
            40
        } else {
            0
        };
        let build_height = if self.build.visible {
            (h / 3).min(260)
        } else {
            0
        };
        let area = Rect::new(0, 43, w, (footer - build_height - 43).max(0));
        self.layout.arrange(&mut self.panes, area);
        r.rect(area, margin);
        let follow = self.agents.destination(self.panes.len());
        let colors = [
            (Category::Comment, "defcolor_comment"),
            (Category::LiteralString, "defcolor_str_constant"),
            (Category::Keyword, "defcolor_keyword"),
            (Category::LiteralInteger, "defcolor_int_constant"),
            (Category::LiteralFloat, "defcolor_float_constant"),
            (Category::Preprocessor, "defcolor_preproc"),
        ]
        .map(|(kind, key)| (kind, self.theme.number(key).unwrap_or(ink)));
        let ghost = self.theme.number("defcolor_ghost_character").unwrap_or(dim);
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
            let bottom = top + area.h - 28;
            let content_y = top + pane.inset();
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
                r.rect(Rect::new(x, top, width, 36), margin);
                r.rect(Rect::new(x, top + 1, width, 34), bar);
            }
            if self.agents.session(i).is_some() {
                r.rect(Rect::new(x, bottom, width, 28), bar);
                agents::draw(
                    &mut self.agents,
                    i,
                    r,
                    Rect::new(x + 8, content_y, width - 16, bottom - content_y),
                    active,
                    [back, ink, accent, pop],
                );
                continue;
            }
            if !pane.hide_bar {
                let end = r.text(
                    x + 12,
                    top + 9,
                    &format!("{}{}", f.label, if b.is_dirty() { " *" } else { "" }),
                    if active { ink } else { dim },
                    true,
                );
                if active {
                    r.rect(Rect::new(x, top + 34, end - x + 12, 2), accent)
                }
                if f.code {
                    r.text(x + width - 44, top + 9, "C++", dim, true);
                }
            }
            r.rect(Rect::new(x, bottom, width, 28), bar);
            if active {
                r.rect(Rect::new(x, bottom, 46, 28), pop);
                r.text(x + 10, bottom + 5, "5ED", back, true);
            }
            if Some(i) == follow
                && let Some((name, _)) = &self.agents.activity
            {
                r.text(x + 85, bottom + 5, name, pop, true);
            }
            r.text(
                x + width - 175,
                bottom + 5,
                &format!(
                    "{} LINES     LN {}    COL {}",
                    b.line_count(),
                    row + 1,
                    col + 1
                ),
                ink,
                true,
            );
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
                        && let Some(color) = self.theme.color("defcolor_back_cycle", depth)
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
                        && let Some(color) = self.theme.color("defcolor_text_cycle", depth)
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
            for (visible, &(n, k, vrow)) in visual.iter().enumerate() {
                let y = content_y + visible as i32 * r.height;
                if active && n == row && self.highlight_line {
                    r.rect(
                        Rect::new(x + offset, y, width - offset, r.height),
                        self.theme
                            .number("defcolor_highlight_cursor_line")
                            .unwrap_or(bar),
                    )
                }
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
                        if cursor && active {
                            r.rect(Rect::new(left, y, 2, r.height), cursor_color)
                        }
                    } else if cursor && active {
                        match cursor_shape {
                            1 => r.rect(Rect::new(left, y, thickness, r.height), cursor_color),
                            2 => r.rect(
                                Rect::new(left, y + r.height - thickness, r.cell, thickness),
                                cursor_color,
                            ),
                            _ => r.rounded(
                                Rect::new(left, y, r.cell, r.height),
                                cursor_color,
                                rounding,
                            ),
                        }
                    } else if cursor || marked {
                        r.rounded(
                            Rect::new(left, y, r.cell, r.height),
                            if cursor { cursor_color } else { mark_color },
                            rounding,
                        );
                        r.rounded(
                            Rect::new(
                                left + stroke,
                                y + stroke,
                                r.cell - 2 * stroke,
                                r.height - 2 * stroke,
                            ),
                            back,
                            rounding - stroke,
                        );
                    } else if selected {
                        r.rect(Rect::new(left, y, r.cell, r.height), select)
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
        r.clip = screen;

        if self.build.visible
            && let Some(id) = self.build.output
        {
            let file = &self.files[id];
            let b = &file.doc.buffer;
            let top = footer - build_height;
            r.clip = Rect::new(0, top, w, build_height);
            r.rect(r.clip, back);
            r.rect(Rect::new(0, top, w, 28), bar);
            let color = match self.build.status.as_str() {
                "PASSED" => pop,
                "RUNNING" => accent,
                _ => 0xffff7c78,
            };
            r.text(
                12,
                top + 5,
                &format!("{}    {}", file.label, self.build.status),
                color,
                true,
            );
            let rows = ((build_height - 30) / r.height).max(1) as usize;
            let end =
                b.line_count() - usize::from(b.byte(b.len().saturating_sub(1)) == Some(b'\n'));
            for (i, row) in (end.saturating_sub(rows)..end).enumerate() {
                let bytes = b.slice(b.line(row));
                r.text(
                    12,
                    top + 30 + i as i32 * r.height,
                    &String::from_utf8_lossy(&bytes),
                    ink,
                    false,
                );
            }
            r.clip = screen;
        }
        if let Some(q) = &self.prompt {
            if q.cmd == ProjectFkeyCommand
                && let Some(project) = &self.build.project
            {
                let msg = format!(
                    "Y/N   Allow shell commands this session?  {}",
                    project.root.join("project.5ed").display()
                );
                r.text(10, footer + 10, &msg, accent, false);
                return;
            }
            if let Some(msg) = self.clipboard_bar(q) {
                let clips = self.collected_clips();
                if !clips.is_empty() {
                    let visible = ((h / 2).clamp(1, 300) / 28).max(1) as usize;
                    let shown = &clips[clips.len().saturating_sub(visible)..];
                    let height = shown.len() as i32 * 28 + 8;
                    r.rect(Rect::new(0, footer - height, w, height), bar);
                    for (i, clip) in shown.iter().enumerate() {
                        r.text(12, footer - height + 8 + i as i32 * 28, clip, ink, false);
                    }
                }
                r.text(10, footer + 10, &msg, accent, false);
                return;
            }
            if matches!(q.cmd, KillBuffer | DeleteFileQuery) {
                let file = &self.files[q.target];
                let name = file
                    .doc
                    .path()
                    .map_or_else(|| file.label.clone(), |p| p.display().to_string());
                let action = if q.cmd == DeleteFileQuery {
                    "Delete file and discard edits to"
                } else {
                    "Discard changes to"
                };
                r.text(
                    10,
                    footer + 10,
                    &format!("Y confirm   N cancel   {action} {name}?"),
                    accent,
                    false,
                );
                return;
            }
            let replace_label;
            let label = if let Some(state) = &self.replace {
                let needle = String::from_utf8_lossy(&state.query);
                replace_label = if let Some(text) = &state.replacement {
                    format!("Y replace   N skip   Esc stop   {needle} → {text}")
                } else if needle.is_empty() {
                    "Replace".into()
                } else {
                    format!("Replace {needle} with")
                };
                &replace_label
            } else {
                match q.cmd {
                    Exit5ed => "Unsaved changes. Type yes to discard all",
                    SetFaceSize => "Font size (6–128)",
                    SetFaceSizeThisBuffer => "Buffer font size (6–128)",
                    RenameFileQuery => "Rename to",
                    MakeDirectoryQuery => "Make directory",
                    SaveToQuery => "Save as new file",
                    CommandLister => "Run command",
                    ProjectCommandLister => "Project command",
                    ThemeLister => "Switch theme",
                    SnippetLister => "Snippet",
                    WordCompleteDropDown => "Complete word",
                    ViewJumpListWithLister => "Jump to",
                    ListAllLocationsOfTypeDefinition => "Find type",
                    ListAllLocations
                    | ListAllLocationsCaseInsensitive
                    | ListAllSubstringLocations
                    | ListAllSubstringLocationsCaseInsensitive => "Search open buffers",
                    AgentOpen => "Run agent",
                    ExecuteAnyCli if self.build.shell_out.is_some() => "Shell command",
                    ExecuteAnyCli => "Output buffer",
                    Search => "Search",
                    ReverseSearch => "Search backwards",
                    GotoLine => "Go to line",
                    InteractiveSwitchBuffer => "Switch buffer",
                    InteractiveKillBuffer => "Close buffer",
                    MultiPasteInteractiveQuick => "How many slots to paste",
                    _ => "Open file",
                }
            };
            r.text(
                10,
                footer + 10,
                &format!("{label}  ›  {}_", q.input),
                accent,
                false,
            );
            if matches!(
                q.cmd,
                ProjectCommandLister | AgentOpen | InteractiveKillBuffer | InteractiveSwitchBuffer
            ) {
                let height = (h / 2).clamp(1, 300);
                let visible = (height / 28).max(1) as usize;
                let start = (q.selected + 1).saturating_sub(visible);
                r.rect(Rect::new(0, footer - height, w, height), bar);
                let buffers;
                let items: Vec<_> =
                    if matches!(q.cmd, InteractiveKillBuffer | InteractiveSwitchBuffer) {
                        buffers = self.buffer_choices(q);
                        buffers.iter().map(|(_, label)| label.as_str()).collect()
                    } else if q.cmd == AgentOpen {
                        self.agents
                            .definitions
                            .iter()
                            .map(|a| a.name.as_str())
                            .collect()
                    } else {
                        self.project_commands().collect()
                    };
                for (i, name) in items
                    .into_iter()
                    .filter(|name| {
                        matches!(q.cmd, InteractiveKillBuffer | InteractiveSwitchBuffer)
                            || name.contains(&q.input)
                    })
                    .enumerate()
                    .skip(start)
                    .take(visible)
                {
                    let y = footer - height + (i - start) as i32 * 28;
                    if q.selected == i {
                        r.rounded(Rect::new(0, y, w, 28), select, list_radius);
                    }
                    r.text(12, y + 5, name, pop, false);
                }
            }
            if matches!(
                q.cmd,
                ViewJumpListWithLister | WordCompleteDropDown | SnippetLister
            ) {
                let height = (h / 2).clamp(1, 420);
                let visible = (height / 28).max(1) as usize;
                let start = (q.selected + 1).saturating_sub(visible);
                r.rect(Rect::new(0, footer - height, w, height), bar);
                for (i, (_, line)) in self.choices(q).iter().enumerate().skip(start).take(visible) {
                    let y = footer - height + (i - start) as i32 * 28;
                    if q.selected == i {
                        r.rounded(Rect::new(0, y, w, 28), select, list_radius);
                    }
                    r.text(12, y + 5, line, ink, false);
                }
            }
            if q.cmd == ThemeLister {
                let height = (h / 2).clamp(1, 420);
                let visible = (height / 28).max(1) as usize;
                let start = (q.selected + 1).saturating_sub(visible);
                r.rect(Rect::new(0, footer - height, w, height), bar);
                for (i, (name, (_, theme))) in self
                    .themes
                    .choices(&q.input)
                    .enumerate()
                    .skip(start)
                    .take(visible)
                {
                    let y = footer - height + (i - start) as i32 * 28;
                    if q.selected == i {
                        r.rounded(Rect::new(0, y, w, 28), select, list_radius);
                        r.text(9, y + 5, ">", accent, false);
                    }
                    r.text(30, y + 5, name, ink, false);
                    if *name == self.themes.current {
                        r.text(300, y + 5, "ACTIVE", pop, true);
                    }
                    for (j, key) in [
                        "defcolor_back",
                        "defcolor_text_default",
                        "defcolor_base",
                        "defcolor_pop1",
                        "defcolor_keyword",
                        "defcolor_str_constant",
                        "defcolor_comment",
                    ]
                    .iter()
                    .enumerate()
                    {
                        r.rect(
                            Rect::new(w - 215 + j as i32 * 28, y + 5, 24, 18),
                            theme.number(key).unwrap_or(ink),
                        );
                    }
                }
            }
            if q.cmd == CommandLister {
                let height = (h / 2).clamp(1, 300);
                let start = (q.selected + 1).saturating_sub((height / 28).max(1) as usize);
                r.rect(Rect::new(0, footer - height, w, height), bar);
                for (i, e) in q
                    .matches()
                    .enumerate()
                    .skip(start)
                    .take((height / 28) as usize)
                {
                    let y = footer - height + (i - start) as i32 * 28;
                    if q.selected == i {
                        r.rounded(Rect::new(0, y, w, 28), select, list_radius);
                    }
                    r.text(12, y + 5, e.name, pop, false);
                    r.text(360, y + 5, e.description, ink, true);
                }
            }
        } else if !self.message.is_empty() {
            r.text(10, footer + 10, &self.message, accent, false);
        } else if self.hints {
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
                let end = r.text(x + 6, footer + 10, keys, accent, true);
                r.rect(Rect::new(x, footer + 31, end - x + 6, 1), dim);
                x = r.text(end + 12, footer + 10, label, ink, true) + 20;
            }
        }
        if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
            g.draw(r, w, h, &self.theme)
        }
    }
}
