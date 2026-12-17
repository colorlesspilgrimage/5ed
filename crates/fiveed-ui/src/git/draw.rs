use super::{Panel, Question};
use crate::chrome;
use crate::metrics;
use crate::palette::Palette;
use fiveed_git::{Item, ListKind, Preview, Row, Status};
use fiveed_render::{Rect, Renderer};

/// The `?` help view: every list's keys in one template.
const HELP: &str = "GIT   /   KEYS
1–5  Select a list     Tab  Next list
j k  Move              /  Filter
R    Refresh           q  Close
f    Fetch    p  Pull    P  Push
m    Continue, abort or skip a merge, rebase,
     cherry-pick or revert in progress
x    Menu of the list's commands
L    Command log (last 40 results)
Esc  Cancel a running fetch, pull or push

FILES
Space  Stage or unstage    a  All
Enter  Choose lines    v  Range
[ ]    Next or previous hunk
a      Hunk mode       Tab  Switch side
c      Commit          A  Amend
s      Stash           e  Edit
d      Discard         i  Ignore (.gitignore)
Conflicts (orange): Enter or e opens the file,
       Space marks it resolved, then m continues

BRANCHES   [ ] Remotes, Tags, Worktrees
Space  Check out       n  New branch from it
R      Rename          d  Delete (asks)
M      Merge into the current branch
r      Rebase the current branch onto it
Remotes: Space makes a local branch, d deletes on the remote
Tags: Space checks out (detached), d deletes
Worktrees: Space/Enter go into it, n add, d remove, D force
SUBMODULES   (Files box, [ ])
Space/Enter  Go into it    u  Init and update
-            Back up to the superproject

COMMITS
Space  Check out       n  Branch here
r      Reword          d  Drop
s f    Squash, fix up into the one before
e      Edit (stop the rebase there)
Ctrl+K Ctrl+J   Move newer, older
F      Commit staged as fixup of it
g      Reset to it     t  Revert
C V    Mark, cherry-pick marked
Enter  Files of the commit (Esc back)
z      Undo the last branch move

STASH
Space  Apply     g  Pop     d  Drop
";

#[derive(Default)]
pub(super) struct Geometry {
    boxes: Vec<BoxGeom>,
    preview: Option<Rect>,
    step: i32,
}

struct BoxGeom {
    tab: usize,
    rect: Rect,
    rows_y: i32,
    rows: usize,
    first: usize,
}

/// Inner gap between the card edge and the boxes / diff column.
const INNER_PAD: i32 = metrics::PANE_GAP;
/// Padding around a box's contents and its pill header.
const BOX_PAD_X: i32 = 12;
const BOX_PAD_Y: i32 = 8;
/// Gap between stacked boxes and between the header pill and the content.
const BOX_GAP: i32 = 8;
const HEADER_GAP: i32 = 8;

/// Outer card and column geometry of the git panel. Drawing and pointer hit
/// testing both read these rectangles so a click cannot drift from a draw.
#[derive(Clone, Copy)]
struct Layout {
    /// The overlay's square footprint over the workspace (painted `back`).
    region: Rect,
    /// The rounded panel card floating inside `region`.
    card: Rect,
    content_x: i32,
    content_w: i32,
    header_y: i32,
    header_h: i32,
    top: i32,
    foot: i32,
    left_w: i32,
    narrow: bool,
}

