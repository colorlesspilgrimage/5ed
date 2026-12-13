//! Listers and query bars. A lister fills the active panel: a field with the typed text, the rows
//! and, for commands, the selected command's description. A query bar runs along the top of the
//! panel's text. With the Command Deck chrome (`style_workspace_chrome = 2`) they take its look;
//! other themes follow the list styles.
use super::*;
use crate::chrome;
use fiveed_render::{Rect, Renderer};

/// One row of a lister.
#[derive(Default)]
pub(super) struct Row {
    pub text: String,
    /// Detail under the text, or the command's description in the help area.
    pub status: String,
    /// A keycap at the right of the row.
    pub key: String,
    pub swatches: Vec<u32>,
    pub current: bool,
}

pub(super) struct Menu {
    pub title: &'static str,
    pub rows: Vec<Row>,
    /// Items before filtering, shown as "matches / total"; None for a lister that lists nothing.
    pub total: Option<usize>,
    pub help: bool,
    pub swatches: bool,
    /// The text to highlight in the rows, when it is not the whole field.
    pub filter: Option<String>,
}

/// Whether a prompt is drawn as a lister rather than a query bar.
pub(super) fn is_lister(cmd: Command) -> bool {
    matches!(
        cmd,
        CommandLister
            | ProjectCommandLister
            | AgentOpen
            | InteractiveSwitchBuffer
            | InteractiveKillBuffer
            | ViewJumpListWithLister
            | WordCompleteDropDown
            | SnippetLister
            | ThemeLister
            | InteractiveOpen
            | InteractiveOpenOrNew
            | InteractiveNew
            | OpenInOther
    )
}

/// A chord as it is printed on a keycap: "CTRL SHIFT K", "CTRL ,", "BKSP".
pub(super) fn keycap_text(key: &str, mods: u8) -> String {
    use fiveed_config::{ALT, CONTROL, SUPER};
    let mut parts = vec![];
    for (bit, name) in [
        (CONTROL, "Ctrl"),
        (ALT, "Alt"),
        (SUPER, "Command"),
        (SHIFT, "Shift"),
    ] {
        if mods & bit != 0 {
            parts.push(name)
        }
    }
    parts.push(match key {
        "Control" => "Ctrl",
        "Comma" => ",",
        "Period" => ".",
        "Semicolon" => ";",
        "Quote" => "'",
        "Tick" => "`",
        "Minus" => "-",
        "Equal" => "=",
        "LeftBracket" => "[",
        "RightBracket" => "]",
        "ForwardSlash" => "/",
        "BackwardSlash" => "\\",
        "Return" => "Enter",
        "Escape" => "Esc",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "Delete" => "Del",
        "Insert" => "Ins",
        "Backspace" => "Bksp",
        other => other,
    });
    parts.join(" ").to_uppercase()
}

/// Splits `text` into (part, matched) runs: each word of `key` (split at `*`, `_` and spaces) is
/// found in order, ignoring case, as the C++ lister colours its matches.
pub(super) fn matched_runs<'a>(text: &'a str, key: &str) -> Vec<(&'a str, bool)> {
    let lower = text.to_lowercase();
    let mut runs = vec![];
    let mut at = 0;
    if lower.len() == text.len() {
        for part in key.split(['*', '_', ' ']).filter(|p| !p.is_empty()) {
            let Some(found) = lower[at..].find(&part.to_lowercase()).map(|i| i + at) else {
                break;
            };
            let end = found + part.len();
            if !text.is_char_boundary(found) || !text.is_char_boundary(end) {
                break;
            }
            if found > at {
                runs.push((&text[at..found], false))
            }
            runs.push((&text[found..end], true));
            at = end;
        }
    }
    if at < text.len() {
        runs.push((&text[at..], false))
    }
    runs
}

