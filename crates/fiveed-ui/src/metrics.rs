//! Command Deck chrome geometry and spacing, shared by layout and drawing.

/// Height of the window title strip at the top of the frame.
pub(super) const TITLE_STRIP_H: i32 = 43;
/// Baseline and left padding of the title strip text.
pub(super) const TITLE_TEXT_Y: i32 = 12;
pub(super) const TITLE_LOGO_X: i32 = 12;
pub(super) const TITLE_HEADING_X: i32 = 58;
/// Right offsets of the panel/file counts and the FPS meter in the title strip.
pub(super) const TITLE_COUNTS_OFFSET: i32 = 152;
pub(super) const TITLE_FPS_OFFSET: i32 = 230;

/// Height of a panel's file bar.
pub(super) const FILE_BAR_H: i32 = 36;
pub(super) const FILE_BAR_TEXT_Y: i32 = 9;
pub(super) const FILE_BAR_PAD_X: i32 = 12;
pub(super) const FILE_BAR_KIND_OFFSET: i32 = 44;
/// Content offset inside a panel: below the file bar, or the small gap without one.
pub(super) const PANE_INSET_BAR: i32 = 43;
pub(super) const PANE_INSET_NO_BAR: i32 = 3;

/// Height of a panel's status bar.
pub(super) const STATUS_BAR_H: i32 = 28;
pub(super) const STATUS_TEXT_Y: i32 = 5;
pub(super) const STATUS_MODE_W: i32 = 46;
pub(super) const STATUS_MODE_TEXT_X: i32 = 10;
pub(super) const STATUS_FOLLOW_X: i32 = 85;
/// Right offset of the "N LINES   LN n   COL n" readout.
pub(super) const STATUS_POSITION_OFFSET: i32 = 175;

/// Height of the key-hint/message row under the panels.
pub(super) const FOOTER_H: i32 = 40;
pub(super) const HINT_TEXT_Y: i32 = 10;
pub(super) const HINT_UNDERLINE_Y: i32 = 31;

/// Razor/rule thickness in the panel drawing.
pub(super) const RULE_H: i32 = 2;
pub(super) const HAIRLINE_H: i32 = 1;

/// Build panel: a third of the window, capped, with its own header bar.
pub(super) const BUILD_DIVISOR: i32 = 3;
pub(super) const BUILD_MAX_H: i32 = 260;
pub(super) const BUILD_BAR_H: i32 = 28;
pub(super) const BUILD_BODY_Y: i32 = 30;
pub(super) const BUILD_PAD_X: i32 = 12;

/// Line-number gutter rules.
pub(super) const GUTTER_RULE: i32 = 34;
pub(super) const GUTTER_MIN: i32 = 10;

/// Default values of the style settings used by the chrome and listers.
pub(super) const BAR_TEXT_INSET_DEFAULT: u32 = 12;
pub(super) const BAR_PADDING_DEFAULT: u32 = 16;
pub(super) const LIST_TEXT_INSET_DEFAULT: u32 = 10;
pub(super) const TEXT_INSET_MAX: u32 = 16;
/// Maximum padding around the lister rows.
pub(super) const LIST_PAD_MAX: i32 = 6;
/// Indent reserved for the selected-row chevron.
pub(super) const LIST_ROW_INDENT: i32 = 16;

/// Gap between title/file-bar elements.
pub(super) const CHROME_GAP: i32 = 12;

/// Git panel footer/header spacing.
pub(super) const GIT_FOOT_PAD: i32 = 14;
pub(super) const GIT_ROW_GAP: i32 = 3;
pub(super) const GIT_HEADER_PAD: i32 = 12;
pub(super) const GIT_PANE_PAD: i32 = 9;
