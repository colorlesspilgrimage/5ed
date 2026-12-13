//! The window's own title bar and resize border, for compositors without server-side
//! decorations (GNOME) or when FIVEED_DECORATIONS=client. It follows the C++ Wayland
//! backend: a 34px bar with minimize, maximize and close buttons and a 6px resize border,
//! styled from the theme. Everything here is in logical pixels.
use fiveed_render::{Rect, Renderer};
use fiveed_ui::WindowChrome;
use std::time::{Duration, Instant};
use winit::window::{CursorIcon, ResizeDirection};

pub const BORDER: i32 = 6;
pub const TITLE: i32 = 34;
pub const BUTTON_W: i32 = 42;
/// The pixel size of the title text.
pub const TITLE_SIZE: u32 = 14;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The editor's own area.
    None,
    Title,
    Minimize,
    Maximize,
    Close,
    Edge(ResizeDirection),
}
impl Hit {
    fn button(self) -> bool {
        matches!(self, Hit::Minimize | Hit::Maximize | Hit::Close)
    }
    pub fn cursor(self) -> CursorIcon {
        use ResizeDirection::*;
        match self {
            Hit::Edge(North) => CursorIcon::NResize,
            Hit::Edge(South) => CursorIcon::SResize,
            Hit::Edge(East) => CursorIcon::EResize,
            Hit::Edge(West) => CursorIcon::WResize,
            Hit::Edge(NorthEast) => CursorIcon::NeResize,
            Hit::Edge(NorthWest) => CursorIcon::NwResize,
            Hit::Edge(SouthEast) => CursorIcon::SeResize,
            Hit::Edge(SouthWest) => CursorIcon::SwResize,
            _ => CursorIcon::Default,
        }
    }
}

/// The window states the decorations depend on. Winit does not report tiling, so a tiled
/// window keeps its border.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub maximized: bool,
    pub fullscreen: bool,
    pub focused: bool,
}

/// What a click on the decorations asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Move,
    Resize(ResizeDirection),
    ToggleMaximized,
    Minimize,
    Close,
}

#[derive(Default)]
pub struct Decorations {
    pub active: bool,
    /// The renderer face for the title, once loaded.
    pub face: Option<usize>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    last_title_click: Option<Instant>,
}

/// FIVEED_DECORATIONS=client or server forces a choice; otherwise the window draws its own
/// decorations only when the compositor has none.
pub fn wanted(choice: Option<&str>, server_available: impl FnOnce() -> bool) -> bool {
    match choice {
        Some("client") => true,
        Some("server") => false,
        _ => !server_available(),
    }
}