impl Layout {
    fn new(w: i32, h: i32, width_percent: i32, cell: i32, step: i32, pill_h: i32) -> Self {
        let width = (w * width_percent / 100).max(1);
        let pad = metrics::WINDOW_PAD;
        let region = Rect::new(
            w - width,
            metrics::TITLE_STRIP_H,
            width,
            (h - metrics::TITLE_STRIP_H).max(1),
        );
        let card = Rect::new(
            region.x + pad,
            region.y + pad,
            (region.w - 2 * pad).max(1),
            (region.h - 2 * pad).max(1),
        );
        let content_x = card.x + INNER_PAD;
        let content_w = (card.w - 2 * INNER_PAD).max(1);
        let header_y = card.y + INNER_PAD;
        let header_h = pill_h;
        let top = header_y + header_h + HEADER_GAP;
        let foot = (card.y + card.h - (2 * step + metrics::GIT_FOOT_PAD)).max(top);
        let height = (foot - top).max(1);
        let narrow = content_w < 80 * cell || height < 10 * step;
        let left_w = if narrow {
            content_w
        } else {
            content_w * 37 / 100
        };
        Self {
            region,
            card,
            content_x,
            content_w,
            header_y,
            header_h,
            top,
            foot,
            left_w,
            narrow,
        }
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Blend `fg` over `bg` at `t` (0 = `bg`, 1 = `fg`), returning an opaque colour.
fn mix(fg: u32, bg: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let channel = |shift: u32| {
        let a = ((fg >> shift) & 0xff) as f32;
        let b = ((bg >> shift) & 0xff) as f32;
        (a * t + b * (1. - t)).round() as u32
    };
    (0xff << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// A rounded box with a 1 px border drawn as an outer and an inner fill.
fn rounded_panel(r: &mut Renderer, rect: Rect, radius: i32, fill: u32, border: u32) {
    chrome::round_rect(r, rect, radius, border);
    if rect.w > 2 && rect.h > 2 {
        chrome::round_rect(
            r,
            Rect::new(rect.x + 1, rect.y + 1, rect.w - 2, rect.h - 2),
            (radius - 1).max(0),
            fill,
        );
    }
}

/// A pill label using the `PILL` tag metrics, with a chosen fill, border and text colour.
fn pill(
    r: &mut Renderer,
    x: i32,
    y: i32,
    text: &str,
    text_color: u32,
    fill: u32,
    border: u32,
) -> Rect {
    let (w, h) = chrome::tag_size(r, text, chrome::PILL);
    let rect = Rect::new(x, y, w, h);
    rounded_panel(r, rect, h / 2, fill, border);
    let em = r.ui_height() as f32;
    let px = (em * 0.45).round() as i32;
    let py = (em * 0.16).round() as i32;
    r.text(x + 1 + px, y + 1 + py, text, text_color, true);
    rect
}

/// Shorten `text` with an ellipsis so that it fits in `max_w` logical pixels
/// in the UI (`ui`) or code face.
fn fit_text(r: &mut Renderer, text: &str, max_w: i32, ui: bool) -> String {
    if r.measure(text, ui) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push('…');
        if r.measure(&candidate, ui) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// The numbered pill title of box `index` (zero-based): `1 · Status`.
fn box_label(index: usize, title: &str) -> String {
    format!("{} · {}", index + 1, title)
}

/// The colour role of one line of a unified diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffKind {
    Header,
    Hunk,
    Add,
    Del,
    Context,
    Other,
}

/// Classify a diff line by its prefix, mirroring the frozen C++ panel scheme:
/// metadata lines are peach headers, `@@` hunks are sky, additions mint,
/// deletions red and leading-space context lines dimmed.
fn diff_line_kind(line: &str) -> DiffKind {
    const HEADERS: &[&str] = &[
        "diff ",
        "index ",
        "---",
        "+++",
        "new file",
        "deleted file",
        "similarity",
        "rename",
    ];
    if HEADERS.iter().any(|prefix| line.starts_with(prefix)) {
        DiffKind::Header
    } else if line.starts_with("@@") {
        DiffKind::Hunk
    } else if line.starts_with('+') {
        DiffKind::Add
    } else if line.starts_with('-') {
        DiffKind::Del
    } else if line.starts_with(' ') {
        DiffKind::Context
    } else {
        DiffKind::Other
    }
}

/// Count the added and removed lines in a patch, ignoring the `+++`/`---` metadata.
fn patch_counts(patch: &[u8]) -> (usize, usize) {
    let mut adds = 0;
    let mut dels = 0;
    for line in String::from_utf8_lossy(patch).lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            adds += 1;
        } else if line.starts_with('-') {
            dels += 1;
        }
    }
    (adds, dels)
}

/// Count the `@@` hunk headers in a patch.
fn hunk_count(patch: &[u8]) -> usize {
    String::from_utf8_lossy(patch)
        .lines()
        .filter(|line| line.starts_with("@@"))
        .count()
}

/// The one-based `(number, total)` of the hunk line at `index` in the diff
/// lines, or `None` when that line is not a `@@` header.
fn hunk_position(lines: &[String], index: usize) -> Option<(usize, usize)> {
    let line = lines.get(index)?;
    if !line.starts_with("@@") {
        return None;
    }
    let total = lines.iter().filter(|line| line.starts_with("@@")).count();
    let number = lines[..=index]
        .iter()
        .filter(|line| line.starts_with("@@"))
        .count();
    Some((number, total))
}

/// The footer's right-hand command-log line: the newest result's first line,
/// else the last panel message. The flag is true for an error.
fn footer_log_line(last: Option<&super::Entry>, log: &str) -> Option<(String, bool)> {
    if let Some(entry) = last {
        let text = entry.text.lines().next().unwrap_or("").trim();
        if !text.is_empty() {
            return Some((text.to_string(), !entry.ok));
        }
    }
    let text = log.lines().next().unwrap_or("").trim();
    (!text.is_empty()).then(|| (text.to_string(), false))
}

struct DiffMeta {
    side: &'static str,
    subject: String,
    adds: usize,
    dels: usize,
    hunks: usize,
}

/// The diff card header: which side, the file or row name, and the line counts.
fn diff_meta(
    row: Option<&Row>,
    preview: &Preview,
    staged: Option<bool>,
    help: bool,
    show_log: bool,
) -> DiffMeta {
    let side_flag = staged.unwrap_or(!preview.work.is_empty());
    let side = if staged.is_some() {
        if side_flag { "staged" } else { "unstaged" }
    } else if !preview.work.is_empty() {
        "unstaged"
    } else if !preview.staged.is_empty() {
        "staged"
    } else {
        "diff"
    };
    let subject = if help {
        "keys".into()
    } else if show_log {
        "command log".into()
    } else {
        match row.map(|r| &r.item) {
            Some(Item::File(c)) => c
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| c.path.display().to_string()),
            Some(_) => row.map(|r| r.label.trim().to_string()).unwrap_or_default(),
            None => String::new(),
        }
    };
    let (adds, dels, hunks) = if staged.is_some() {
        let patch = preview.patch(side_flag);
        let (adds, dels) = patch_counts(patch);
        (adds, dels, hunk_count(patch))
    } else {
        let mut adds = 0;
        let mut dels = 0;
        let mut hunks = 0;
        for patch in [preview.work.as_slice(), preview.staged.as_slice()] {
            if patch.is_empty() {
                continue;
            }
            let (a, d) = patch_counts(patch);
            adds += a;
            dels += d;
            hunks += hunk_count(patch);
        }
        (adds, dels, hunks)
    };
    DiffMeta {
        side,
        subject,
        adds,
        dels,
        hunks,
    }
}

impl Panel {
    pub(crate) fn pointer(&mut self, x: i32, y: i32, wheel: Option<isize>) {
        if self.prompt.is_some() || self.writing.is_some() || self.stage.is_some() {
            return;
        }
        if self.geometry.preview.is_some_and(|r| inside(r, x, y)) {
            self.scroll = self
                .scroll
                .saturating_add_signed(-wheel.unwrap_or(0))
                .min(self.lines.len().saturating_sub(1));
            return;
        }
        for b in &self.geometry.boxes {
            if inside(b.rect, x, y) {
                self.tab = b.tab;
                if let Some(delta) = wheel {
                    self.move_by(-delta)
                } else {
                    let n = self.list_of(b.tab);
                    let list = &mut self.lists[n];
                    if y >= b.rows_y {
                        let row = ((y - b.rows_y) / self.geometry.step.max(1)) as usize;
                        if row < b.rows && b.first + row < list.rows.len() {
                            list.cursor = b.first + row;
                        }
                    }
                    self.select()
                }
                break;
            }
        }
    }

