//! The cursor of the active pane in the 5ed mode: its shape (`style_cursor_shape`,
//! `style_cursor_width`) and its eased move (`style_anim_cursor_ms`, `style_anim_curve`),
//! as `draw_character_cursor` and `cursor_anim_rect` in 5ed_draw.cpp.
use super::Editor;
use fiveed_render::{Rect, Renderer};
use std::time::{Duration, Instant};

/// The easing curve: 0 eases out (cubic), 1 is even and 2 eases in and out (quadratic).
pub(super) fn ease(curve: u32, t: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    match curve {
        1 => t,
        2 if t < 0.5 => 2. * t * t,
        2 => 1. - 2. * (1. - t) * (1. - t),
        _ => 1. - (1. - t).powi(3),
    }
}

#[derive(Clone, Copy)]
struct Anim {
    pos: usize,
    from: [f32; 4],
    drawn: [f32; 4],
    start: Instant,
}

/// The drawn cursor rectangle of each pane, kept between frames.
#[derive(Default)]
pub(super) struct Cursors {
    anims: Vec<Option<Anim>>,
    /// A cursor is still on its way, so the next frame should come soon.
    running: bool,
}

impl Cursors {
    /// Call once a frame before the panes draw. A new pane layout forgets the old places.
    pub(super) fn frame(&mut self, panes: usize) {
        if self.anims.len() != panes {
            self.anims = vec![None; panes];
        }
        self.running = false;
    }
    /// Where the cursor of `pane` at byte `pos` is drawn at `now` when it rests at `target`.
    /// A new `pos` starts a move of `ms` milliseconds from where the cursor was last drawn.
    pub(super) fn place(
        &mut self,
        pane: usize,
        pos: usize,
        target: Rect,
        ms: u32,
        curve: u32,
        now: Instant,
    ) -> Rect {
        if pane >= self.anims.len() {
            self.anims.resize(pane + 1, None);
        }
        let to = [target.x, target.y, target.x + target.w, target.y + target.h].map(|v| v as f32);
        let anim = self.anims[pane].get_or_insert(Anim {
            pos,
            from: to,
            drawn: to,
            start: now,
        });
        if ms == 0 {
            anim.from = to;
        } else if anim.pos != pos {
            anim.from = anim.drawn;
            anim.start = now;
        }
        anim.pos = pos;
        let t = if ms == 0 {
            1.
        } else {
            now.saturating_duration_since(anim.start).as_secs_f32()
                / Duration::from_millis(ms.into()).as_secs_f32()
        };
        let mut drawn = to;
        if t < 1. {
            let e = ease(curve, t);
            for (d, (a, b)) in drawn.iter_mut().zip(anim.from.iter().zip(to)) {
                *d = a + (b - a) * e
            }
            self.running = true;
        }
        anim.drawn = drawn;
        let [x0, y0, x1, y1] = drawn.map(|v| v.round() as i32);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// The cursor inside the character cell `cell`: a block (0), a bar of `width` pixels at the
/// left (1) or a line of `width` pixels under the character (2).
pub(super) fn shaped(cell: Rect, shape: u32, width: i32) -> Rect {
    match shape {
        1 => Rect::new(cell.x, cell.y, width, cell.h),
        2 => Rect::new(cell.x, cell.y + cell.h - width, cell.w, width),
        _ => cell,
    }
}

/// The cursor styles of the theme, read once a frame.
#[derive(Clone, Copy)]
pub(super) struct Style {
    pub shape: u32,
    width: i32,
    ms: u32,
    curve: u32,
}

impl Style {
    pub(super) fn new(theme: &fiveed_config::Config) -> Self {
        let style =
            |name: &str, default: u32, max: u32| theme.number(name).unwrap_or(default).min(max);
        Self {
            shape: style("style_cursor_shape", 0, 2),
            width: style("style_cursor_width", 2, 8).max(1) as i32,
            ms: style("style_anim_cursor_ms", 0, 1000),
            curve: style("style_anim_curve", 0, 2),
        }
    }
}

impl Cursors {
    /// Draw the active cursor of `pane` at byte `pos`, resting in character cell `cell`.
    /// `rounding` rounds the block; the bar and the line are square, as in 5ed.
    pub(super) fn draw(
        &mut self,
        r: &mut Renderer,
        style: Style,
        (pane, pos): (usize, usize),
        cell: Rect,
        (color, rounding): (u32, i32),
    ) {
        let target = shaped(cell, style.shape, style.width);
        let rect = self.place(pane, pos, target, style.ms, style.curve, Instant::now());
        if style.shape == 0 {
            r.rounded(rect, color, rounding)
        } else {
            r.rect(rect, color)
        }
    }
}

impl Cursors {
    pub(super) fn running(&self) -> bool {
        self.running
    }
}

impl Editor {
    /// A cursor is moving: the application asks for another frame until it rests.
    pub fn cursor_animating(&self) -> bool {
        self.cursors.running()
    }
}