impl Decorations {
    /// Left, top, right and bottom insets of the editor area.
    pub fn insets(&self, s: State) -> [i32; 4] {
        if !self.active || s.fullscreen {
            [0; 4]
        } else if s.maximized {
            [0, TITLE, 0, 0]
        } else {
            [BORDER, TITLE, BORDER, BORDER]
        }
    }
    /// The editor's area in a window of `w` by `h`.
    pub fn content(&self, w: i32, h: i32, s: State) -> Rect {
        let [l, t, r, b] = self.insets(s);
        Rect::new(l, t, (w - l - r).max(1), (h - t - b).max(1))
    }
    pub fn hit(&self, x: i32, y: i32, w: i32, h: i32, s: State) -> Hit {
        if !self.active || s.fullscreen {
            return Hit::None;
        }
        if !s.maximized {
            use ResizeDirection::*;
            let corner = 2 * BORDER;
            let side = |west, east, middle| {
                if x < corner {
                    west
                } else if x >= w - corner {
                    east
                } else {
                    middle
                }
            };
            if y < BORDER {
                return Hit::Edge(side(NorthWest, NorthEast, North));
            }
            if y >= h - BORDER {
                return Hit::Edge(side(SouthWest, SouthEast, South));
            }
            if x < BORDER {
                return Hit::Edge(West);
            }
            if x >= w - BORDER {
                return Hit::Edge(East);
            }
        }
        if y >= TITLE {
            return Hit::None;
        }
        let first = buttons_left(w, s);
        match (x - first).div_euclid(BUTTON_W) {
            0 => Hit::Minimize,
            1 => Hit::Maximize,
            2 => Hit::Close,
            _ => Hit::Title,
        }
    }
    /// The pointer moved to `hit`. Returns true when the bar needs redrawing.
    pub fn hover(&mut self, hit: Hit) -> bool {
        let old = self.hover.replace(hit).unwrap_or(Hit::None);
        old != hit && (old.button() || hit.button())
    }
    pub fn leave(&mut self) -> bool {
        self.hover(Hit::None)
    }
    pub fn hit_title(&self) -> bool {
        self.hover == Some(Hit::Title)
    }
    /// A button was pressed and waits for its release.
    pub fn pressing(&self) -> bool {
        self.pressed.is_some()
    }
    /// The pointer is over the decorations rather than the editor.
    pub fn hovered(&self) -> bool {
        self.hover.is_some_and(|h| h != Hit::None)
    }
    pub fn press(&mut self, now: Instant) -> Option<Action> {
        let hit = self.hover.unwrap_or(Hit::None);
        self.pressed = Some(hit);
        match hit {
            Hit::Title => {
                if self
                    .last_title_click
                    .take()
                    .is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK)
                {
                    Some(Action::ToggleMaximized)
                } else {
                    self.last_title_click = Some(now);
                    self.pressed = None;
                    Some(Action::Move)
                }
            }
            Hit::Edge(d) => {
                self.pressed = None;
                Some(Action::Resize(d))
            }
            _ => None,
        }
    }
    /// A button acts when the press and the release land on it.
    pub fn release(&mut self) -> Option<Action> {
        let pressed = self.pressed.take()?;
        if Some(pressed) != self.hover {
            return None;
        }
        match pressed {
            Hit::Minimize => Some(Action::Minimize),
            Hit::Maximize => Some(Action::ToggleMaximized),
            Hit::Close => Some(Action::Close),
            _ => None,
        }
    }

    /// Draw the bar and border over a window of `w` by `h` logical pixels.
    pub fn draw(
        &self,
        r: &mut Renderer,
        (w, h): (i32, i32),
        s: State,
        style: WindowChrome,
        title: &str,
    ) {
        if !self.active || s.fullscreen {
            return;
        }
        let bordered = !s.maximized;
        let framed = style.framed;
        let ground = style.ground | 0xff00_0000;
        let (bar, line, ink) = if framed {
            let ink = over(style.ink, ground);
            let ink = if s.focused {
                ink
            } else {
                mix(ink, ground, 0.5)
            };
            (ground, mix(ink, ground, 0.3), ink)
        } else if s.focused {
            (0xff2b2b2b, 0xff4a4a4a, 0xffd6d6d6)
        } else {
            (0xff1e1e1e, 0xff4a4a4a, 0xff808080)
        };
        // The border. C++ leaves it see-through outside a hairline, but this surface is opaque.
        if bordered {
            r.rect(Rect::new(0, TITLE, BORDER, h - TITLE), bar);
            r.rect(Rect::new(w - BORDER, TITLE, BORDER, h - TITLE), bar);
            r.rect(Rect::new(0, h - BORDER, w, BORDER), bar);
            r.rect(Rect::new(0, 0, 1, h), line);
            r.rect(Rect::new(w - 1, 0, 1, h), line);
            r.rect(Rect::new(0, h - 1, w, 1), line);
        }
        r.rect(Rect::new(0, 0, w, TITLE), bar);
        if bordered {
            r.rect(Rect::new(0, 0, w, 1), line);
            r.rect(Rect::new(0, 0, 1, TITLE), line);
            r.rect(Rect::new(w - 1, 0, 1, TITLE), line);
        }
        let rule = if framed { 2 } else { 1 };
        r.rect(
            Rect::new(0, TITLE - rule, w, rule),
            if framed {
                over(style.rule, ground)
            } else {
                line
            },
        );
        let first = buttons_left(w, s);
        if let Some(face) = self.face {
            let x = (if bordered { BORDER } else { 0 }) + 8;
            let bar_h = TITLE - if framed { 2 } else { 0 };
            let y = (bar_h - r.line_height(face)) / 2;
            let clip = r.clip;
            r.clip = Rect::new(x, 0, (first - 8 - x).max(0), TITLE);
            r.text_in(face, x, y, title, ink);
            r.clip = clip;
        }
        for (i, kind) in [Hit::Minimize, Hit::Maximize, Hit::Close]
            .into_iter()
            .enumerate()
        {
            let x0 = first + i as i32 * BUTTON_W;
            let hover = self.hover == Some(kind);
            if framed {
                let mut color = if kind == Hit::Close {
                    over(style.close, ground)
                } else {
                    ink
                };
                // As in C++, unfocused buttons dim once more on top of the dimmed ink.
                if !s.focused {
                    color = mix(color, ground, 0.5);
                }
                framed_button(
                    r,
                    kind,
                    x0 + BUTTON_W / 2,
                    (TITLE - 2) / 2,
                    color,
                    ground,
                    hover,
                );
            } else {
                if hover {
                    let back = if kind == Hit::Close {
                        0xffc42b1c
                    } else {
                        0xff454545
                    };
                    r.rect(Rect::new(x0, 0, BUTTON_W, TITLE - 1), back);
                }
                let glyph = if hover && kind == Hit::Close {
                    0xffffffff
                } else {
                    ink
                };
                plain_button(r, kind, x0 + BUTTON_W / 2, TITLE / 2, glyph, s.maximized);
            }
        }
    }
}

