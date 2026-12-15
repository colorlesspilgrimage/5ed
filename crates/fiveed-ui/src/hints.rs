//! The Command Deck key-hint row: the keys of whatever has the focus, read from the
//! bindings so a rebinding shows at once (the retired C++ `src/custom/5ed_key_hints.cpp`).
use super::chrome;
use super::*;
use fiveed_config::{ALT, CONTROL, SUPER};
use fiveed_render::{Rect, Renderer};

/// A key as it is printed on a keycap: "CTRL SHIFT K", "CTRL ,".
pub(super) fn keycap(key: &str, mods: u8) -> String {
    let mut parts = vec![];
    for (bit, name) in [
        (CONTROL, "CTRL"),
        (ALT, "ALT"),
        (SUPER, "COMMAND"),
        (SHIFT, "SHIFT"),
    ] {
        if mods & bit != 0 {
            parts.push(name)
        }
    }
    let key = match key {
        "Comma" => ",",
        "Period" => ".",
        "Semicolon" => ";",
        "Quote" => "'",
        "Tick" => "`",
        "Minus" => "-",
        "Equal" => "=",
        "LeftBracket" => "[",
        "RightBracket" => "]",
        "ForwardSlash" => "/",
        "BackwardSlash" => "\\",
        "Return" => "ENTER",
        "Escape" => "ESC",
        "PageUp" => "PGUP",
        "PageDown" => "PGDN",
        "Delete" => "DEL",
        "Insert" => "INS",
        "Backspace" => "BKSP",
        other => other,
    };
    let key = key.to_uppercase();
    parts.push(&key);
    parts.join(" ")
}

