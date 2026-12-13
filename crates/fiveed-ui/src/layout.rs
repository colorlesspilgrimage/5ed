use super::*;
use fiveed_render::Rect;

// Match MAX_VIEWS in the original editor. Depth-first leaves correspond
// to slots in Editor::panes and in each file's independent cursor array.
pub(super) const LIMIT: usize = 16;
#[derive(Default)]
pub(super) enum Layout {
    #[default]
    Leaf,
    Pair {
        vertical: bool,
        children: Box<[Layout; 2]>,
    },
}
impl Layout {
    pub(super) fn pair(vertical: bool) -> Self {
        Self::Pair {
            vertical,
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
        match self {
            Self::Leaf => panes[0].rect = Some(rect),
            Self::Pair { vertical, children } => {
                let (mut a, mut b) = (rect, rect);
                if *vertical {
                    a.w /= 2;
                    b.w -= a.w;
                    b.x += a.w
                } else {
                    a.h /= 2;
                    b.h -= a.h;
                    b.y += a.h
                }
                let (left, right) = panes.split_at_mut(children[0].len());
                children[0].arrange(left, a);
                children[1].arrange(right, b)
            }
        }
    }
}
impl Pane {
    pub(super) fn inset(&self) -> i32 {
        if self.hide_bar { 3 } else { 43 }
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
        for f in &mut self.files {
            f.views[p + 1..].rotate_right(1);
            f.views[p + 1] = f.views[p]
        }
        if self.agents.pane > p {
            self.agents.pane += 1
        }
        Ok(())
    }
    pub(super) fn close_panel(&mut self) {
        if self.panes.len() == 1 {
            return;
        }
        let p = self.active;
        self.layout.remove(p);
        self.panes.remove(p);
        for f in &mut self.files {
            f.views[p..].rotate_left(1);
            f.views[LIMIT - 1] = View::default()
        }
        self.active = p.min(self.panes.len() - 1);
        self.replay = None;
        if p == self.agents.pane || self.panes.len() == 1 {
            self.agents.shown = false
        }
        if self.agents.pane > p {
            self.agents.pane -= 1
        }
        self.agents.pane = self.agents.pane.min(self.panes.len() - 1);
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
        for f in &mut self.files {
            f.views.swap(p, other)
        }
        if self.agents.pane == p {
            self.agents.pane = other
        } else if self.agents.pane == other {
            self.agents.pane = p
        }
        self.active = other;
    }
    pub(super) fn panel_at(&self, x: i32, y: i32) -> Option<usize> {
        self.panes.iter().position(|p| {
            p.rect
                .is_some_and(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
        })
    }
    pub fn wheel(&mut self, x: i32, y: i32, lines: isize) {
        if !self.mouse_enabled || self.scroll_git(x, y, lines) || self.prompt.is_some() {
            return;
        }
        let Some(i) = self.panel_at(x, y) else { return };
        if self.agents.shown && i == self.agents.pane {
            self.scroll_agent(lines);
            return;
        }
        let pane = &mut self.panes[i];
        let b = &self.files[pane.file].doc.buffer;
        pane.top = pane
            .top
            .saturating_add_signed(-lines)
            .min(b.line_count() - 1);
        pane.scrolled = true
    }
}