fn buttons_left(w: i32, s: State) -> i32 {
    w - if s.maximized { 0 } else { BORDER } - 3 * BUTTON_W
}

/// `color` over `ground` by `amount`, opaque.
fn mix(color: u32, ground: u32, amount: f32) -> u32 {
    let mut out = 0xff00_0000;
    for shift in [0, 8, 16] {
        let c = ((color >> shift) & 0xff) as f32;
        let g = ((ground >> shift) & 0xff) as f32;
        out |= (((g + (c - g) * amount + 0.5) as u32) & 0xff) << shift;
    }
    out
}
/// A colour with alpha, over the ground.
fn over(color: u32, ground: u32) -> u32 {
    mix(color, ground, (color >> 24) as f32 / 255.)
}

/// A diagonal stroke from (x0, y0) to (x1, y1), `thick` pixels wide.
fn line(r: &mut Renderer, (x0, y0): (i32, i32), (x1, y1): (i32, i32), thick: i32, color: u32) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let x = x0 + (x1 - x0) * i / steps;
        let y = y0 + (y1 - y0) * i / steps;
        r.rect(Rect::new(x - thick / 2, y - thick / 2, thick, thick), color);
    }
}

/// The Command Deck's buttons: 24 by 20 frames, 2px at radius 4, filled when hovered with
/// the glyph in the ground colour.
fn framed_button(
    r: &mut Renderer,
    kind: Hit,
    cx: i32,
    cy: i32,
    color: u32,
    ground: u32,
    hover: bool,
) {
    let frame = Rect::new(cx - 12, cy - 10, 24, 20);
    r.rounded(frame, color, 4);
    if !hover {
        r.rounded(Rect::new(frame.x + 2, frame.y + 2, 20, 16), ground, 2);
    }
    let glyph = if hover { ground } else { color };
    let half = 4;
    match kind {
        Hit::Minimize => r.rect(Rect::new(cx - half, cy + half - 2, 2 * half, 2), glyph),
        Hit::Maximize => {
            r.rect(Rect::new(cx - half, cy - half, 2 * half, 2), glyph);
            r.rect(Rect::new(cx - half, cy + half - 1, 2 * half, 1), glyph);
            r.rect(Rect::new(cx - half, cy - half, 1, 2 * half), glyph);
            r.rect(Rect::new(cx + half - 1, cy - half, 1, 2 * half), glyph);
        }
        _ => {
            line(r, (cx - half, cy - half), (cx + half, cy + half), 2, glyph);
            line(r, (cx - half, cy + half), (cx + half, cy - half), 2, glyph);
        }
    }
}