/// Split the git panel's footer text into key/label hints and an optional note.
/// Parts are separated by two or more spaces; the first token of a part is its
/// keycap and the rest is the label. `?` and `q` go on the right, and the lone
/// `STAGE`/`UNSTAGE` word becomes the note.
pub(super) fn parse_git_footer(text: &str) -> (Vec<(String, &'static str, bool)>, Option<String>) {
    let label = |word: &str| match word {
        "lists" => "LISTS",
        "filter" => "FILTER",
        "menu" => "MENU",
        "log" => "LOG",
        "keys" => "KEYS",
        "close" => "CLOSE",
        "apply" => "APPLY",
        "hunk" => "HUNK",
        "range" => "RANGE",
        "side" => "SIDE",
        "back" => "BACK",
        _ => "",
    };
    let mut hints = vec![];
    let mut note = None;
    for part in text.split("  ").map(str::trim).filter(|s| !s.is_empty()) {
        let (key, rest) = part.split_once(' ').unwrap_or((part, ""));
        let rest = rest.trim();
        if rest.is_empty() {
            if matches!(key, "STAGE" | "UNSTAGE") {
                note = Some(key.to_owned())
            }
            continue;
        }
        let right = matches!(key, "?" | "q");
        hints.push((keycap(key, 0), label(rest), right));
    }
    (hints, note)
}

impl Editor {
    /// (keycap, label, right side) for the focused pane. Commands with no key are left out.
    pub(super) fn key_hints(&self) -> (Vec<(String, &'static str, bool)>, Option<String>) {
        let git = self.git.as_ref().filter(|g| g.focus);
        if git.is_none()
            && let Some(prompt) = &self.prompt
        {
            let keys = |names: &[&str]| {
                names
                    .iter()
                    .map(|key| keycap(key, 0))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let hints = if self.menu(prompt).is_some() {
                vec![
                    (keys(&["Return"]), "CHOOSE", false),
                    (keys(&["Up", "Down"]), "MOVE", false),
                    (keys(&["PageUp", "PageDown"]), "PAGE", false),
                    (keys(&["Backspace"]), "DELETE", false),
                    (keys(&["Escape"]), "CLOSE", true),
                ]
            } else {
                vec![
                    (keys(&["Return"]), "OK", false),
                    (keys(&["Escape"]), "CANCEL", true),
                ]
            };
            return (hints, None);
        }
        if let Some(g) = git {
            if let Some(title) = g.prompt_title() {
                let mut hints = vec![];
                let map = if self.file().code {
                    "keys_code"
                } else {
                    "keys_file"
                };
                if let Some((key, mods)) = self.bindings.key_for(map, GitOpen) {
                    hints.push((keycap(&key, mods), "CLOSE", true));
                }
                return (hints, Some(title));
            }
            let (hints, note) = parse_git_footer(g.footer_hint());
            return (hints, note);
        }
        let (map, left, right, note): (_, &[_], &[_], _) = if self.agent_focused() {
            (
                "keys_agent",
                &[
                    (
                        AgentFollowToggle,
                        if self.agents.follow {
                            "FOLLOW OFF"
                        } else {
                            "FOLLOW"
                        },
                    ),
                    (CommandLister, "COMMANDS"),
                    (ChangeActivePanel, "NEXT PANEL"),
                    (AgentScrollPageUp, "SCROLLBACK"),
                    (AgentCopyScreen, "COPY SCREEN"),
                    (AgentPaste, "PASTE"),
                ],
                &[(AgentClose, "CLOSE")],
                Some("KEYS GO TO THE AGENT".to_owned()),
            )
        } else if self.notepad {
            (
                if self.file().code {
                    "keys_code"
                } else {
                    "keys_file"
                },
                &[
                    (InteractiveOpenOrNew, "OPEN"),
                    (Save, "SAVE"),
                    (Copy, "COPY"),
                    (Cut, "CUT"),
                    (PasteAndIndent, "PASTE"),
                    (Undo, "UNDO"),
                    (Search, "FIND"),
                    (ChangeActivePanel, "NEXT PANEL"),
                ],
                &[(CommandLister, "COMMANDS"), (KillBuffer, "CLOSE")],
                None,
            )
        } else {
            (
                if self.file().code {
                    "keys_code"
                } else {
                    "keys_file"
                },
                &[
                    (InteractiveOpenOrNew, "OPEN"),
                    (InteractiveSwitchBuffer, "BUFFERS"),
                    (Save, "SAVE"),
                    (Search, "SEARCH"),
                    (ChangeActivePanel, "NEXT PANEL"),
                    (GitOpen, "GIT"),
                    (AgentOpen, "AGENT"),
                    (BuildInBuildPanel, "BUILD"),
                ],
                &[(CommandLister, "COMMANDS"), (KillBuffer, "CLOSE")],
                None,
            )
        };
        let hints = left
            .iter()
            .map(|h| (h, false))
            .chain(right.iter().map(|h| (h, true)))
            .filter_map(|(&(cmd, label), side)| {
                let (key, mods) = self.bindings.key_for(map, cmd)?;
                Some((keycap(&key, mods), label, side))
            })
            .collect();
        (hints, note)
    }

    pub(super) fn draw_key_hints(&self, r: &mut Renderer, row: Rect) {
        let amber = self.theme.number("defcolor_base").unwrap_or(0xffffb454);
        let ink = self
            .theme
            .number("defcolor_text_default")
            .unwrap_or(0xffd6e8e3);
        let frame = self
            .theme
            .number("defcolor_margin_hover")
            .unwrap_or(0xff43575b);
        let bar = self.theme.number("defcolor_bar").unwrap_or(0xff151d21);
        let note_ink = self
            .theme
            .number("defcolor_str_constant")
            .unwrap_or(0xff9be5b1);
        let saved = r.clip;
        r.clip = row.intersect(saved);
        r.rect(
            row,
            self.theme.number("defcolor_back").unwrap_or(0xff0d1215),
        );
        let inner = Rect::new(row.x + 10, row.y + 2, row.w - 20, row.h - 2);
        let (hints, note) = self.key_hints();
        let gap = 18;
        let width = |r: &mut Renderer, key: &str, label: &str| {
            chrome::tag_size(r, key, chrome::THIN).0 + 5 + r.measure(label, true)
        };
        // A low-contrast keycap: the frame in the hover margin colour around the bar colour.
        let draw = |r: &mut Renderer, x: i32, key: &str, label: &str| {
            let rect = chrome::keycap(r, inner, x, key, frame, bar, amber);
            chrome::text_in_bar(r, inner, rect.x + rect.w + 5, label, ink);
        };
        // The right side first: commands and close stay visible however narrow the window is.
        let mut right_x = inner.x + inner.w;
        for (key, label, _) in hints.iter().rev().filter(|h| h.2) {
            let w = width(r, key, label);
            if right_x - w < inner.x {
                break;
            }
            right_x -= w;
            draw(r, right_x, key, label);
            right_x -= gap;
        }
        let mut x = inner.x;
        if let Some(note) = note {
            let saved = r.clip;
            r.clip = r.clip.intersect(Rect::new(
                inner.x,
                inner.y,
                (right_x - inner.x).max(0),
                inner.h,
            ));
            let end = chrome::text_in_bar(r, inner, x, &note, note_ink);
            r.clip = saved;
            x = end + gap;
        }
        for (key, label, _) in hints.iter().filter(|h| !h.2).take(8) {
            let w = width(r, key, label);
            if x + w > right_x {
                break;
            }
            draw(r, x, key, label);
            x += w + gap;
        }
        r.clip = saved;
    }
}
