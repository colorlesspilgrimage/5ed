use super::{Panel, Question};
use crate::metrics;
use crate::palette::Palette;
use fiveed_git::LIST_TITLES;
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
    boxes: Vec<(usize, Rect, usize)>,
    preview: Option<Rect>,
    step: i32,
}
fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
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
        for &(tab, rect, first) in &self.geometry.boxes {
            if inside(rect, x, y) {
                self.tab = tab;
                if let Some(delta) = wheel {
                    self.move_by(-delta)
                } else {
                    let row = (y - rect.y) / self.geometry.step;
                    let n = self.list_of(tab);
                    let list = &mut self.lists[n];
                    if row > 0 && first + row as usize <= list.rows.len() {
                        list.cursor = first + row as usize - 1
                    }
                    self.select()
                }
                break;
            }
        }
    }
    pub(crate) fn draw(&mut self, r: &mut Renderer, w: i32, h: i32, palette: &Palette) {
        let bg = palette.back;
        let bar = palette.bar;
        let ink = palette.ink;
        let accent = palette.accent;
        let pop = palette.pop;
        let select = palette.select;
        let red = 0xffff827a;
        let step = r.height + metrics::GIT_ROW_GAP;
        let width = w * self.width / 100;
        let x = w - width;
        let y = metrics::TITLE_STRIP_H;
        let top = y + step + metrics::GIT_HEADER_PAD;
        let foot = h - 2 * step - metrics::GIT_FOOT_PAD;
        let height = (foot - top).max(1);
        let narrow = width < 80 * r.cell || height < 10 * step;
        let left = if narrow { width } else { width * 37 / 100 };
        let clip = r.clip;
        r.clip = Rect::new(x, y, width, h - y);
        r.rect(r.clip, bg);
        r.rect(Rect::new(x, y, 2, h - y), accent);
        r.rect(Rect::new(x + 2, y, width - 2, step + 10), bar);
        r.text(x + metrics::GIT_HEADER_PAD, y + 5, "GIT", accent, false);
        let end = r.text(
            x + metrics::GIT_HEADER_PAD + 5 * r.cell,
            y + 5,
            &self.dir.display().to_string(),
            ink,
            false,
        );
        if let Some(op) = self.state.as_ref().and_then(|s| s.op.op) {
            let text = format!("IN PROGRESS: {}", op.name());
            r.text(end + 2 * r.cell, y + 5, &text, red, false);
        }
        self.geometry = Geometry {
            step,
            ..Default::default()
        };
        let mut row_y = top;
        let extra = (height / step - 10).max(0);
        for i in 0..super::TITLES.len() {
            let active = i == self.tab;
            if narrow && !active {
                continue;
            }
            let n = self.list_of(i);
            let drill = self
                .history
                .drill
                .as_ref()
                .filter(|_| n == fiveed_git::COMMITS);
            let title = if drill.is_some() {
                "Files of the commit"
            } else {
                LIST_TITLES[n]
            };
            let list = drill.map_or(&self.lists[n], |d| &d.list);
            let rows = if narrow {
                (height / step / 3).max(2)
            } else if active {
                2 + extra - extra / 3
            } else if i == 3 || (self.tab == 3 && i == 1) {
                2 + extra / 3
            } else {
                2
            };
            let rect = Rect::new(x + 3, row_y, left - 5, rows * step);
            let first = (list.cursor + 1).saturating_sub(rows as usize - 1);
            self.geometry.boxes.push((i, rect, first));
            r.clip = rect;
            r.rect(
                Rect::new(x + 3, row_y, left - 5, step),
                if active { select } else { bar },
            );
            let more = if fiveed_git::TABS[i].len() > 1 {
                "  [ ]"
            } else {
                ""
            };
            let label = format!(
                "{}  {}  {}{}  {}",
                i + 1,
                title,
                list.rows.len(),
                more,
                list.filter
            );
            r.text(
                x + 11,
                row_y,
                &label,
                if active { accent } else { pop },
                false,
            );
            if let Some(state) = &self.state {
                let source = drill.map_or(&state.lists[n], |d| &d.rows);
                for (n, &index) in list
                    .rows
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take(rows as usize - 1)
                {
                    let row = &source[index];
                    let yy = row_y + step * (1 + (n - first) as i32);
                    if active && list.cursor == n {
                        r.rect(Rect::new(x + 3, yy, left - 5, step), bar);
                        r.rect(Rect::new(x + 3, yy, 3, step), accent)
                    }
                    let color = match &row.item {
                        fiveed_git::Item::File(c) if c.conflicted() => accent,
                        fiveed_git::Item::Head if row.label.starts_with("IN PROGRESS") => red,
                        fiveed_git::Item::File(c) if !c.fully_staged() => red,
                        fiveed_git::Item::File(_) => pop,
                        fiveed_git::Item::Branch(_) if row.label.starts_with('*') => pop,
                        fiveed_git::Item::Worktree(_) if row.label.starts_with('*') => pop,
                        fiveed_git::Item::Commit(h) if self.history.marked.contains(h) => accent,
                        _ => ink,
                    };
                    r.text(x + 11, yy, &row.label, color, false);
                }
            }
            row_y += rows * step;
        }
        let pane = if narrow {
            Rect::new(x + 4, row_y, width - 4, (foot - row_y).max(1))
        } else {
            Rect::new(x + left, top, width - left, height)
        };
        self.geometry.preview = Some(pane);
        r.clip = pane;
        let visible = (pane.h / step).max(1) as usize;
        if let Some(s) = &self.stage {
            self.scroll = self
                .scroll
                .min(s.line)
                .max((s.line + 1).saturating_sub(visible))
        }
        if self.help {
            for (i, line) in HELP.lines().enumerate() {
                r.text(
                    pane.x + metrics::GIT_PANE_PAD,
                    pane.y + i as i32 * step,
                    line,
                    ink,
                    false,
                );
            }
        } else if self.show_log {
            // Newest at the bottom; an error keeps all of Git's lines.
            let mut lines = vec![("COMMAND LOG", accent)];
            for e in &self.results {
                for (i, line) in e.text.lines().enumerate() {
                    let color = if e.ok { ink } else { red };
                    lines.push((if i == 0 { line } else { line.trim_start() }, color));
                }
            }
            if self.results.is_empty() {
                lines.push(("No commands yet", ink));
            }
            // The title, then as many of the newest lines as fit.
            let skip = (lines.len() + 1).saturating_sub(visible).max(1);
            for (i, (line, color)) in lines[..1].iter().chain(&lines[skip..]).enumerate() {
                r.text(
                    pane.x + metrics::GIT_PANE_PAD,
                    pane.y + i as i32 * step,
                    line,
                    *color,
                    false,
                );
            }
        } else {
            for (i, line) in self
                .lines
                .iter()
                .enumerate()
                .skip(self.scroll)
                .take(visible)
            {
                let yy = pane.y + step * (i - self.scroll) as i32;
                if self
                    .stage
                    .as_ref()
                    .is_some_and(|s| s.selection().contains(&i))
                {
                    r.rect(Rect::new(pane.x, yy, pane.w, step), select)
                }
                let color = match line.as_bytes().first() {
                    Some(b'+') => pop,
                    Some(b'-') => red,
                    Some(b'@') => accent,
                    _ => ink,
                };
                r.text(pane.x + metrics::GIT_PANE_PAD, yy, line, color, false);
            }
        }
        r.clip = Rect::new(x + 3, y, width - 3, h - y);
        r.rect(Rect::new(x + 3, foot, width - 3, h - foot), bar);
        let running = self.writing.as_ref().map(|t| t.running());
        let status = match running {
            Some(Some(run)) if self.cancelling => format!("Cancelling {}…", run.command),
            Some(Some(run)) if run.cancellable => format!("Running {}…   Esc cancel", run.command),
            Some(Some(run)) => format!("Running {}…", run.command),
            Some(None) => "Running Git command…".into(),
            None if self.reading.is_some() => "Reading repository…".into(),
            None if self.loading.is_some() => "Reading selection…".into(),
            None => self.log.lines().next().unwrap_or("").into(),
        };
        r.text(
            x + metrics::GIT_HEADER_PAD,
            foot + 5,
            &status,
            accent,
            false,
        );
        if let Some(q) = &self.prompt {
            let title = q.title();
            let rows = match &q.kind {
                Question::Commit | Question::Message(..) => 7,
                Question::Menu(items) => items.len() as i32 + 1,
                _ => 2,
            };
            let yy = foot - step * rows - 20;
            r.rect(Rect::new(x, yy, width, step * rows + 18), bar);
            r.rect(Rect::new(x, yy, width, 2), accent);
            r.text(x + 12, yy + 7, title, accent, false);
            if let Question::Menu(items) = &q.kind {
                for (i, (key, label)) in items.iter().enumerate() {
                    let yy = yy + 7 + step * (1 + i as i32);
                    r.text(x + 12, yy, key, pop, false);
                    r.text(x + 12 + 7 * r.cell, yy, label, ink, false);
                }
            } else if let Question::Choice(_, choices) = &q.kind {
                let line = choices
                    .iter()
                    .map(|c| format!("{} {}", c.key, c.label))
                    .chain(["Esc cancel".into()])
                    .collect::<Vec<_>>()
                    .join("    ");
                r.text(x + 12, yy + 7 + step, &line, ink, false);
            } else if matches!(q.kind, Question::Confirm(..)) {
                r.text(x + 12, yy + 7 + step, "Y confirm    N cancel", ink, false);
            } else {
                let end = r.text(x + 12, yy + 7 + step, &q.text, ink, false);
                if q.multiline {
                    let lines = q.description.split('\n').collect::<Vec<_>>();
                    for (i, line) in lines.iter().skip(lines.len().saturating_sub(4)).enumerate() {
                        let y = yy + 7 + step * (3 + i as i32);
                        let end = r.text(x + 12, y, line, ink, false);
                        if i + 1 == lines.len().min(4) {
                            r.rect(Rect::new(end, y, 2, step), accent)
                        }
                    }
                } else {
                    r.rect(Rect::new(end, yy + 7 + step, 2, step), accent)
                }
            }
        }
        r.clip = clip;
    }
}