/// The plain bar's buttons: 1px glyphs, a second square behind the first when maximized.
fn plain_button(r: &mut Renderer, kind: Hit, cx: i32, cy: i32, color: u32, maximized: bool) {
    let half = 5;
    let square = |r: &mut Renderer, x0: i32, y0: i32, x1: i32, y1: i32| {
        r.rect(Rect::new(x0, y0, x1 - x0, 1), color);
        r.rect(Rect::new(x0, y1 - 1, x1 - x0, 1), color);
        r.rect(Rect::new(x0, y0, 1, y1 - y0), color);
        r.rect(Rect::new(x1 - 1, y0, 1, y1 - y0), color);
    };
    match kind {
        Hit::Minimize => r.rect(Rect::new(cx - half, cy + half - 1, 2 * half, 1), color),
        Hit::Maximize if maximized => {
            let d = 2;
            r.rect(Rect::new(cx - half + d, cy - half, 2 * half - d, 1), color);
            r.rect(Rect::new(cx + half - 1, cy - half, 1, 2 * half - d), color);
            square(r, cx - half, cy - half + d, cx + half - d, cy + half);
        }
        Hit::Maximize => square(r, cx - half, cy - half, cx + half, cy + half),
        _ => {
            line(r, (cx - half, cy - half), (cx + half, cy + half), 1, color);
            line(r, (cx - half, cy + half), (cx + half, cy - half), 1, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FLOATING: State = State {
        maximized: false,
        fullscreen: false,
        focused: true,
    };

    #[test]
    fn choice_follows_the_environment_then_the_compositor() {
        assert!(wanted(Some("client"), || true));
        assert!(!wanted(Some("server"), || false));
        assert!(wanted(None, || false));
        assert!(!wanted(Some("other"), || true));
    }

    #[test]
    fn layout_and_hits_match_the_cpp_backend() {
        let mut d = Decorations {
            active: true,
            ..Default::default()
        };
        let (w, h) = (1212, 800);
        let c = d.content(w, h, FLOATING);
        assert_eq!((c.x, c.y, c.w, c.h), (6, 34, 1200, 760));
        let max = State {
            maximized: true,
            ..FLOATING
        };
        let c = d.content(w, h, max);
        assert_eq!((c.x, c.y, c.w, c.h), (0, 34, 1212, 766));
        assert_eq!(
            d.hit(3, 3, w, h, FLOATING),
            Hit::Edge(ResizeDirection::NorthWest)
        );
        assert_eq!(
            d.hit(600, 2, w, h, FLOATING),
            Hit::Edge(ResizeDirection::North)
        );
        assert_eq!(
            d.hit(600, 798, w, h, FLOATING),
            Hit::Edge(ResizeDirection::South)
        );
        assert_eq!(
            d.hit(1209, 400, w, h, FLOATING),
            Hit::Edge(ResizeDirection::East)
        );
        assert_eq!(d.hit(600, 20, w, h, FLOATING), Hit::Title);
        assert_eq!(d.hit(600, 400, w, h, FLOATING), Hit::None);
        // Buttons are the last three 42px cells before the right border.
        assert_eq!(d.hit(w - 6 - 1, 20, w, h, FLOATING), Hit::Close);
        assert_eq!(d.hit(w - 6 - 43, 20, w, h, FLOATING), Hit::Maximize);
        assert_eq!(d.hit(w - 6 - 126, 20, w, h, FLOATING), Hit::Minimize);
        assert_eq!(d.hit(w - 1, 20, w, h, max), Hit::Close);
        assert_eq!(d.hit(3, 3, w, h, max), Hit::Title);
        let full = State {
            fullscreen: true,
            ..FLOATING
        };
        assert_eq!(d.insets(full), [0; 4]);
        assert_eq!(d.hit(600, 20, w, h, full), Hit::None);
        d.active = false;
        assert_eq!(d.insets(FLOATING), [0; 4]);
    }

    #[test]
    fn buttons_act_on_release_and_the_title_double_click_maximizes() {
        let mut d = Decorations {
            active: true,
            ..Default::default()
        };
        assert!(d.hover(Hit::Close));
        assert_eq!(d.press(Instant::now()), None);
        assert!(d.hover(Hit::Maximize));
        assert_eq!(d.release(), None);
        assert_eq!(d.press(Instant::now()), None);
        assert_eq!(d.release(), Some(Action::ToggleMaximized));
        assert!(d.hover(Hit::Title));
        assert!(!d.hover(Hit::Title));
        let t = Instant::now();
        assert_eq!(d.press(t), Some(Action::Move));
        assert_eq!(
            d.press(t + Duration::from_millis(200)),
            Some(Action::ToggleMaximized)
        );
        assert_eq!(d.press(t + Duration::from_secs(2)), Some(Action::Move));
        d.hover(Hit::Edge(ResizeDirection::South));
        assert_eq!(d.press(t), Some(Action::Resize(ResizeDirection::South)));
        assert!(d.hovered());
        d.leave();
        assert!(!d.hovered());
    }
}
