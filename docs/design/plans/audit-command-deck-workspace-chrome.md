# improve-ui audit — 5ed Command Deck workspace chrome

Audited at master `ca584ba` (2026-12-15). Rendered evidence taken under headless Sway + software GL.

## Design language
- **Audited surface:** The Command Deck workspace chrome of the 5ed Rust editor (default `command-deck` theme) — title strip, file bar, pane status bar, bottom key-hint row — in four states: plain editor, command lister open, Git panel focused, failed-build result.
- **Design sources:** `docs/design/taste/command-deck/index.html` (look rules), `docs/design/command-deck/PLAN.md` (steps 4–9 decisions), `docs/themes.md` § theme-command-deck (current shipped docs), frozen migration baseline `dfd2c38` (`src/custom/5ed_key_hints.cpp`, `5ed_draw.cpp` — last C++ implementation of the same chrome).
- **Documented decisions:**
  - "A key-hint row along the bottom of the window shows the keys of whatever has the focus and changes the moment the focus moves." (PLAN.md:19)
  - "What it shows comes from the focused thing: editor (5ed mode or notepad mode), lister, git panel, agent pane, build panel." (PLAN.md:86)
  - "The git panel's footer … moves into this row: split each `k: label` pair into a keycap and a label, and keep the git panel's own wording for its contexts." (PLAN.md:90)
  - "The status strip keeps the line and column on the right, with the branch on the left when space permits… Build results appear above `*compilation*`, with a `!` in the source gutter for each reported line and an error count in the status strip." (docs/themes.md:7,9)
- **Governing owners and consumers:** `crates/fiveed-ui` — `draw.rs` (footer gate :548, status-bar call), `hints.rs` (`key_hints` :49, `draw_key_hints` :124), `deck.rs` (`draw_status_bar` :291), `git/draw.rs` (git foot :265–276), `menus.rs` (`draw_menus` :400); `theme-command-deck.5ed` + `post.frag`; `config.5ed` (`show_key_hints`, `style_workspace_chrome = 2`); `bindings.5ed` key maps. Consumers: every editor pane's chrome.
- **Explicit exceptions:** None documented.

## Findings
| # | Problem | Evidence | Proposed change | Scope | Confidence |
| --- | --- | --- | --- | --- | --- |
| 1 | The key-hint row disappears whenever a lister or query bar is open, and `key_hints()` has no prompt context — lister/query-bar hints never render. | Contract: PLAN.md:19,86; frozen handler `dfd2c38` key_hints.cpp:234–244 gives the lister context (`ENTER CHOOSE`, `UP DOWN MOVE`, `PGUP PGDN PAGE`, `BKSP DELETE`, right `ESC CLOSE`) and the query-bar context (`ENTER OK`, right `ESC CANCEL`). Runtime: draw.rs:548 `if self.prompt.is_some() { draw_menus }` replaces the `draw_key_hints` branch (the 40 px footer strip is still reserved, draw.rs:104); hints.rs:49–111 has only agent/notepad/editor branches. Rendered: `04-lister.png` — no hint row at all while the command lister is open. | Keep the row drawn while a prompt is open and emit the prompt's hint context in `key_hints()`, with the frozen wording (lister: ENTER CHOOSE · UP DOWN MOVE · PGUP PGDN PAGE · BKSP DELETE, right ESC CLOSE; query bar: ENTER OK, right ESC CANCEL). | Bottom key-hint row; lister and query-bar states (all panes). | High |
| 2 | With the Git panel focused, the hint row shows the editor's hints and the git panel draws its own footer line across it, clipping a label mid-word. | Contract: PLAN.md:86,90 (git panel's own wording moves into the row). Runtime: hints.rs:49 has no git branch → falls to the editor context; git/draw.rs:265–276 draws `Tab lists / filter x menu L log ? keys q close` at the panel foot, over the row. Rendered: `05-git.png` — `CTRL O OPEN · CTRL I BUFF` cut behind the git footer text. | Add the git-panel branch to `key_hints()` that parses the git footer pairs into keycap+label hints (as the frozen `key_hints_from_git_footer` does), and remove the in-panel hint line from git/draw.rs (status line stays). | Git panel focus; hint row + git panel foot. | High |
| 3 | After a failing build the status strip shows no error count, though the shipped docs and the plan both require one. | Contract: docs/themes.md:9 ("an error count in the status strip"), PLAN.md step 9 ("Both panels' status bars show the error count in red text"), frozen 5ed_draw.cpp:1198–1206 (`N ERRORS` in red at the right end; `EXIT n` on the build output). Runtime: deck.rs:291–364 `draw_status_bar` takes only (active, follow, lines/row/col) — no error-count input or path. Rendered: `07-buildresult.png` — status bars read `4 LINES LN 1 COL 1 · 47 LINES LN 1 COL 1` with two compiler errors reported. | While the last build has reported errors, show the error count in red at the right end of the status strip (`N ERRORS` on source panes, `EXIT n` on the build output, matching the frozen status code). | Pane status bar in the build-result state. | High |

## Improve first
**Finding 1** — the command lister is the surface the editor's whole command model routes through, and the row's stated contract ("changes the moment the focus moves") fails exactly when the user is hunting commands; it is also the gate that hides the row for every prompt. One gate change + two small contexts restores behaviour the frozen reference already specified.

## Evidence renders
- `04-lister.png` — command lister open, no key-hint row
- `05-git.png` — Git panel focused, editor hints clipped behind the panel footer
- `07-buildresult.png` — failed build, status strip without an error count