/// Wraps `text` at spaces to `width`, at most `max` lines; true when text was left over.
fn wrap(r: &mut Renderer, text: &str, width: i32, max: usize) -> (Vec<String>, bool) {
    let mut lines = vec![];
    let mut rest = text.trim();
    while !rest.is_empty() && lines.len() < max {
        let mut end = 0;
        for (i, c) in rest.char_indices().chain([(rest.len(), ' ')]) {
            if c == ' ' {
                if end > 0 && r.measure(&rest[..i], true) > width {
                    break;
                }
                end = i;
            }
        }
        if end == 0 {
            end = rest.len()
        }
        lines.push(rest[..end].to_string());
        rest = rest[end..].trim_start();
    }
    (lines, !rest.is_empty())
}

struct Colors {
    back: u32,
    bar: u32,
    margin: u32,
    hover: u32,
    ink: u32,
    amber: u32,
    mint: u32,
    pop2: u32,
    comment: u32,
    active: [u32; 2],
}

impl Editor {
    fn menu_colors(&self) -> Colors {
        let t = &self.theme;
        let ink = t.number("defcolor_text_default").unwrap_or(0xffd6e8e3);
        let margin = t.number("defcolor_margin").unwrap_or(0xff2a373c);
        let select = t.number("defcolor_highlight").unwrap_or(0xff245447);
        Colors {
            back: t.number("defcolor_back").unwrap_or(0xff0d1215),
            bar: t.number("defcolor_bar").unwrap_or(0xff151d21),
            margin,
            hover: t.color("defcolor_margin_hover", 0).unwrap_or(margin),
            ink,
            amber: t.number("defcolor_base").unwrap_or(0xffffb454),
            mint: t.number("defcolor_pop1").unwrap_or(0xff62e5b2),
            pop2: t.color("defcolor_pop2", 0).unwrap_or(ink),
            comment: t.color("defcolor_comment", 0).unwrap_or(ink),
            active: [
                t.color("defcolor_list_item_active", 0).unwrap_or(select),
                t.color("defcolor_list_item_active", 1).unwrap_or(select),
            ],
        }
    }
    fn menu_style(&self, name: &str, default: u32, max: u32) -> i32 {
        self.theme
            .number(&format!("style_{name}"))
            .or_else(|| self.build.settings.number(name))
            .unwrap_or(default)
            .min(max) as i32
    }
    pub(super) fn deck_chrome(&self) -> bool {
        self.theme.number("style_workspace_chrome") == Some(2)
    }
    fn command_keycap(&self, cmd: Command) -> String {
        let map = if self.agent_focused() {
            "keys_agent"
        } else if self.file().code {
            "keys_code"
        } else {
            "keys_file"
        };
        self.bindings
            .chords(map, cmd)
            .first()
            .map_or(String::new(), |&(key, mods)| keycap_text(key, mods))
    }
    /// The lister for a prompt, or None when the prompt is a query bar.
    pub(super) fn menu(&self, q: &Prompt) -> Option<Menu> {
        if !q.lister() {
            return None;
        }
        let all = Prompt {
            target: q.target,
            cmd: q.cmd,
            input: String::new(),
            selected: 0,
            open: None,
        };
        let text = |text: &str| Row {
            text: text.into(),
            ..Row::default()
        };
        let split = |label: &str, at: &str| {
            let (name, detail) = label.split_once(at).unwrap_or((label, ""));
            Row {
                text: name.trim_end().into(),
                status: detail.trim().into(),
                ..Row::default()
            }
        };
        let menu = |title, rows, total| Menu {
            title,
            rows,
            total: Some(total),
            help: false,
            swatches: false,
            filter: None,
        };
        Some(match q.cmd {
            CommandLister => Menu {
                help: true,
                ..menu(
                    "Command",
                    q.matches()
                        .map(|e| Row {
                            text: e.name.into(),
                            status: e.description.into(),
                            key: self.command_keycap(e.id),
                            ..Row::default()
                        })
                        .collect(),
                    COMMANDS.len(),
                )
            },
            ProjectCommandLister => menu(
                "Command",
                self.project_commands()
                    .filter(|name| name.contains(&q.input))
                    .map(text)
                    .collect(),
                self.project_commands().count(),
            ),
            AgentOpen => menu(
                "Agent",
                self.agents
                    .definitions
                    .iter()
                    .filter(|a| a.name.contains(&q.input))
                    .map(|a| text(&a.name))
                    .collect(),
                self.agents.definitions.len(),
            ),
            InteractiveSwitchBuffer | InteractiveKillBuffer => menu(
                if q.cmd == InteractiveKillBuffer {
                    "Kill"
                } else {
                    "Switch"
                },
                self.buffer_choices(q)
                    .iter()
                    .map(|(_, label)| split(label, "   "))
                    .collect(),
                self.buffer_choices(&all).len(),
            ),
            ViewJumpListWithLister | WordCompleteDropDown | SnippetLister => menu(
                match q.cmd {
                    SnippetLister => "Snippet",
                    WordCompleteDropDown => "Complete",
                    _ => "Jump",
                },
                self.choices(q)
                    .iter()
                    .map(|(_, line)| {
                        if q.cmd == SnippetLister {
                            split(line, " ")
                        } else {
                            text(line)
                        }
                    })
                    .collect(),
                self.choices(&all).len(),
            ),
            ThemeLister => Menu {
                swatches: true,
                ..menu(
                    "Appearance",
                    self.themes
                        .choices(&q.input)
                        .map(|(name, (_, theme))| Row {
                            text: name.clone(),
                            swatches: [
                                "defcolor_back",
                                "defcolor_bar",
                                "defcolor_text_default",
                                "defcolor_keyword",
                                "defcolor_str_constant",
                                "defcolor_int_constant",
                            ]
                            .iter()
                            .map(|key| theme.color(key, 0).unwrap_or(0xff808080))
                            .collect(),
                            current: *name == self.themes.current,
                            ..Row::default()
                        })
                        .collect(),
                    self.themes.choices("").count(),
                )
            },
            InteractiveOpen | InteractiveOpenOrNew | InteractiveNew | OpenInOther => {
                self.open_menu(q)
            }
            _ => return None,
        })
    }
    /// The prompt text of a query bar and the text after it.
    pub(super) fn query_text(&self, q: &Prompt) -> (String, String) {
        if let Some(msg) = self.clipboard_bar(q) {
            return (msg, String::new());
        }
        if q.cmd == ProjectFkeyCommand
            && let Some(project) = &self.build.project
        {
            return (
                format!(
                    "Allow shell commands this session? {}",
                    project.root.join("project.5ed").display()
                ),
                "  Y / N".into(),
            );
        }
        if let Some(name) = q.folder_query() {
            return (
                format!("Create the folder {name}?"),
                "  Y confirm   N cancel".into(),
            );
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
            return (format!("{action} {name}?"), "  Y confirm   N cancel".into());
        }
        if let Some(state) = &self.replace {
            let needle = String::from_utf8_lossy(&state.query);
            return if let Some(text) = &state.replacement {
                (
                    format!("Replace {needle} → {text}?"),
                    "  Y replace   N skip   Esc stop".into(),
                )
            } else if needle.is_empty() {
                ("Replace: ".into(), q.input.clone())
            } else {
                (format!("Replace {needle} with: "), q.input.clone())
            };
        }
        let label = match q.cmd {
            Exit5ed => "Unsaved changes. Type yes to discard all",
            SetFaceSize => "Font size (6–128)",
            SetFaceSizeThisBuffer => "Buffer font size (6–128)",
            RenameFileQuery => "Rename to",
            MakeDirectoryQuery => "Make directory",
            SaveToQuery => "Save as new file",
            ListAllLocationsOfTypeDefinition => "Find type",
            ListAllLocations
            | ListAllLocationsCaseInsensitive
            | ListAllSubstringLocations
            | ListAllSubstringLocationsCaseInsensitive => "Search open buffers",
            ExecuteAnyCli if self.build.shell_out.is_some() => "Shell command",
            ExecuteAnyCli => "Output buffer",
            Search => "Search",
            ReverseSearch => "Search backwards",
            GotoLine => "Go to line",
            MultiPasteInteractiveQuick => "How many slots to paste",
            _ => "Open file",
        };
        (format!("{label}: "), q.input.clone())
    }

