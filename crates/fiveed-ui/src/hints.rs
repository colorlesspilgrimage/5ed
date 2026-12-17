//! The Command Deck key-hint row: the keys of whatever has the focus, read from the
//! bindings so a rebinding shows at once (the retired C++ `src/custom/5ed_key_hints.cpp`).
use super::chrome;
use super::*;
use crate::palette::Palette;
use fiveed_render::{Rect, Renderer};

/// (keycap, label, right side) for the focused pane and an optional left note.
type KeyHints<'a> = (Vec<(String, &'static str, bool)>, Option<&'a str>);

impl Editor {
    /// Whether the active pane shows the build output (`*compilation*`) buffer.
    fn build_panel_focused(&self) -> bool {
        self.build.output == Some(self.panes[self.active].file)
    }

    /// (keycap, label, right side) for the focused pane. Commands with no key are left out.
    pub(super) fn key_hints(&self) -> KeyHints<'_> {
        match self.focus() {
            Focus::Git => self
                .git
                .as_ref()
                .filter(|g| g.focus)
                .map_or_else(|| self.binding_hints(), |g| self.git_hints(g)),
            Focus::Query => self
                .query
                .as_ref()
                .map_or_else(|| self.binding_hints(), |q| self.prompt_hints(q)),
            Focus::Agent(_) | Focus::Editor => self.binding_hints(),
        }
    }

    fn git_hints<'a>(&self, g: &'a git::Panel) -> KeyHints<'a> {
        let mut footer = g.footer_hints();
        if let Some(label) = footer.close {
            let map = if self.file().code {
                "keys_code"
            } else {
                "keys_file"
            };
            if let Some((key, mods)) = self.bindings.key_for(map, GitOpen) {
                footer.keys.push((chrome::keycap(&key, mods), label, true));
            }
        }
        (footer.keys, footer.note)
    }

    fn prompt_hints(&self, prompt: &Query) -> KeyHints<'_> {
        let keys = |names: &[&str]| {
            names
                .iter()
                .map(|key| chrome::keycap(key, 0))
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
        (hints, None)
    }

    fn binding_hints(&self) -> KeyHints<'_> {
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
                &[(AgentOpen, "AGENT"), (AgentClose, "CLOSE")],
                Some("KEYS GO TO THE AGENT"),
            )
        } else if self.build_panel_focused() {
            (
                if self.file().code {
                    "keys_code"
                } else {
                    "keys_file"
                },
                &[
                    (BuildInBuildPanel, "BUILD AGAIN"),
                    (GotoNextJump, "NEXT ERROR"),
                    (GotoPrevJump, "PREV ERROR"),
                    (JumpToLastPoint, "JUMP BACK"),
                    (ChangeActivePanel, "NEXT PANEL"),
                ],
                &[
                    (CommandLister, "COMMANDS"),
                    (CloseBuildPanel, "CLOSE PANEL"),
                ],
                None,
            )
        } else if self.session.notepad {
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
                Some((chrome::keycap(&key, mods), label, side))
            })
            .collect();
        (hints, note)
    }

    pub(super) fn draw_key_hints(&self, r: &mut Renderer, row: Rect, palette: &Palette) {
        let ink = palette.ink2;
        let frame = palette.hover;
        let inside = palette.card;
        let note_ink = palette.str_constant;
        let row_clip = r.clip;
        r.clip = row.intersect(row_clip);
        r.rect(row, palette.back);
        r.rect(Rect::new(row.x, row.y, row.w, 1), palette.margin);
        // Hint text sits in the top 42 px; the bottom 20 px is the shader wave band.
        let content_h = (metrics::HINT_BAR_H - metrics::HINT_WAVE_H - 1).max(1);
        let inner = Rect::new(row.x + 8, row.y + 1, row.w - 16, content_h);
        let (hints, note) = self.key_hints();
        let gap = 4;
        let width = |r: &mut Renderer, key: &str, label: &str| {
            chrome::tag_size(r, key, chrome::THIN).0 + 4 + r.measure(label, true)
        };
        // Pill keycaps: the frame in the hover colour around the raised card colour.
        let draw = |r: &mut Renderer, x: i32, key: &str, label: &str| {
            let rect = chrome::pill_keycap_box(r, inner, x, key, frame, inside, palette.ink);
            chrome::text_in_bar(r, inner, rect.x + rect.w + 4, label, ink);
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
            let note_clip = r.clip;
            r.clip = note_clip.intersect(Rect::new(
                inner.x,
                inner.y,
                (right_x - inner.x).max(0),
                inner.h,
            ));
            let end = chrome::text_in_bar(r, inner, x, note, note_ink);
            r.clip = note_clip;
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
        r.clip = row_clip;
    }
}
