# Design records

Design records from the Command Deck redesign (`ROADMAP.md` § 16). They are kept as references,
not shipped runtime code: no build target or shipped theme reads them.

| Path | What it holds |
| --- | --- |
| `command-deck/` | Five 1280×800 mockups (`index.html`), their shared styles (`screens.css`), canvas loader (`canvas.js`) and the ten-step implementation plan (`PLAN.md`) |
| `taste/` | Taste canvases: `command-deck/` and `hermes-agent/` — palettes, fonts, type scales and pieces, in the canvas format |
| `plans/` | Design and audit records from the redesign and the full-repo remediation: the workspace-chrome audit, the remediation plan and plans 01–03. Point-in-time documents; code and `docs/` are the current truth |
| `juice-1/` | Eight 1280×800 concept mockups (`index.html` gallery, `screens/01…08`) generated with MagicPath Juice 1 for an independent redesign pass: split editor, git panel, agent pane, build failure, command lister, theme picker, start screen, notepad-like mode. Chord-corrected against `docs/keys.md`. Notes in `juice-1/README.md`, brief in `juice-1/prompts.md`, plan in `ROADMAP.md` § 17; implemented in the shipped `theme-command-deck` chrome and start screen (steps 1–11 done) |

The mockups under `command-deck/` load their fonts from `../taste/command-deck/fonts/`.

The design skill pack (seven Agent Skills in `SKILL.md` format, copied from
[anthropics/skills](https://github.com/anthropics/skills) and
[cuellarfr/design-skills](https://github.com/cuellarfr/design-skills) with licenses kept) lives
intentionally at the repository root in `.claude/skills/`, not here: Claude Code discovers skills
from that path. See `.claude/skills/README.md` for the skill list and notes on using them in 5ed.