    /// Draws the open prompt, if any, over the active panel.
    pub(super) fn draw_menus(&self, r: &mut Renderer) {
        let Some(q) = &self.prompt else { return };
        let pane = &self.panes[self.active];
        let Some(area) = pane.rect else { return };
        let screen = r.clip;
        let region = Rect::new(area.x, area.y, area.w - 1, area.h - 1);
        if region.w < 8 || region.h < 8 {
            return;
        }
        r.clip = region;
        if let Some(menu) = self.menu(q) {
            if self.deck_chrome() {
                self.draw_deck_lister(r, region, q, &menu)
            } else {
                self.draw_plain_lister(r, region, q, &menu)
            }
        } else {
            let top = (area.y + pane.inset() - 7).max(area.y);
            self.draw_query_bar(r, Rect::new(region.x, top, region.w, region.h), q);
        }
        r.clip = screen;
    }

    /// How far a query bar pushes the active panel's text down.
    pub(super) fn query_bar_height(&self, r: &Renderer) -> i32 {
        match &self.prompt {
            Some(q) if !q.lister() => r.ui_height() + self.menu_style("bar_padding", 16, 16),
            _ => 0,
        }
    }

    fn draw_query_bar(&self, r: &mut Renderer, region: Rect, q: &Prompt) {
        let c = self.menu_colors();
        let inset = self.menu_style("bar_text_inset", 12, 16);
        let padding = self.menu_style("bar_padding", 16, 16);
        let h = (r.ui_height() + padding).min(region.h);
        let bar = Rect::new(region.x, region.y, region.w, h);
        r.rect(bar, c.bar);
        r.rect(Rect::new(bar.x, bar.y + h - 1, bar.w, 1), c.margin);
        let (prompt, text) = self.query_text(q);
        let x = chrome::text_in_bar(r, bar, bar.x + inset, &prompt, c.mint);
        chrome::text_in_bar(r, bar, x, &text, c.ink);
        // Clipboard collection mode lists what it has gathered under the bar.
        if self.clipboard_bar(q).is_some() {
            let clips = self.collected_clips();
            let row = r.ui_height() + 8;
            let visible = ((region.h - h) / row).clamp(0, 12) as usize;
            let shown = &clips[clips.len().saturating_sub(visible)..];
            if !shown.is_empty() {
                let list = Rect::new(bar.x, bar.y + h, bar.w, shown.len() as i32 * row + 4);
                r.rect(list, c.bar);
                for (i, clip) in shown.iter().enumerate() {
                    let line = Rect::new(list.x, list.y + 2 + i as i32 * row, list.w, row);
                    chrome::text_in_bar(r, line, line.x + inset, clip, c.ink);
                }
            }
        }
    }