    fn draw_row(r: &mut Renderer, palette: &Palette, row: &Row, x: i32, y: i32, marked: bool) {
        let ink = palette.ink;
        let mint = palette.pop;
        let butter = palette.accent;
        let red = palette.special;
        let dim = palette.comment;
        if let Item::File(c) = &row.item {
            let mut chars = row.label.chars();
            if let (Some(index), Some(worktree), Some(' ')) =
                (chars.next(), chars.next(), chars.next())
            {
                let rest = chars.as_str();
                let (index_color, worktree_color) =
                    if c.conflicted() || c.status == Status::Untracked {
                        (butter, butter)
                    } else {
                        let ic = if index == ' ' { dim } else { mint };
                        let wc = match c.status.worktree() {
                            fiveed_git::Stage::Unchanged => dim,
                            _ => red,
                        };
                        (ic, wc)
                    };
                let mut a = [0u8; 4];
                let mut b = [0u8; 4];
                r.text(x, y, index.encode_utf8(&mut a), index_color, false);
                r.text(
                    x + r.cell,
                    y,
                    worktree.encode_utf8(&mut b),
                    worktree_color,
                    false,
                );
                r.text(x + 3 * r.cell, y, rest, ink, false);
                return;
            }
        }
        let color = match &row.item {
            Item::Operation(_) => red,
            Item::Branch(_) | Item::Worktree(_) if row.current => mint,
            Item::Commit(_) if marked => butter,
            _ => ink,
        };
        r.text(x, y, &row.label, color, false);
    }

