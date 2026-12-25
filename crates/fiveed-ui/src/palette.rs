//! The resolved theme palette: every draw path reads named fields instead of
//! resolving `defcolor_*` keys (and their fallbacks) in place.
use super::{Editor, ViewContext};
use fiveed_config::{Config, Value};
use std::rc::Rc;

const DEFAULT_BACK: u32 = 0xff0d1215;
const DEFAULT_BAR: u32 = 0xff151d21;
const DEFAULT_MARGIN: u32 = 0xff2a373c;
const DEFAULT_HOVER: u32 = 0xff43575b;
const DEFAULT_INK: u32 = 0xffd6e8e3;
const DEFAULT_DIM: u32 = 0xff71868c;
const DEFAULT_ACCENT: u32 = 0xffffb454;
const DEFAULT_POP: u32 = 0xff62e5b2;
const DEFAULT_POP2: u32 = 0xffb3c4c4;
const DEFAULT_COMMENT: u32 = 0xff839c9f;
const DEFAULT_STRING: u32 = 0xff9be5b1;
const DEFAULT_SPECIAL: u32 = 0xffff8482;
const DEFAULT_SELECT: u32 = 0xff245447;

/// Every theme colour used by the interface, resolved once per frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Palette {
    pub back: u32,
    /// Pane / box surface, distinct from the `back` ground.
    pub panel: u32,
    pub bar: u32,
    pub margin: u32,
    pub hover: u32,
    /// Raised card / hover surface.
    pub card: u32,
    pub ink: u32,
    /// Secondary ink for hint labels and supporting text.
    pub ink2: u32,
    pub dim: u32,
    pub selected_ink: u32,
    pub accent: u32,
    pub cursor: u32,
    pub mark: u32,
    pub at_cursor: u32,
    pub pop: u32,
    pub pop2: u32,
    pub comment: u32,
    pub str_constant: u32,
    pub keyword: u32,
    pub int_constant: u32,
    pub float_constant: u32,
    pub preproc: u32,
    pub special: u32,
    pub ghost: u32,
    pub cursor_line: u32,
    pub select: u32,
    pub list_active: [u32; 2],
    pub list_item: [u32; 2],
    back_cycle: Rc<[Option<u32>]>,
    text_cycle: Rc<[Option<u32>]>,
}

fn color(theme: &Config, key: &str, slot: usize, default: u32) -> u32 {
    theme.color(key, slot).unwrap_or(default)
}

/// Longest colour cycle kept from a theme; extra entries would only make
/// palette resolution allocate and look up per frame.
const MAX_CYCLE: usize = 1024;

/// Resolve a cycling theme colour (a scalar, named reference or list) for every slot.
fn cycle(theme: &Config, key: &str) -> Vec<Option<u32>> {
    let len = match theme.get(key) {
        Some(Value::List(entries)) => entries.len().min(MAX_CYCLE),
        Some(_) => 1,
        None => 0,
    };
    (0..len).map(|slot| theme.color(key, slot)).collect()
}

fn cycle_at(cycle: &[Option<u32>], slot: usize) -> Option<u32> {
    if cycle.is_empty() {
        return None;
    }
    cycle.get(slot % cycle.len()).copied().flatten()
}