    fn draw_deck_lister(&self, r: &mut Renderer, region: Rect, q: &Prompt, menu: &Menu) {
        let c = self.menu_colors();
        let screen = r.clip;
        let ui_h = r.ui_height();
        let code_h = r.height;
        let line = code_h.max(ui_h);
        let inset = self.menu_style("bar_text_inset", 12, 16);
        r.rect(region, c.back);
        let mut region = region;
        let title = menu.title.to_uppercase();
        let has_bar = !self.panes[self.active].hide_bar
            && !self.build.settings.flag("hide_file_bar_in_ui", true);
        if has_bar {
            // The panel's file bar becomes the lister's: the title as a filled tag, the counts.
            let hair = chrome::alpha(c.amber, 0.3);
            let padding = self.menu_style("bar_padding", 16, 16);
            let bar = Rect::new(region.x, region.y, region.w, ui_h + padding);
            r.rect(bar, c.bar);
            r.rect(Rect::new(bar.x, bar.y + bar.h - 1, bar.w, 1), hair);
            let s =
                |n: usize, one: &'static str, many: &'static str| if n == 1 { one } else { many };
            let n = menu.rows.len();
            let matches = format!("{n} MATCH{}", s(n, "", "ES"));
            let right = bar.x + bar.w - inset - r.measure(&matches, true);
            chrome::text_in_bar(r, bar, right, &matches, c.ink);
            let tag = chrome::tag_in_bar(
                r,
                bar,
                bar.x + inset,
                &title,
                c.amber,
                c.back,
                chrome::FILLED,
            );
            if let Some(total) = menu.total {
                let label = format!("{total} ITEM{} · TYPE TO FILTER", s(total, "", "S"));
                let x = tag.x + tag.w + inset;
                if x + r.measure(&label, true) + inset <= right {
                    chrome::text_in_bar(r, bar, x, &label, c.pop2);
                }
            }
            let h = (ui_h + padding / 2).min(region.h - bar.h);
            let status = Rect::new(region.x, region.y + region.h - h, region.w, h);
            r.rect(status, c.bar);
            r.rect(Rect::new(status.x, status.y, status.w, 1), hair);
            let mut x = status.x;
            for (i, text) in ["LISTER".to_string(), format!("{} OF {n}", q.selected + 1)]
                .iter()
                .enumerate()
            {
                if i == 1 && n == 0 {
                    break;
                }
                let w = inset * 2 + r.measure(text, true);
                let seg = Rect::new(x, status.y + 1, w, status.h - 1);
                if i == 0 {
                    r.rect(seg, c.ink);
                }
                chrome::text_in_bar(r, seg, x + inset, text, if i == 0 { c.back } else { c.ink });
                r.rect(Rect::new(x + w, seg.y, 1, seg.h), hair);
                x += w + 1;
            }
            region = Rect::new(region.x, bar.y + bar.h, region.w, region.h - bar.h - h);
        }

        // The field: the title, the framed text with its search symbol and caret, the count.
        let field = Rect::new(region.x, region.y, region.w, (line + 34).min(region.h));
        r.rect(field, c.bar);
        let mut x0 = field.x + inset;
        let mut x1 = field.x + field.w - inset;
        if !has_bar && x0 + r.measure(&title, true) + 60 < x1 {
            x0 = chrome::text_in_bar(r, field, x0, &title, c.amber) + 12;
        }
        if let Some(total) = menu.total.filter(|_| !has_bar) {
            let count = format!("{} / {total}", menu.rows.len());
            let start = x1 - r.measure(&count, true);
            if start > x0 + 144 {
                chrome::text_in_bar(r, field, start, &count, c.pop2);
                x1 = start - 12;
            }
        }
        let frame = Rect::new(x0, field.y + 10, (x1 - x0).max(20), (field.h - 20).max(2));
        r.rounded(frame, c.mint, 4);
        r.rounded(
            Rect::new(frame.x + 1, frame.y + 1, frame.w - 2, frame.h - 2),
            c.back,
            3,
        );
        let mut text_x = frame.x + 6;
        if frame.w > 80 {
            let unit = ((ui_h as f32 / 10.).round() as i32).max(1);
            let top = frame.y + (frame.h - 7 * unit) / 2;
            let search = [
                " ###   ", "#   #  ", "#   #  ", "#   #  ", " ###   ", "    #  ", "     # ",
            ];
            for (i, row) in search.iter().enumerate() {
                for (j, ch) in row.chars().enumerate() {
                    if ch == '#' {
                        let at = Rect::new(
                            frame.x + 10 + j as i32 * unit,
                            top + i as i32 * unit,
                            unit,
                            unit,
                        );
                        r.rect(at, c.mint);
                    }
                }
            }
            text_x = frame.x + 10 + 7 * unit + 8;
        }
        let text_rect = Rect::new(
            text_x,
            frame.y + 6,
            (frame.x + frame.w - 6 - text_x).max(0),
            (frame.h - 12).max(0),
        );
        r.clip = intersect(text_rect, screen);
        let caret_w = r.cell.max(2);
        let width = r.measure(&q.input, false) + caret_w;
        let mut tx = text_rect.x;
        if width > text_rect.w {
            tx -= width - text_rect.w;
        }
        let ty = frame.y + frame.h / 2 - code_h / 2;
        let end = r.text(tx, ty, &q.input, c.ink, false);
        r.rect(Rect::new(end + 1, ty, caret_w, code_h), c.amber);
        r.clip = screen;

        // The rows below the field, and the help area at the bottom for commands.
        let mut rest = Rect::new(region.x, field.y + field.h, region.w, region.h - field.h);
        let mut block = code_h + ui_h + 10;
        if menu.help || menu.swatches {
            block = line + 14;
        }
        let selected = menu.rows.get(q.selected);
        let mut inline_status = true;
        if menu.help && rest.h >= block * 5 + ui_h * 3 + 20 {
            inline_status = false;
            let width = rest.w - 2 * inset;
            let limit = rest.h - 4 * block - 32;
            let max = ((limit / ui_h.max(1)) - 2).clamp(0, 8) as usize;
            let (lines, more) =
                selected.map_or((vec![], false), |row| wrap(r, &row.status, width, max));
            let h = ui_h * (1 + lines.len().max(2) as i32) + 20;
            let help = Rect::new(rest.x, rest.y + rest.h - h, rest.w, h);
            rest.h -= h;
            if let Some(row) = selected {
                r.rect(help, c.bar);
                r.rect(Rect::new(help.x, help.y, help.w, 1), c.margin);
                let mut y = help.y + 10;
                r.text(help.x + inset, y, &row.text, c.mint, true);
                for (i, line) in lines.iter().enumerate() {
                    y += ui_h;
                    let line = if more && i + 1 == lines.len() {
                        format!("{line}...")
                    } else {
                        line.clone()
                    };
                    r.text(help.x + inset, y, &line, c.pop2, true);
                }
            }
        } else if menu.help {
            block = code_h + ui_h + 10;
        }
        let pad = (rest.w.min(rest.h) / 2).clamp(0, 6);
        let list = Rect::new(
            rest.x + pad,
            rest.y + pad,
            rest.w - 2 * pad,
            rest.h - 2 * pad,
        );
        if list.w <= 0 || list.h <= 0 {
            return;
        }
        r.clip = intersect(list, screen);
        let visible = (list.h / block).max(1) as usize;
        let start = (q.selected + 1).saturating_sub(visible);
        let count = menu.rows.len() as i32;
        let mut row_w = list.w;
        if count * block > list.h && list.h > 24 {
            let length = (list.h * list.h / (count * block)).max(20);
            let scroll = start as i32 * block;
            let top = list.y + (list.h - length) * scroll / (count * block - list.h).max(1);
            r.rounded(Rect::new(list.x + list.w - 3, top, 3, length), c.hover, 1);
            row_w -= 6;
        }
        let roundness = self.menu_style("list_roundness", 0, 50);
        let text_pad = self.menu_style("list_text_inset", 10, 16);
        for (i, row) in menu.rows.iter().enumerate().skip(start) {
            let y = list.y + (i - start) as i32 * block;
            if y >= list.y + list.h {
                break;
            }
            let rect = Rect::new(list.x, y, row_w, block);
            let chosen = i == q.selected;
            if chosen {
                r.rounded(rect, c.active[1], block * roundness / 100);
            }
            let mut x = rect.x + text_pad;
            let mut right = rect.x + rect.w - text_pad;
            let has_status = inline_status && !row.status.is_empty();
            let ty = if has_status {
                y + 5
            } else {
                y + (block - code_h) / 2
            };
            if chosen {
                chevron(r, x + 2, ty + code_h / 2, c.mint);
            }
            x += 16;
            if !row.swatches.is_empty() && right - x > 235 {
                let n = row.swatches.len() as i32;
                let sy = ty + (code_h - 12) / 2;
                r.rect(Rect::new(x - 1, sy - 1, 12 * n + 2, 14), c.hover);
                for color in &row.swatches {
                    r.rect(Rect::new(x, sy, 12, 12), *color);
                    x += 12;
                }
                x += 14;
            }
            let badge = if row.current {
                "CURRENT"
            } else {
                row.key.as_str()
            };
            if !badge.is_empty() {
                let (w, _) = chrome::tag_size(r, badge, chrome::THIN);
                if right - w > x + 80 {
                    right -= w;
                    let ink = if menu.swatches { c.mint } else { c.amber };
                    chrome::keycap(r, rect, right, badge, c.hover, c.bar, ink);
                    right -= text_pad;
                }
            }
            r.clip = intersect(
                Rect::new(rect.x, rect.y, (right - rect.x).max(0), rect.h),
                intersect(list, screen),
            );
            let ink = if chosen { c.mint } else { c.ink };
            let mut tx = x;
            for (part, matched) in
                matched_runs(&row.text, menu.filter.as_deref().unwrap_or(&q.input))
            {
                tx = r.text(tx, ty, part, if matched { c.amber } else { ink }, false);
            }
            if has_status {
                r.text(x, ty + code_h + 1, &row.status, c.comment, true);
            }
            r.clip = intersect(list, screen);
        }
        r.clip = screen;
    }