    /// Draw the panel. `framed` is the Command Deck workspace chrome: there the panel
    /// fills the work area like a pane, so it never cuts across a pane behind it
    /// (`git_panel_width_percent` applies to the other themes).
    pub(crate) fn draw(
        &mut self,
        r: &mut Renderer,
        w: i32,
        h: i32,
        palette: &Palette,
        framed: bool,
    ) {
        let bg = palette.back;
        let panel = palette.panel;
        let ink = palette.ink;
        let ink2 = palette.ink2;
        let muted = palette.comment;
        let accent = palette.accent;
        let mint = palette.pop;
        let peach = palette.pop2;
        let sky = palette.preproc;
        let red = palette.special;
        let line = mix(0xffff_ffff, panel, 0.085);
        let line2 = mix(0xffff_ffff, panel, 0.18);
        let step = r.height + metrics::GIT_ROW_GAP;
        let pill_h = chrome::tag_size(r, "0 · Files", chrome::PILL).1;
        let width_percent = if framed { 100 } else { self.width };
        let layout = Layout::new(w, h, width_percent, r.cell, step, pill_h);
        let clip = r.clip;

        // Ground behind the floating panel: the overlay keeps its right-hand
        // footprint, then the rounded card sits WINDOW_PAD inside every edge.
        r.clip = layout.region;
        r.rect(layout.region, bg);
        let radius = metrics::PANE_RADIUS
            .min(layout.card.w.min(layout.card.h) / 2)
            .max(0);
        r.clip = layout.card;
        chrome::round_rect(r, layout.card, metrics::PANE_RADIUS, panel);
        if radius > 0 {
            crate::draw::rim_framed(r, layout.card, radius, palette, clip);
        } else {
            r.clip = clip;
            r.outline(layout.card, palette.margin, 0, 1);
        }
        r.clip = layout.card;

        // Pill header inside the card: mint GIT pill, path micro, and a red
        // in-progress pill on the right when an operation is running.
        let logo = chrome::tag(
            r,
            layout.content_x,
            layout.header_y,
            "GIT",
            palette.pop,
            chrome::ON_MINT,
            chrome::FILLED | chrome::PILL,
        );
        let header_text_y = layout.header_y + (layout.header_h - r.ui_height()) / 2;
        let header_x = logo.x + logo.w + metrics::PANE_GAP;
        let content_right = layout.content_x + layout.content_w;
        let mut path_limit = content_right;
        if let Some(op) = self.state.as_ref().and_then(|s| s.in_progress) {
            let text = format!("IN PROGRESS: {}", op.name());
            let (pw, _) = chrome::tag_size(r, &text, chrome::PILL);
            let px = content_right - pw;
            if px >= layout.content_x {
                pill(
                    r,
                    px,
                    layout.header_y,
                    &text,
                    red,
                    mix(red, panel, 0.12),
                    mix(red, panel, 0.28),
                );
                path_limit = px - metrics::PANE_GAP;
            }
        }
        let path_w = path_limit - header_x;
        if path_w > 0 {
            let path = fit_text(r, &self.dir.display().to_string(), path_w, true);
            r.text(header_x, header_text_y, &path, ink2, true);
        }

        let head_h = pill_h + 4;
        let list_count = fiveed_git::TABS.len();
        let list_count_i = list_count as i32;
        let top = layout.top;
        let left_w = layout.left_w;
        let col_x = layout.content_x;
        let content_bottom = layout.foot - 2;
        let body_h = (content_bottom - top).max(1);
        let narrow = layout.narrow;

        let desired: Vec<usize> = (0..list_count)
            .map(|i| {
                let n = self.list_of(i);
                let drill = self
                    .history
                    .drill
                    .as_ref()
                    .filter(|_| n == ListKind::Commits);
                let list = drill.map_or(&self.lists[n], |d| &d.list);
                list.rows.len().max(1)
            })
            .collect();

        let overhead = list_count_i * (head_h + 2 * BOX_PAD_Y) + (list_count_i - 1) * BOX_GAP;
        let fit_rows = ((body_h - overhead).max(0) / step.max(1)).max(1) as usize;
        let rows_alloc: Vec<usize> = if narrow {
            let active = self.tab.min(list_count - 1);
            let mut rows = vec![1usize; list_count];
            rows[active] = desired[active].clamp(1, 4);
            rows
        } else {
            let total: usize = desired.iter().sum();
            if total <= fit_rows {
                desired.clone()
            } else {
                let mut rows = vec![1usize; list_count];
                let mut remaining = fit_rows.saturating_sub(list_count);
                let active = self.tab.min(list_count - 1);
                let mut order = vec![active];
                for offset in 1..list_count {
                    order.push((active + offset) % list_count);
                }
                while remaining > 0 {
                    let mut progressed = false;
                    for &i in &order {
                        if remaining == 0 {
                            break;
                        }
                        if rows[i] < desired[i] {
                            rows[i] += 1;
                            remaining -= 1;
                            progressed = true;
                        }
                    }
                    if !progressed {
                        break;
                    }
                }
                rows
            }
        };

        self.geometry = Geometry {
            step,
            ..Default::default()
        };
        let mut row_y = top;
        for (i, &rows_show) in rows_alloc.iter().enumerate() {
            let active = i == self.tab;
            if narrow && !active {
                continue;
            }
            let n = self.list_of(i);
            let drill = self
                .history
                .drill
                .as_ref()
                .filter(|_| n == ListKind::Commits);
            let title = if drill.is_some() {
                "Files of the commit"
            } else {
                n.title()
            };
            let list = drill.map_or(&self.lists[n], |d| &d.list);
            let card_h = 2 * BOX_PAD_Y + head_h + rows_show as i32 * step;
            let card = Rect::new(col_x, row_y, left_w, card_h);
            let border = if active {
                mix(mint, panel, 0.45)
            } else {
                mix(0xffff_ffff, panel, 0.10)
            };
            r.clip = layout.card;
            rounded_panel(r, card, metrics::BOX_RADIUS, panel, border);
            let header_y = card.y + BOX_PAD_Y;
            let label = box_label(i, title);
            let header = if active {
                pill(r, card.x + BOX_PAD_X, header_y, &label, panel, mint, mint)
            } else {
                pill(r, card.x + BOX_PAD_X, header_y, &label, ink2, panel, line2)
            };
            let rows_y = header_y + head_h;
            r.clip = Rect::new(card.x + 1, card.y + 1, card.w - 2, card.h - 2);
            if fiveed_git::TABS[i].len() > 1 {
                r.text(header.x + header.w + 8, header_y + 4, "[ ]", muted, true);
            }
            let micro = if list.rows.is_empty() {
                "0".to_string()
            } else {
                format!(
                    "{} of {}",
                    list.cursor.min(list.rows.len() - 1) + 1,
                    list.rows.len()
                )
            };
            let micro_w = r.measure(&micro, true);
            r.text(
                card.x + card.w - BOX_PAD_X - micro_w,
                header_y + (pill_h - r.ui_height()) / 2,
                &micro,
                muted,
                true,
            );
            let first = (list.cursor + 1).saturating_sub(rows_show);
            self.geometry.boxes.push(BoxGeom {
                tab: i,
                rect: card,
                rows_y,
                rows: rows_show,
                first,
            });
            if list.rows.is_empty() {
                let empty = match n {
                    ListKind::Stash => "No stashes",
                    ListKind::Files => "No changes",
                    ListKind::Commits => "No commits",
                    ListKind::Branches => "No branches",
                    ListKind::Remotes => "No remotes",
                    ListKind::Tags => "No tags",
                    ListKind::Worktrees => "No worktrees",
                    ListKind::Submodules => "No submodules",
                    _ => "",
                };
                if !empty.is_empty() {
                    r.text(card.x + BOX_PAD_X, rows_y, empty, muted, true);
                }
            } else if let Some(state) = &self.state {
                let source = drill.map_or(&state.lists[n], |d| &d.rows);
                for (k, &index) in list.rows.iter().enumerate().skip(first).take(rows_show) {
                    let row = &source[index];
                    let yy = rows_y + step * (k - first) as i32;
                    if active && list.cursor == k {
                        rounded_panel(
                            r,
                            Rect::new(card.x + 5, yy - 1, card.w - 10, step),
                            9,
                            mix(mint, panel, 0.10),
                            mix(mint, panel, 0.35),
                        );
                    }
                    let marked =
                        matches!(&row.item, Item::Commit(h) if self.history.marked.contains(h));
                    Self::draw_row(r, palette, row, card.x + BOX_PAD_X, yy, marked);
                }
            }
            row_y += card_h + BOX_GAP;
        }

        let (pane_x, pane_y, pane_w, pane_h) = if narrow {
            (
                layout.content_x,
                row_y,
                layout.content_w,
                (content_bottom - row_y).max(1),
            )
        } else {
            let rx = col_x + left_w + metrics::PANE_GAP;
            let rw = (layout.content_x + layout.content_w - rx).max(1);
            (rx, top, rw, body_h)
        };
        let pane = Rect::new(pane_x, pane_y, pane_w, pane_h);
        r.clip = layout.card;
        rounded_panel(
            r,
            pane,
            metrics::BOX_RADIUS,
            panel,
            mix(0xffff_ffff, panel, 0.10),
        );
        self.geometry.preview = Some(pane);

        let meta = diff_meta(
            self.row(),
            &self.preview,
            self.stage.as_ref().map(|s| s.staged),
            self.help,
            self.show_log,
        );
        let label = match (meta.subject.is_empty(), meta.side) {
            (true, _) => "Diff".to_string(),
            (false, "diff") => format!("Diff · {}", meta.subject),
            (false, side) => format!("Diff · {side} · {}", meta.subject),
        };
        let diff_head_h = (pill_h + 12).max(34);
        let right_pad = 12;
        let gap_x = 6;
        let plus = format!("+{}", meta.adds);
        let minus = format!("−{}", meta.dels);
        let hunk_text = (meta.hunks > 0).then(|| {
            format!(
                "{} {}",
                meta.hunks,
                if meta.hunks == 1 { "hunk" } else { "hunks" }
            )
        });
        let hunk_w = hunk_text.as_ref().map_or(0, |text| r.measure(text, true));
        let hunk_gap = if hunk_text.is_some() { gap_x } else { 0 };
        let (pw, ph) = chrome::tag_size(r, &plus, chrome::PILL);
        let (mw, _) = chrome::tag_size(r, &minus, chrome::PILL);
        let pills_w = pw + mw + gap_x;
        let text_pad = 2 * (r.ui_height() as f32 * 0.45).round() as i32 + 2;
        let max_label =
            (pane.w - 2 * right_pad - pills_w - hunk_w - hunk_gap - gap_x - text_pad).max(0);
        let label = fit_text(r, &label, max_label, true);
        let pill_y = pane.y + (diff_head_h - ph) / 2;
        r.clip = Rect::new(pane.x + 1, pane.y + 1, pane.w - 2, pane.h - 2);
        pill(r, pane.x + right_pad, pill_y, &label, panel, mint, mint);
        let minus_x = pane.x + pane.w - right_pad - mw;
        let plus_x = minus_x - gap_x - pw;
        if let Some(text) = &hunk_text {
            let hunk_y = pane.y + (diff_head_h - r.ui_height()) / 2;
            r.text(plus_x - hunk_gap - hunk_w, hunk_y, text, muted, true);
        }
        pill(
            r,
            plus_x,
            pill_y,
            &plus,
            mint,
            mix(mint, panel, 0.10),
            mix(mint, panel, 0.28),
        );
        pill(
            r,
            minus_x,
            pill_y,
            &minus,
            red,
            mix(red, panel, 0.10),
            mix(red, panel, 0.28),
        );
        r.rect(
            Rect::new(pane.x + 1, pane.y + diff_head_h - 1, pane.w - 2, 1),
            line,
        );

        let body_x = pane.x + 1;
        let body_y = pane.y + diff_head_h;
        let body = Rect::new(
            body_x,
            body_y,
            pane.w - 2,
            (pane.h - diff_head_h - 1).max(1),
        );
        r.clip = body;
        let pad_y = 8;
        let visible = ((body.h - 2 * pad_y) / step.max(1)).max(1) as usize;
        if let Some(s) = &self.stage {
            self.scroll = self
                .scroll
                .min(s.line)
                .max((s.line + 1).saturating_sub(visible))
        }
        // The mockup's 12 px diff inset.
        let text_x = pane.x + metrics::GIT_PANE_PAD + 3;
        if self.help {
            for (i, line_text) in HELP.lines().enumerate() {
                r.text(
                    text_x,
                    body.y + pad_y + i as i32 * step,
                    line_text,
                    ink,
                    false,
                );
            }
        } else if self.show_log {
            // Newest at the bottom; an error keeps all of Git's lines.
            let mut lines = vec![("COMMAND LOG", accent)];
            for e in &self.results {
                for (i, line_text) in e.text.lines().enumerate() {
                    let color = if e.ok { ink } else { red };
                    lines.push((
                        if i == 0 {
                            line_text
                        } else {
                            line_text.trim_start()
                        },
                        color,
                    ));
                }
            }
            if self.results.is_empty() {
                lines.push(("No commands yet", ink));
            }
            // The title, then as many of the newest lines as fit.
            let skip = (lines.len() + 1).saturating_sub(visible).max(1);
            for (i, (line_text, color)) in lines[..1].iter().chain(&lines[skip..]).enumerate() {
                r.text(
                    text_x,
                    body.y + pad_y + i as i32 * step,
                    line_text,
                    *color,
                    false,
                );
            }
        } else {
            for (i, line_text) in self
                .lines
                .iter()
                .enumerate()
                .skip(self.scroll)
                .take(visible)
            {
                let yy = body.y + pad_y + step * (i - self.scroll) as i32;
                let kind = diff_line_kind(line_text);
                match kind {
                    DiffKind::Add => {
                        r.rect(
                            Rect::new(body.x, yy, body.w, step),
                            chrome::alpha(mint, 0.08),
                        );
                    }
                    DiffKind::Del => {
                        r.rect(
                            Rect::new(body.x, yy, body.w, step),
                            chrome::alpha(red, 0.08),
                        );
                    }
                    _ => {}
                }
                if self
                    .stage
                    .as_ref()
                    .is_some_and(|s| s.selection().contains(&i))
                {
                    r.rect(
                        Rect::new(body.x, yy, body.w, step),
                        chrome::alpha(mint, 0.16),
                    );
                }
                let color = match kind {
                    DiffKind::Header => peach,
                    DiffKind::Hunk => sky,
                    DiffKind::Add => mint,
                    DiffKind::Del => red,
                    DiffKind::Context => muted,
                    DiffKind::Other => ink2,
                };
                r.text(text_x, yy, line_text, color, false);
                if kind == DiffKind::Hunk
                    && let Some((number, total)) = hunk_position(&self.lines, i)
                {
                    let badge = format!("Hunk {number}/{total}");
                    let bw = r.measure(&badge, false);
                    let bx = body.x + body.w - right_pad - bw;
                    if bx > text_x {
                        let clear_x = (bx - 6).max(body.x);
                        r.rect(
                            Rect::new(clear_x, yy, body.x + body.w - clear_x, step),
                            panel,
                        );
                        r.text(bx, yy, &badge, muted, false);
                    }
                }
            }
        }

        r.clip = layout.card;
        r.rect(
            Rect::new(layout.content_x, layout.foot, layout.content_w, 1),
            line,
        );
        let running = self.writing.as_ref().map(|t| t.running());
        let status = match running {
            Some(Some(run)) if self.cancelling => Some(format!("Cancelling {}…", run.command)),
            Some(Some(run)) if run.cancellable => {
                Some(format!("Running {}…   Esc cancel", run.command))
            }
            Some(Some(run)) => Some(format!("Running {}…", run.command)),
            Some(None) => Some("Running Git command…".into()),
            None if self.reading.is_some() => Some("Reading repository…".into()),
            None if self.loading.is_some() => Some("Reading selection…".into()),
            None => None,
        };
        let text_y = layout.foot + 5;
        let left_end = if let Some(status) = &status {
            r.text(layout.content_x, text_y, status, accent, false)
        } else {
            r.text(layout.content_x, text_y, "COMMAND LOG", muted, false)
        };
        let left_end = left_end + metrics::PANE_GAP;
        let avail = content_right - left_end;
        if avail > 0 {
            let (line_text, color) = match footer_log_line(self.results.back(), &self.log) {
                Some((text, true)) => (text, red),
                Some((text, false)) => (text, ink2),
                None => ("no commands yet".to_string(), muted),
            };
            let prefix = "$ ";
            let prefix_w = r.measure(prefix, false);
            let show_prefix = avail > prefix_w + 24;
            let max_text = if show_prefix { avail - prefix_w } else { avail };
            let fitted = fit_text(r, &line_text, max_text, false);
            let width = r.measure(&fitted, false);
            let total = if show_prefix { prefix_w + width } else { width };
            let x = content_right - total;
            if show_prefix {
                r.text(x, text_y, prefix, accent, false);
            }
            let tx = x + if show_prefix { prefix_w } else { 0 };
            r.text(tx, text_y, &fitted, color, false);
        }
        if let Some(q) = &self.prompt {
            let title = q.title();
            let rows = match &q.kind {
                Question::Commit | Question::Message(..) => 7,
                Question::Menu(items) => items.len() as i32 + 1,
                _ => 2,
            };
            let yy = layout.foot - step * rows - 20;
            let pr = Rect::new(layout.content_x, yy, layout.content_w, step * rows + 18);
            r.clip = layout.card;
            rounded_panel(r, pr, 16, palette.card, line2);
            r.rect(Rect::new(pr.x + 16, pr.y, pr.w - 32, 2), accent);
            r.text(pr.x + 12, pr.y + 7, title, accent, false);
            if let Question::Menu(items) = &q.kind {
                for (i, (key, label)) in items.iter().enumerate() {
                    let yy = pr.y + 7 + step * (1 + i as i32);
                    r.text(pr.x + 12, yy, key, mint, false);
                    r.text(pr.x + 12 + 7 * r.cell, yy, label, ink, false);
                }
            } else if let Question::Choice(_, choices) = &q.kind {
                let line_text = choices
                    .iter()
                    .map(|c| format!("{} {}", c.key, c.label))
                    .chain(["Esc cancel".into()])
                    .collect::<Vec<_>>()
                    .join("    ");
                r.text(pr.x + 12, pr.y + 7 + step, &line_text, ink, false);
            } else if matches!(q.kind, Question::Confirm(..)) {
                r.text(
                    pr.x + 12,
                    pr.y + 7 + step,
                    "Y confirm    N cancel",
                    ink,
                    false,
                );
            } else {
                let end = r.text(pr.x + 12, pr.y + 7 + step, &q.text, ink, false);
                if q.multiline {
                    let lines = q.description.split('\n').collect::<Vec<_>>();
                    for (i, line_text) in
                        lines.iter().skip(lines.len().saturating_sub(4)).enumerate()
                    {
                        let y = pr.y + 7 + step * (3 + i as i32);
                        let end = r.text(pr.x + 12, y, line_text, ink, false);
                        if i + 1 == lines.len().min(4) {
                            r.rect(Rect::new(end, y, 2, step), accent)
                        }
                    }
                } else {
                    r.rect(Rect::new(end, pr.y + 7 + step, 2, step), accent)
                }
            }
        }
        r.clip = clip;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BoxGeom, DiffKind, Geometry, Layout, Panel, box_label, diff_line_kind, footer_log_line,
        hunk_count, hunk_position, patch_counts,
    };
    use crate::git::Entry;
    use crate::metrics;
    use fiveed_render::Rect;
    use std::path::PathBuf;