impl Palette {
    pub(super) fn resolve(theme: &Config) -> Self {
        let back = color(theme, "defcolor_back", 0, DEFAULT_BACK);
        let bar = color(theme, "defcolor_bar", 0, DEFAULT_BAR);
        let margin = color(theme, "defcolor_margin", 0, DEFAULT_MARGIN);
        let ink = color(theme, "defcolor_text_default", 0, DEFAULT_INK);
        let dim = color(theme, "defcolor_line_numbers_text", 0, DEFAULT_DIM);
        let accent = color(theme, "defcolor_base", 0, DEFAULT_ACCENT);
        let select = color(theme, "defcolor_highlight", 0, DEFAULT_SELECT);
        Self {
            back,
            panel: color(theme, "defcolor_panel", 0, bar),
            bar,
            margin,
            hover: color(theme, "defcolor_margin_hover", 0, DEFAULT_HOVER),
            card: color(theme, "defcolor_card", 0, bar),
            ink,
            ink2: color(theme, "defcolor_ink2", 0, dim),
            dim,
            selected_ink: color(theme, "defcolor_at_highlight", 0, ink),
            accent,
            cursor: color(theme, "defcolor_cursor", 0, accent),
            mark: color(theme, "defcolor_mark", 0, accent),
            at_cursor: color(theme, "defcolor_at_cursor", 0, back),
            pop: color(theme, "defcolor_pop1", 0, DEFAULT_POP),
            pop2: color(theme, "defcolor_pop2", 0, DEFAULT_POP2),
            comment: color(theme, "defcolor_comment", 0, DEFAULT_COMMENT),
            str_constant: color(theme, "defcolor_str_constant", 0, DEFAULT_STRING),
            keyword: color(theme, "defcolor_keyword", 0, ink),
            int_constant: color(theme, "defcolor_int_constant", 0, ink),
            float_constant: color(theme, "defcolor_float_constant", 0, ink),
            preproc: color(theme, "defcolor_preproc", 0, ink),
            special: color(theme, "defcolor_special_character", 0, DEFAULT_SPECIAL),
            ghost: color(theme, "defcolor_ghost_character", 0, dim),
            cursor_line: color(theme, "defcolor_highlight_cursor_line", 0, bar),
            select,
            list_active: [
                color(theme, "defcolor_list_item_active", 0, select),
                color(theme, "defcolor_list_item_active", 1, select),
            ],
            list_item: [
                color(theme, "defcolor_list_item", 0, back),
                color(theme, "defcolor_list_item", 1, back),
            ],
            back_cycle: cycle(theme, "defcolor_back_cycle").into(),
            text_cycle: cycle(theme, "defcolor_text_cycle").into(),
        }
    }

    pub(super) fn back_cycle(&self, slot: usize) -> Option<u32> {
        cycle_at(&self.back_cycle, slot)
    }

    pub(super) fn text_cycle(&self, slot: usize) -> Option<u32> {
        cycle_at(&self.text_cycle, slot)
    }
}

impl Editor {
    pub(super) fn palette(&self) -> Palette {
        self.themes
            .palette
            .clone()
            .unwrap_or_else(|| Palette::resolve(&self.theme))
    }

    /// A `style_*` setting, with the build config as fallback, clamped to `max`.
    pub(super) fn style(&self, name: &str, default: u32, max: u32) -> u32 {
        style_number(&self.theme, &self.build.settings, name, default, max)
    }
}

/// Look up `style_<name>` without allocating the key on every call.
fn style_number(
    theme: &fiveed_config::Config,
    build: &fiveed_config::Config,
    name: &str,
    default: u32,
    max: u32,
) -> u32 {
    let bytes = name.as_bytes();
    let number = if bytes.len() <= 57 {
        let mut buf = [0u8; 64];
        buf[..6].copy_from_slice(b"style_");
        buf[6..6 + bytes.len()].copy_from_slice(bytes);
        let key = std::str::from_utf8(&buf[..6 + bytes.len()]).ok();
        key.and_then(|key| theme.number(key))
            .or_else(|| build.number(name))
    } else {
        theme
            .number(&format!("style_{name}"))
            .or_else(|| build.number(name))
    };
    number.unwrap_or(default).min(max)
}

impl ViewContext<'_> {
    /// A `style_*` setting, with the build config as fallback, clamped to `max`.
    pub(super) fn style(&self, name: &str, default: u32, max: u32) -> u32 {
        style_number(self.theme, &self.build.settings, name, default, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_cycle_lookup_at_any_depth_is_bounded() {
        let source = "defcolor_back_cycle = {111, 222, 333}; defcolor_text_cycle = {444, 555};";
        let cfg = Config::parse(source).unwrap();
        let palette = Palette::resolve(&cfg);
        assert_eq!(palette.back_cycle(0), Some(111));
        assert_eq!(palette.back_cycle(3), palette.back_cycle(0));
        assert_eq!(
            palette.back_cycle(usize::MAX),
            palette.back_cycle(usize::MAX % 3)
        );
        assert_eq!(
            palette.text_cycle(usize::MAX),
            palette.text_cycle(usize::MAX % 2)
        );
    }

    #[test]
    fn giant_colour_cycles_are_capped() {
        let source = format!(
            "defcolor_back_cycle = {{{}}}; defcolor_back = 1;",
            "1,".repeat(5000)
        );
        let cfg = Config::parse(&source).unwrap();
        let palette = Palette::resolve(&cfg);
        assert_eq!(palette.back_cycle.len(), MAX_CYCLE);
        assert!(palette.back_cycle(0).is_some());
    }
}