    /// The lister for other themes: the query and typed text on one line, rows in the list colours.
    fn draw_plain_lister(&self, r: &mut Renderer, region: Rect, q: &Prompt, menu: &Menu) {
        let c = self.menu_colors();
        let screen = r.clip;
        let code_h = r.height;
        let workspace = self.theme.number("style_workspace_chrome").unwrap_or(0) > 0;
        let extra = if workspace { 8 } else { 0 };
        r.rect(region, c.back);
        let field = Rect::new(region.x, region.y, region.w, code_h + extra + 14);
        r.rect(field, c.bar);
        r.rect(
            Rect::new(field.x, field.y + field.h - 1, field.w, 1),
            c.margin,
        );
        let ty = field.y + (field.h - code_h) / 2;
        let x = r.text(field.x + 8, ty, &format!("{}: ", menu.title), c.mint, false);
        let end = r.text(x, ty, &q.input, c.ink, false);
        r.rect(Rect::new(end + 1, ty, 2, code_h), c.amber);

        let list = Rect::new(region.x, field.y + field.h, region.w, region.h - field.h);
        if list.h <= 0 {
            return;
        }
        r.clip = intersect(list, screen);
        let block = code_h + 12 + extra;
        let visible = (list.h / block).max(1) as usize;
        let start = (q.selected + 1).saturating_sub(visible);
        let border = self.menu_style("list_border", 0, 16);
        let roundness = block * self.menu_style("list_roundness", 0, 100) / 100;
        let text_pad = self.menu_style("list_text_inset", 0, 16);
        let item = |slot| {
            self.theme
                .color("defcolor_list_item", slot)
                .unwrap_or(c.back)
        };
        for (i, row) in menu.rows.iter().enumerate().skip(start) {
            let y = list.y + (i - start) as i32 * block;
            if y >= list.y + list.h {
                break;
            }
            let rect = Rect::new(list.x, y, list.w, block);
            let [outer, inner] = if i == q.selected {
                c.active
            } else {
                [item(0), item(1)]
            };
            r.rounded(rect, outer, roundness);
            let inside = Rect::new(
                rect.x + border,
                rect.y + border,
                rect.w - 2 * border,
                rect.h - 2 * border,
            );
            r.rounded(inside, inner, (roundness - border).max(0));
            let mut x = inside.x + text_pad + 4;
            let ty = y + (block - code_h) / 2;
            for color in &row.swatches {
                r.rect(Rect::new(x, ty + (code_h - 12) / 2, 12, 12), *color);
                x += 14;
            }
            if !row.swatches.is_empty() {
                x += 8;
            }
            x = r.text(x, ty, &row.text, c.ink, false);
            // Commands show their key here, as the help area of the deck is not drawn.
            let detail = if row.current {
                "current"
            } else if menu.help {
                row.key.as_str()
            } else {
                row.status.as_str()
            };
            if !detail.is_empty() {
                r.text(x + r.cell, ty, detail, c.pop2, false);
            }
        }
        r.clip = screen;
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
}

/// The ">" before the selected row: 4px wide and 8px tall, centred on (x, y).
fn chevron(r: &mut Renderer, x: i32, y: i32, color: u32) {
    let x = x - 2;
    for step in 0..4 {
        let offset = 3 - step;
        r.rect(Rect::new(x + step, y - offset - 1, 1, 2), color);
        if offset > 0 {
            r.rect(Rect::new(x + step, y + offset - 1, 1, 2), color);
        }
    }
}