    #[test]
    fn layout_insets_the_card_and_columns_from_the_window_edges() {
        let (w, h) = (1280, 738);
        let layout = Layout::new(w, h, 85, 8, 22, 20);
        assert_eq!(layout.region.x, 192);
        assert_eq!(layout.region.y, metrics::TITLE_STRIP_H);
        assert_eq!(layout.region.w, 1088);
        assert_eq!(layout.region.h, h - metrics::TITLE_STRIP_H);
        assert_eq!(layout.card.x, 192 + metrics::WINDOW_PAD);
        assert_eq!(layout.card.y, metrics::TITLE_STRIP_H + metrics::WINDOW_PAD);
        assert_eq!(layout.card.x + layout.card.w, w - metrics::WINDOW_PAD);
        assert_eq!(layout.card.y + layout.card.h, h - metrics::WINDOW_PAD);
        assert_eq!(layout.content_x, layout.card.x + metrics::PANE_GAP);
        assert_eq!(
            layout.content_x + layout.content_w,
            layout.card.x + layout.card.w - metrics::PANE_GAP
        );
        assert_eq!(layout.left_w, layout.content_w * 37 / 100);
        assert!(layout.top > layout.header_y + layout.header_h);
        assert!(layout.foot > layout.top);
        assert!(layout.foot < layout.card.y + layout.card.h);
        let rx = layout.content_x + layout.left_w + metrics::PANE_GAP;
        assert!(rx > layout.content_x + layout.left_w);
        assert!(rx < layout.content_x + layout.content_w);

        let narrow = Layout::new(320, 300, 30, 8, 22, 20);
        assert!(narrow.narrow);
        assert_eq!(narrow.left_w, narrow.content_w);
    }

