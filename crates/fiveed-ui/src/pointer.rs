//! Pointer input: clicks, drags and cursor placement.
use super::*;

impl Editor {
    pub fn click(&mut self, x: i32, y: i32, cell: i32, height: i32, ui_h: i32) {
        self.end_drag();
        if !self.pointer.mouse_enabled {
            return;
        }
        match self.focus() {
            Focus::Git => {
                if let Some(g) = self.git.as_mut().filter(|g| g.focus) {
                    g.pointer(x, y, None);
                }
                return;
            }
            Focus::Query => {
                // Only the framed lister's fold flap reacts to a click; the
                // query owns everything else in the pane.
                self.lister_flap_click(x, y, ui_h);
                return;
            }
            Focus::Agent(_) | Focus::Editor => (),
        }
        if self.grab_divider(x, y) {
            return;
        }
        let Some(i) = self.panel_at(x, y) else { return };
        self.active = i;
        if self.agent_button(x, y, 0, true) || self.agent_focused() || self.grab_scrollbar(x, y) {
            return;
        }
        self.place_cursor(x, y, cell, height);
    }
    fn place_cursor(&mut self, x: i32, y: i32, cell: i32, height: i32) {
        self.replay = None;
        self.agents.activity = None;
        let pane = self.panes[self.active];
        let f = &mut self.files[pane.file];
        let b = &f.doc.buffer;
        let Some(rect) = pane.rect else {
            debug_assert!(false, "pointer placed before layout arranged the pane");
            return;
        };
        let (cell, height) = pane.metrics.unwrap_or((cell, height));
        let top = rect.y + pane.inset();
        if y < top || y >= rect.y + rect.h - metrics::STATUS_BAR_H {
            return;
        }
        let wrapping = f.wraps(self.view.wrap_code, self.view.wrap_output) && pane.cols > 0;
        let shape = f.shape(wrapping, pane.cols, self.view.tab, self.view.regular_indent);
        let first = (pane.top.min(b.line_count().saturating_sub(1)), pane.sub);
        let (line, sub) = shape.forward(first.0, first.1, ((y - top) / height) as usize);
        let left = rect.x + draw::gutter(self.view.numbers, b, cell);
        let col = pane.left + ((x - left).max(0) / cell) as usize;
        let rows = shape.rows(line);
        let Some(row) = rows.get(sub.min(rows.len().saturating_sub(1))) else {
            debug_assert!(false, "a line always has at least one row");
            return;
        };
        let pos = shape.position_in(row, col);
        f.views[self.active].cursor = pos;
        if self.session.notepad {
            f.views[self.active].mark = None
        }
        self.pointer.drag_anchor = Some((self.active, pos))
    }
    pub fn end_drag(&mut self) {
        self.pointer.drag_anchor = None;
        self.pointer.divider_drag = None;
        self.pointer.scroll_drag = None;
        for t in self.agents.sessions_mut() {
            t.select_finish()
        }
    }
    pub fn drag(&mut self, x: i32, y: i32, cell: i32, height: i32) -> bool {
        if self.resize_divider(x, y) || self.drag_scrollbar(y) {
            return true;
        }
        let Some((i, start)) = self.pointer.drag_anchor else {
            return false;
        };
        if self.panel_at(x, y) != Some(i) || self.focus() == Focus::Query || self.active != i {
            return false;
        }
        self.place_cursor(x, y, cell, height);
        self.pointer.drag_anchor = Some((i, start));
        let file = &mut self.files[self.panes[i].file];
        file.views[i].mark = Some(start.min(file.doc.buffer.len()));
        true
    }
}
