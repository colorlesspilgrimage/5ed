//! Command Deck chrome primitives shared by the bars, the key-hint row and the listers.
use fiveed_render::{Rect, Renderer};

/// A tag drawn as a block of colour with the text in the ground colour.
pub(super) const FILLED: u8 = 1;
/// The small tag: a 1px outline at radius 3, for keycaps and flags.
pub(super) const THIN: u8 = 2;

struct Layout {
    border: i32,
    radius: i32,
    pad: (i32, i32),
    size: (i32, i32),
}

fn layout(r: &mut Renderer, text: &str, flags: u8) -> Layout {
    // The text inset is .3em by .12em (.2em by .06em when thin); the line height stands in for the em.
    let em = r.ui_height() as f32;
    let thin = flags & THIN != 0;
    let (px, py) = if thin { (0.2, 0.06) } else { (0.3, 0.12) };
    let border = if thin { 1 } else { 2 };
    let pad = ((em * px).round() as i32, (em * py).round() as i32);
    Layout {
        border,
        radius: if thin { 3 } else { 4 },
        pad,
        size: (
            r.measure(text, true) + (pad.0 + border) * 2,
            r.ui_height() + (pad.1 + border) * 2,
        ),
    }
}

pub(super) fn tag_size(r: &mut Renderer, text: &str, flags: u8) -> (i32, i32) {
    layout(r, text, flags).size
}

/// A framed label with its top left corner at (x, y). An outlined tag is filled with `ground`
/// inside its frame; a filled tag draws its text in `ground`. Returns the rectangle it covers.
pub(super) fn tag(
    r: &mut Renderer,
    x: i32,
    y: i32,
    text: &str,
    color: u32,
    ground: u32,
    flags: u8,
) -> Rect {
    let l = layout(r, text, flags);
    let rect = Rect::new(x, y, l.size.0, l.size.1);
    r.rounded(rect, color, l.radius);
    let ink = if flags & FILLED != 0 {
        ground
    } else {
        // A filled shape with the ground inside keeps straight 1px edges, unlike an outline.
        let b = l.border;
        r.rounded(
            Rect::new(x + b, y + b, rect.w - 2 * b, rect.h - 2 * b),
            ground,
            (l.radius - b).max(0),
        );
        color
    };
    r.text(
        x + l.border + l.pad.0,
        y + l.border + l.pad.1,
        text,
        ink,
        true,
    );
    rect
}

/// The same, centred on the middle of `bar`'s height.
pub(super) fn tag_in_bar(
    r: &mut Renderer,
    bar: Rect,
    x: i32,
    text: &str,
    color: u32,
    ground: u32,
    flags: u8,
) -> Rect {
    let (_, h) = tag_size(r, text, flags);
    tag(r, x, bar.y + (bar.h - h) / 2, text, color, ground, flags)
}

/// A thin keycap centred on `bar`: a `frame` outline around `inside`, with the text in `ink`.
/// The key-hint row and the listers share it.
pub(super) fn keycap(
    r: &mut Renderer,
    bar: Rect,
    x: i32,
    text: &str,
    frame: u32,
    inside: u32,
    ink: u32,
) -> Rect {
    let l = layout(r, text, THIN);
    let rect = Rect::new(x, bar.y + (bar.h - l.size.1) / 2, l.size.0, l.size.1);
    r.rounded(rect, frame, l.radius);
    let b = l.border;
    r.rounded(
        Rect::new(rect.x + b, rect.y + b, rect.w - 2 * b, rect.h - 2 * b),
        inside,
        l.radius - b,
    );
    r.text(rect.x + b + l.pad.0, rect.y + b + l.pad.1, text, ink, true);
    rect
}

/// Interface text centred on the middle of `bar`'s height. Returns the x after it.
pub(super) fn text_in_bar(r: &mut Renderer, bar: Rect, x: i32, text: &str, color: u32) -> i32 {
    let y = bar.y + (bar.h - r.ui_height()) / 2;
    r.text(x, y, text, color, true)
}

/// `color` at `alpha` (0 to 1) opacity.
pub(super) fn alpha(color: u32, alpha: f32) -> u32 {
    let a = (alpha.clamp(0., 1.) * 255. + 0.5) as u32;
    (color & 0x00ff_ffff) | (a << 24)
}