    #[test]
    fn framed_layout_fills_the_work_area() {
        let layout = Layout::new(1280, 790, 100, 8, 22, 20);
        let pad = metrics::WINDOW_PAD;
        assert_eq!(layout.card.x, pad);
        assert_eq!(layout.card.y, metrics::TITLE_STRIP_H + pad);
        assert_eq!(layout.card.w, 1280 - 2 * pad);
        assert_eq!(layout.card.h, 790 - metrics::TITLE_STRIP_H - 2 * pad);
    }

    #[test]
    fn pointer_hits_follow_the_layout_geometry() {
        let layout = Layout::new(1280, 738, 85, 8, 22, 20);
        let card = Rect::new(layout.content_x, layout.top, layout.left_w, 120);
        let rows_y = card.y + 30;
        let rx = layout.content_x + layout.left_w + metrics::PANE_GAP;
        let preview = Rect::new(
            rx,
            layout.top,
            layout.content_x + layout.content_w - rx,
            200,
        );
        let mut panel = Panel::new(PathBuf::from("."), 1, 85, false);
        panel.geometry = Geometry {
            boxes: vec![BoxGeom {
                tab: 2,
                rect: card,
                rows_y,
                rows: 3,
                first: 0,
            }],
            preview: Some(preview),
            step: 22,
        };
        panel.pointer(card.x + 4, rows_y + 5, None);
        assert_eq!(panel.tab, 2);
        panel.lines = (0..5).map(|i| format!("line {i}")).collect();
        panel.pointer(preview.x + 4, preview.y + 4, None);
        assert_eq!(panel.scroll, 0);
        panel.pointer(preview.x + 4, preview.y + 4, Some(-2));
        assert_eq!(panel.scroll, 2);
        panel.pointer(card.x - 1, card.y, None);
        assert_eq!(panel.tab, 2);
    }

