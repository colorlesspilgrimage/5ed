//! The style of the window's own title bar, for desktops without server-side decorations.
use super::Editor;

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
        if self.theme.number("style_workspace_chrome") != Some(2) {
            return WindowChrome::default();
        }
        let amber = self.theme.number("defcolor_base").unwrap_or(0xffffb454);
        WindowChrome {
            framed: true,
            ground: self.theme.number("defcolor_back").unwrap_or(0xff0d1215),
            rule: super::chrome::alpha(amber, 0.6),
            ink: amber,
            close: self
                .theme
                .number("defcolor_special_character")
                .unwrap_or(0xffff8482),
        }
    }
}
