use super::*;
use crate::metrics;
use fiveed_render::Rect;

#[derive(Clone, Copy, Default)]
pub(super) struct Pane {
    pub(super) metrics: Option<(i32, i32)>,
    pub(super) rect: Option<fiveed_render::Rect>,
    pub(super) hide_bar: bool,
    pub(super) show_scrollbar: bool,
    pub(super) scrolled: bool,
    pub(super) previous: Option<FileId>,
    pub(super) file: FileId,
    pub(super) top: usize,
    /// Wrapped row of the top line shown first.
    pub(super) sub: usize,
    pub(super) left: usize,
    /// Text columns at the last frame, the wrap width.
    pub(super) cols: usize,
}

// Match MAX_VIEWS in the original editor. Depth-first leaves correspond
// to slots in Editor::panes and in each file's independent cursor array.
pub(super) const LIMIT: usize = 16;
#[derive(Default)]
pub(super) enum Layout {
    #[default]
    Leaf,
    Pair {
        vertical: bool,
        ratio: f64,
        children: Box<[Layout; 2]>,
    },
}
impl Layout {
    pub(super) fn pair(vertical: bool) -> Self {
        Self::Pair {
            vertical,
            ratio: 0.5,
            children: Default::default(),
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::Leaf => 1,
            Self::Pair { children, .. } => children[0].len() + children[1].len(),
        }
    }
    fn target(&mut self, slot: usize) -> &mut Self {
        match self {
            Self::Leaf => self,
            Self::Pair { children, .. } => {
                let n = children[0].len();
                if slot < n {
                    children[0].target(slot)
                } else {
                    children[1].target(slot - n)
                }
            }
        }
    }
    fn remove(&mut self, slot: usize) {
        if let Self::Pair { children, .. } = self {
            let n = children[0].len();
            let side = usize::from(slot >= n);
            if matches!(children[side], Self::Leaf) {
                *self = std::mem::take(&mut children[1 - side])
            } else {
                children[side].remove(if side == 0 { slot } else { slot - n })
            }
        }
    }
    pub(super) fn arrange(&self, panes: &mut [Pane], rect: Rect) {
        self.arrange_gapped(panes, rect, 0)
    }
    /// Arrange panes inside `rect`, leaving `gap` pixels of ground between siblings.
    /// Used by the rework frame, where each pane is a rounded card on the ground.
    pub(super) fn arrange_gapped(&self, panes: &mut [Pane], rect: Rect, gap: i32) {
        match self {
            Self::Leaf => panes[0].rect = Some(rect),
            Self::Pair {
                vertical,
                children,
                ratio,
            } => {
                let (mut a, mut b) = (rect, rect);
                let gap = gap.max(0);
                if *vertical {
                    let span = (rect.w - gap).max(0);
                    a.w = (f64::from(span) * ratio).floor() as i32;
                    b.w = span - a.w;
                    b.x = a.x + a.w + gap;
                } else {
                    let span = (rect.h - gap).max(0);
                    a.h = (f64::from(span) * ratio).floor() as i32;
                    b.h = span - a.h;
                    b.y = a.y + a.h + gap;
                }
                let (left, right) = panes.split_at_mut(children[0].len());
                children[0].arrange_gapped(left, a, gap);
                children[1].arrange_gapped(right, b, gap)
            }
        }
    }
}
impl Pane {
    pub(super) fn inset(&self) -> i32 {
        if self.hide_bar {
            metrics::PANE_INSET_NO_BAR
        } else {
            metrics::PANE_INSET_BAR
        }
    }
    /// The text area below the file bar and above the status bar.
    pub(super) fn content_rect(&self, rect: Rect) -> Rect {
        let y = rect.y + self.inset();
        Rect::new(
            rect.x,
            y,
            rect.w,
            (rect.y + rect.h - metrics::STATUS_BAR_H - y).max(0),
        )
    }
}
impl Editor {
    pub(super) fn split(&mut self, vertical: bool) -> io::Result<()> {
        if self.panes.len() >= LIMIT {
            return Err(io::Error::other("All 16 panels are in use"));
        }
        let p = self.active;
        *self.layout.target(p) = Layout::pair(vertical);
        self.panes.insert(p + 1, self.panes[p]);
        for f in self.files.iter_mut() {
            f.views[p + 1..].rotate_right(1);
            f.views[p + 1] = f.views[p]
        }
        self.agents.inserted(p + 1);
        Ok(())
    }
    pub(super) fn close_panel(&mut self) {
        if self.panes.len() == 1 {
            return;
        }
        let p = self.active;
        self.layout.remove(p);
        self.panes.remove(p);
        for f in self.files.iter_mut() {
            f.views[p..].rotate_left(1);
            f.views[LIMIT - 1] = View::default()
        }
        self.active = p.min(self.panes.len() - 1);
        self.replay = None;
        self.agents.removed(p);
    }
    pub(super) fn neighbor(&self, back: bool) -> usize {
        (self.active + if back { self.panes.len() - 1 } else { 1 }) % self.panes.len()
    }
    pub(super) fn other(&mut self) -> io::Result<usize> {
        if self.panes.len() == 1 {
            self.split(true)?
        }
        Ok(self.neighbor(false))
    }
    pub(super) fn swap_panels(&mut self) {
        let p = self.active;
        let other = self.neighbor(false);
        self.panes.swap(p, other);
        for f in self.files.iter_mut() {
            f.views.swap(p, other)
        }
        self.agents.swapped(p, other);
        self.active = other;
    }
    pub(super) fn panel_at(&self, x: i32, y: i32) -> Option<usize> {
        self.panes.iter().position(|p| {
            p.rect
                .is_some_and(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
        })
    }
    pub fn wheel(&mut self, x: i32, y: i32, lines: isize) {
        if !self.pointer.mouse_enabled || self.scroll_git(x, y, lines) {
            return;
        }
        if matches!(self.focus(), Focus::Query) {
            return;
        }
        let Some(i) = self.panel_at(x, y) else { return };
        if self.agents.session(i).is_some() {
            if !self.agent_wheel(i, x, y, lines) {
                self.scroll_agent(i, lines)
            }
            return;
        }
        let shape = self.shape(i);
        let pane = &self.panes[i];
        let first = (pane.top.min(shape.b.line_count() - 1), pane.sub);
        let top = if lines < 0 {
            shape.forward(first.0, first.1, lines.unsigned_abs())
        } else {
            shape.backward(first.0, first.1, lines as usize)
        };
        let pane = &mut self.panes[i];
        (pane.top, pane.sub) = top;
        pane.scrolled = true
    }
}

#[derive(Clone, Copy)]
pub(super) struct Divider {
    boundary: usize,
    vertical: bool,
    start: i32,
    length: i32,
    offset: i32,
}

impl Layout {
    fn divider(&self, panes: &[Pane], x: i32, y: i32, base: usize, gap: i32) -> Option<Divider> {
        let Self::Pair {
            vertical, children, ..
        } = self
        else {
            return None;
        };
        let first = panes.first()?.rect?;
        let last = panes.last()?.rect?;
        if x < first.x || y < first.y || x >= last.x + last.w || y >= last.y + last.h {
            return None;
        }
        let n = children[0].len();
        let split = panes[n].rect?;
        // The drag handle sits on the ground between the two panes.
        let reach = if gap > 0 { gap / 2 + 2 } else { 4 };
        let (start, end, offset) = if *vertical {
            (first.x, last.x + last.w, x - (split.x - gap / 2))
        } else {
            (first.y, last.y + last.h, y - (split.y - gap / 2))
        };
        if offset.abs() <= reach && end > start {
            return Some(Divider {
                boundary: base + n,
                vertical: *vertical,
                start,
                length: end - start,
                offset,
            });
        }
        children[0]
            .divider(&panes[..n], x, y, base, gap)
            .or_else(|| children[1].divider(&panes[n..], x, y, base + n, gap))
    }
    fn resize(&mut self, boundary: usize, share: f64) {
        if let Self::Pair {
            children, ratio, ..
        } = self
        {
            let n = children[0].len();
            match boundary.cmp(&n) {
                std::cmp::Ordering::Less => children[0].resize(boundary, share),
                std::cmp::Ordering::Greater => children[1].resize(boundary - n, share),
                std::cmp::Ordering::Equal => *ratio = share,
            }
        }
    }
}

impl Editor {
    /// Ground between sibling panes on the rework frame; none for other styles.
    pub(super) fn gap(&self) -> i32 {
        if self.chrome_style().is_framed() {
            metrics::PANE_GAP
        } else {
            0
        }
    }
    pub fn divider_direction(&self, x: i32, y: i32) -> Option<bool> {
        if !self.pointer.mouse_enabled || matches!(self.focus(), Focus::Query | Focus::Git) {
            return None;
        }
        self.pointer
            .divider_drag
            .or_else(|| self.layout.divider(&self.panes, x, y, 0, self.gap()))
            .map(|d| d.vertical)
    }
    pub(super) fn grab_divider(&mut self, x: i32, y: i32) -> bool {
        let gap = self.gap();
        self.pointer.divider_drag = self.layout.divider(&self.panes, x, y, 0, gap);
        self.pointer.divider_drag.is_some()
    }
    pub(super) fn resize_divider(&mut self, x: i32, y: i32) -> bool {
        let Some(d) = self.pointer.divider_drag else {
            return false;
        };
        let gap = self.gap();
        let point = if d.vertical { x } else { y };
        let avail = (d.length - gap).max(1);
        let minimum = 96.min(avail / 2);
        let raw = point - d.start - d.offset - gap / 2;
        let pos = raw.clamp(minimum, avail - minimum);
        self.layout
            .resize(d.boundary, f64::from(pos) / f64::from(avail));
        true
    }
    pub fn wheel_zoom(&mut self, steps: i32) {
        if self.pointer.mouse_enabled {
            self.zoom(steps)
        }
    }
    pub(super) fn zoom(&mut self, steps: i32) {
        if matches!(self.focus(), Focus::Query | Focus::Git) {
            return;
        }
        let id = self.panes[self.active].file;
        let size = self.files[id].font_size.unwrap_or(self.font_size);
        self.resize_face(id, size.saturating_add_signed(steps).clamp(6, 128), false);
    }
    pub(super) fn resize_face(&mut self, id: FileId, size: u32, private: bool) {
        if private || self.files[id].font_size.is_some() {
            self.files[id].font_size = Some(size)
        } else {
            self.font_size = size
        }
    }
}

pub(super) const TRACK: i32 = 14;
#[derive(Clone, Copy)]
pub(super) struct Scrollbar {
    pub track: Rect,
    pub thumb: Rect,
    max: usize,
}
impl Pane {
    pub(super) fn scrollbar(&self, lines: usize) -> Option<Scrollbar> {
        let r = self.rect?;
        let (_, height) = self.metrics?;
        let content = self.content_rect(r);
        let h = content.h;
        if !self.show_scrollbar || h < 1 || r.w < TRACK {
            return None;
        }
        let visible = (h / height).max(1) as usize;
        let max = lines.saturating_sub(visible);
        let track = Rect::new(r.x + r.w - TRACK, content.y, TRACK - 1, h);
        let size = ((h as f64 * visible as f64 / lines.max(1) as f64) as i32).clamp(16.min(h), h);
        let offset =
            ((h - size) as f64 * self.top.min(max) as f64 / max.max(1) as f64).round() as i32;
        let thumb = Rect::new(track.x + 2, track.y + offset, track.w - 5, size);
        Some(Scrollbar { track, thumb, max })
    }
}
impl Editor {
    pub(super) fn grab_scrollbar(&mut self, x: i32, y: i32) -> bool {
        let pane = &self.panes[self.active];
        let Some(bar) = pane.scrollbar(self.buffer().line_count()) else {
            return false;
        };
        if x < bar.track.x || y < bar.track.y || y >= bar.track.y + bar.track.h {
            return false;
        }
        let offset = if (bar.thumb.y..bar.thumb.y + bar.thumb.h).contains(&y) {
            y - bar.thumb.y
        } else {
            bar.thumb.h / 2
        };
        self.pointer.scroll_drag = Some(offset);
        self.drag_scrollbar(y)
    }
    pub(super) fn drag_scrollbar(&mut self, y: i32) -> bool {
        let Some(offset) = self.pointer.scroll_drag else {
            return false;
        };
        let lines = self.buffer().line_count();
        let pane = &mut self.panes[self.active];
        let Some(bar) = pane.scrollbar(lines) else {
            return false;
        };
        let travel = (bar.track.h - bar.thumb.h).max(1);
        let pos = (y - offset - bar.track.y).clamp(0, travel);
        pane.top = (bar.max as f64 * pos as f64 / travel as f64).round() as usize;
        pane.sub = 0;
        pane.scrolled = true;
        true
    }
}

impl Editor {
    pub(super) fn layout_command(&mut self, cmd: Command) -> io::Result<bool> {
        let p = self.active;
        match cmd {
            BasicChangeActivePanel | ChangeActivePanel | ChangeActivePanelBackwards => {
                self.active = self.neighbor(cmd == ChangeActivePanelBackwards)
            }
            SwapPanels => self.swap_panels(),
            ClosePanel => self.close_panel(),
            OpenPanelHsplit | OpenPanelVsplit => self.split(cmd == OpenPanelVsplit)?,
            ShowScrollbar | HideScrollbar => self.panes[p].show_scrollbar = cmd == ShowScrollbar,
            ToggleFilebar | HideFilebar | ShowFilebar => {
                self.panes[p].hide_bar =
                    cmd == HideFilebar || (cmd == ToggleFilebar && !self.panes[p].hide_bar)
            }
            ViewBufferOtherPanel => {
                let other = self.other()?;
                let id = self.panes[p].file;
                let view = self.files[id].views[p];
                self.files[id].views[other] = view;
                self.show(other, id)
            }
            SetFaceSize | SetFaceSizeThisBuffer => self.ask(cmd),
            IncreaseFaceSize => self.zoom(1),
            DecreaseFaceSize => self.zoom(-1),
            CenterView => {
                let id = self.panes[p].file;
                let pos = self.files[id].views[p].cursor;
                let shape = self.shape(p);
                let (line, sub, _) = shape.locate(pos);
                let top = shape.backward(line, sub, self.session.rows / 2);
                (self.panes[p].top, self.panes[p].sub) = top;
                self.panes[p].scrolled = true
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