    #[test]
    fn diff_lines_map_to_the_pastel_scheme() {
        for header in [
            "diff --git a/a.cpp b/a.cpp",
            "index 1111111..2222222 100644",
            "--- a/a.cpp",
            "+++ b/a.cpp",
            "new file mode 100644",
            "deleted file mode 100644",
            "similarity index 90%",
            "rename from a.cpp",
        ] {
            assert_eq!(diff_line_kind(header), DiffKind::Header, "{header}");
        }
        assert_eq!(diff_line_kind("@@ -1,4 +1,5 @@ fn main()"), DiffKind::Hunk);
        assert_eq!(diff_line_kind("+    let x = 1;"), DiffKind::Add);
        assert_eq!(diff_line_kind("-    let x = 0;"), DiffKind::Del);
        assert_eq!(diff_line_kind("     let y = 2;"), DiffKind::Context);
        assert_eq!(
            diff_line_kind("\\ No newline at end of file"),
            DiffKind::Other
        );
    }

    #[test]
    fn patch_counts_ignore_file_headers() {
        let patch = b"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1,2 @@\n-old\n+new\n+more\n";
        assert_eq!(patch_counts(patch), (2, 1));
    }

    #[test]
    fn box_headers_are_numbered_one_to_five() {
        let labels: Vec<String> = fiveed_git::TABS
            .iter()
            .enumerate()
            .map(|(i, lists)| box_label(i, lists[0].title()))
            .collect();
        assert_eq!(
            labels,
            [
                "1 · Status",
                "2 · Files",
                "3 · Branches",
                "4 · Commits",
                "5 · Stash"
            ]
        );
    }

