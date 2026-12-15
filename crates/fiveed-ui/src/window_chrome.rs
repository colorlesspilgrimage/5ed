//! The style of the window's own title bar, for desktops without server-side decorations.
use super::Editor;
use super::chrome;

/// Colours for the client-side title bar and resize border. `framed` is the Command Deck
/// look: the ground colour, an amber rule and framed buttons. Other themes keep the plain bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowChrome {
    pub framed: bool,
    pub ground: u32,
    pub rule: u32,
    pub ink: u32,
    pub close: u32,
}

impl Editor {
    /// The title bar style for the current theme, as the C++ build's
    /// window_chrome_style_from_theme.
    pub fn window_chrome(&self) -> WindowChrome {
        if !self.chrome_style().is_framed() {
            return WindowChrome::default();
        }
        let palette = self.palette();
        WindowChrome {
            framed: true,
            ground: palette.back,
            rule: chrome::alpha(palette.accent, 0.6),
            ink: palette.accent,
            close: palette.special,
        }
    }
}
