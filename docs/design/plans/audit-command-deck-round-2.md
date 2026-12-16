# improve-ui audit — 5ed Command Deck chrome (round 2)

Audited at master `567080d` (2026-12-15). Rendered evidence taken under headless Sway + software GL on the local machine
(renders in `ui-audit/renders/`).

## Design language
- **Audited surface:** The Command Deck workspace chrome of the 5ed Rust editor (default `command-deck` theme) — title strip,
  file bar, pane status strip, bottom key-hint row, build output panel, Git panel diff — in seven focused states: plain editor,
  command lister, search prompt, theme lister, Git panel, failed build result, agent pane.
- **Design sources:** `docs/design/taste/command-deck/index.html` (look rules), `docs/design/command-deck/PLAN.md`
  (settled decisions and steps 4–9), `docs/design/command-deck/index.html` (the five settled mockups), `docs/themes.md`
  § theme-command-deck (shipped docs), frozen migration baseline `dfd2c38` (`src/custom/5ed_draw.cpp`, `5ed_git_ui.cpp` —
  last C++ implementation of the same chrome).
- **Documented decisions:**
  - "Failed builds get a quiet verdict line, never the red slab: an outlined red `FAILED` tag with the counts over a thin red
    rule, and the error count in red text in the status bars." (PLAN.md:17; ROADMAP.md:193; step 9 at PLAN.md:121–125;
    mockup screen 5 at `docs/design/command-deck/index.html:367`)
  - "The status strip keeps the line and column on the right, with the branch on the left when space permits."
    (docs/themes.md:7; frozen `5ed_draw.cpp:1128–1130` describes the command deck status bar as "the mode (filled green, on
    the active panel), the branch, follow mode and the agents as squares … then the row, column and line count in green",
    reading the branch at `5ed_draw.cpp:1220` via `status_branch_for_buffer`)
  - "Diff: headers orange, hunk lines blue, added lines green on a faint green band, removed lines red, context dim green."
    (PLAN.md:117; mockup CSS `.diff .h/…at/…add/…ctx/…del` at `docs/design/command-deck/index.html:170–171`; frozen
    `5ed_git_ui.cpp:648–687` `git_deck_diff_color` / `git_deck_diff_band`; docs/themes.md:7 "Git uses the two
    `defcolor_comment_pop` colors for added and removed line bands.")
- **Governing owners and consumers:** `crates/fiveed-ui/src` — `build.rs` (`build.status`), `draw/build_panel.rs` (panel
  header), `deck.rs` (`draw_status_bar` :310), `git/draw.rs` (diff line colors :284–288), `palette.rs` (`Palette` fields
  `pop`, `pop2`, `accent`, `comment`, `special`, `text_cycle(2)`), `hints.rs`, `draw/bars.rs`; theme files
  `ship_files/themes/theme-command-deck.5ed` + `post.frag`; `config.5ed` (`style_workspace_chrome = 2`). Consumers: every
  editor pane's chrome, the build output panel and the Git panel.
- **Explicit exceptions:** None documented.

## Findings
| # | Problem | Evidence | Proposed change | Scope | Confidence |
| --- | --- | --- | --- | --- | --- |
| 1 | After a failing build the top of the build panel is a plain red text line — `*compilation*    FAILED (exit status: 1)` — with no outlined `FAILED` tag, no error/warning counts, no right-aligned build-again key hint and no 2 px rule. The settled verdict line is missing entirely. | **Contract:** PLAN.md:17 ("quiet verdict line … an outlined red `FAILED` tag with the counts over a thin red rule"); PLAN.md:121–125 (step 9: "an outlined red `FAILED` tag, `2 ERRORS · 1 WARNING`, and `F5 BUILDS AGAIN` on the right, over a 2px red rule"); mockup `docs/design/command-deck/index.html:367` (`.verdict` = red `Failed` tag + `2 errors · 1 warning` + right `F5 builds again`); frozen `5ed_draw.cpp:1006–1060` `draw_build_verdict` (outlined tag, `N ERROR(S) · N WARNING(S) [· EXIT n]`, keycap `… BUILDS AGAIN`, 2 px rule). **Runtime:** `build.rs:248,253` set `build.status` to `FAILED (exit status: 1)`; `draw/build_panel.rs:29–40` draws only `format!("{}    {}", file.label, ctx.build.status)` in red text — no tag outline, counts, hint or rule path exists in the draw code. **Rendered:** `06-build.png` — top line reads `*compilation*    FAILED (exit status: 1)`. | Replace the plain label+status header in `draw/build_panel.rs` with the settled verdict line: the outlined `FAILED`/`PASSED`/`RUNNING` tag, the `N ERROR(S) · N WARNING(S)` counts (plus ` · EXIT n` when failed) in orange, the right-aligned `<key> BUILDS AGAIN` from the `build_in_build_panel` binding, over a 2 px rule in the verdict colour — matching `draw_build_verdict` and mockup screen 5. | Build output panel header (every pane's build view). | High |
| 2 | The status strip never shows the current git branch, even in a repository with ample room: the strip reads `5ED` … `13 LINES  2 ERRORS  LN 1  COL 1` with no branch segment in a repo on `main`. | **Contract:** docs/themes.md:7 ("The status strip keeps the line and column on the right, with the branch on the left when space permits"); frozen `5ed_draw.cpp:1128–1130` (status-bar comment lists "the branch" between the mode and follow segments) and `5ed_draw.cpp:1220` (`status_branch_for_buffer`); **Runtime:** `deck.rs:310–382` `draw_status_bar` emits only the mode segment, `FOLLOW` + follow-name segments and the right-aligned position/error/line texts — there is no branch parameter or segment, and nothing in `crates/fiveed-ui/src` reads a branch for the status bar (`git/branches.rs` only reads the panel's own snapshot). **Rendered:** `06-build.png` — pane in the audited git repo (branch `main`, 640 px wide) shows `5ED` and the right-side segments only; same in `05-git.png`. | Add the branch segment to `draw_status_bar`: after the active pane's mode segment, draw the buffer's repository branch (read `.git/HEAD` for the buffer's directory, as the frozen `status_branch_for_buffer` does) with the existing `segment` + hairline helper, dropping it silently when space runs out. | Pane status strip (all panes in a git repository). | High |
| 3 | The Git panel diff ignores the command deck diff scheme: hunk lines are amber instead of blue, context lines render in bright ink instead of dim green, `---`/`+++` file-header lines are recoloured red/green instead of the header colour, and added/removed rows carry no faint band. | **Contract:** PLAN.md:117 ("Diff: headers orange, hunk lines blue, added lines green on a faint green band, removed lines red, context dim green"); mockup CSS `docs/design/command-deck/index.html:170–171` (`.diff .h` orange, `.at` blue, `.add` green + `rgb(78 232 148 / .07)` band, `.ctx` green-dim, `.del` red); frozen `5ed_git_ui.cpp:648–687` `git_deck_diff_color` (headers incl. `diff `/`index `/`+++`/`---` → `defcolor_pop2`; `@@` → `defcolor_text_cycle(2)`; `+` → staged green; `-` → red; context space → `defcolor_comment`) and `git_deck_diff_band` (a 9%-alpha band in `defcolor_comment_pop` slots for `+`/`-` rows, excluding `+++`/`---`); docs/themes.md:7 ("Git uses the two `defcolor_comment_pop` colors for added and removed line bands"). **Runtime:** `git/draw.rs:284–288` colors only by first byte: `'+' => pop`, `'-' => red`, `'@' => accent`, `_ => ink` — no header or context branch and no band call in the file. **Rendered:** `05-git.png` — `@@ -9,3 +9,4 @@ …` amber, context lines (`return 0;`, `}`, `staged change`) bright ink, `--- a/left.txt` red, `+++ b/left.txt` green, `+unstaged change` with no green band. | Bring the panel's line colouring to the frozen scheme in `git/draw.rs`: header lines (`diff `, `index `, `+++`, `---`, `new file`, `deleted file`, `similarity`, `rename`) → `palette.pop2`; `@@` → `palette.text_cycle(2)` (`defcolor_preproc`); `+` → `palette.pop`; `-` → `palette.special`; context lines starting with a space → `palette.comment`; and tint `+`/`-` rows (excluding `+++`/`---`) with `defcolor_comment_pop` slots 0/1 at ~9 % alpha. | Git panel diff view. | High |

## Improve first
**Finding 1** — the mockup, the settled decision and the frozen handler spell out every element of the verdict line, while the
Rust draw is a single plain-text format call; the failed-build state is a primary workflow moment and the data the verdict
needs (status, error and warning counts, the build key) already exists next to the draw site. A self-contained replacement
of one header-drawing block restores the settled look.

## Evidence renders
- `ui-audit/renders/01-editor.png` — plain editor, two panes (baseline chrome)
- `ui-audit/renders/02-lister.png` — command lister open, query `theme`, row description below
- `ui-audit/renders/03-search.png` — search prompt `Search: total`
- `ui-audit/renders/04-themes.png` — theme lister, `theme-command-deck` marked `CURRENT`
- `ui-audit/renders/05-git.png` — Git panel focused with staged/unstaged changes and diff (findings 2, 3)
- `ui-audit/renders/06-build.png` — failed build: verdict header plain text, no branch in status strip (findings 1, 2)
- `ui-audit/renders/07-agent.png` — agent pane focused, follow/scrollback hints