    #[test]
    fn hunks_are_counted_and_numbered_in_order() {
        let patch =
            b"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-a\n+b\n@@ -8,2 +8,3 @@\n c\n+d\n";
        assert_eq!(hunk_count(patch), 2);
        assert_eq!(hunk_count(b""), 0);
        let lines: Vec<String> = [
            "diff --git a/a b/a",
            "@@ -1 +1 @@",
            "+b",
            "STAGED",
            "@@ -8,2 +8,3 @@",
            "+d",
        ]
        .iter()
        .map(|line| (*line).to_string())
        .collect();
        assert_eq!(hunk_position(&lines, 0), None);
        assert_eq!(hunk_position(&lines, 1), Some((1, 2)));
        assert_eq!(hunk_position(&lines, 2), None);
        assert_eq!(hunk_position(&lines, 3), None);
        assert_eq!(hunk_position(&lines, 4), Some((2, 2)));
        assert_eq!(hunk_position(&lines, 99), None);
    }

    #[test]
    fn footer_log_line_prefers_the_newest_result() {
        let ok = Entry {
            ok: true,
            text: "git add  a.txt\nsecond line".into(),
        };
        assert_eq!(
            footer_log_line(Some(&ok), "older"),
            Some(("git add  a.txt".into(), false))
        );
        let err = Entry {
            ok: false,
            text: "git push: denied".into(),
        };
        assert_eq!(
            footer_log_line(Some(&err), ""),
            Some(("git push: denied".into(), true))
        );
        assert_eq!(
            footer_log_line(None, "Reading failed\nmore"),
            Some(("Reading failed".into(), false))
        );
        assert_eq!(footer_log_line(None, ""), None);
    }
}
