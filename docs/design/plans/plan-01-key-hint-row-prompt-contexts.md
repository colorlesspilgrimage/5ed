# The key-hint row shows the prompt's hints while a lister or query bar is open

Written against: `ca584ba` (branch `fix/command-deck-chrome`)

## Evidence chain

- Surface: the Command Deck bottom key-hint row (`style_workspace_chrome = 2`, `show_key_hints = true`), in the command-lister state and in any query-bar prompt state (e.g. `Control+F` search).
- Problem: with a prompt open (`self.prompt.is_some()`), `crates/fiveed-ui/src/draw.rs` at the footer branch (`if self.prompt.is_some() { self.draw_menus(r); } … else if self.hints && deck { self.draw_key_hints(r, …) }`, around line 548) draws the prompt and skips the hint row; `crates/fiveed-ui/src/hints.rs` `key_hints()` (lines 49–111) only knows the agent, notepad and editor contexts, so no prompt context exists. The row disappears whenever a lister opens.
- Design evidence: `docs/design/command-deck/PLAN.md:19` ("A key-hint row along the bottom of the window shows the keys of whatever has the focus and changes the moment the focus moves") and `PLAN.md:86` ("What it shows comes from the focused thing: editor (5ed mode or notepad mode), lister, git panel, agent pane, build panel"); the last C++ implementation at the frozen baseline `dfd2c38`, file `src/custom/5ed_key_hints.cpp` lines 234–244:
  - lister (`ctx.render_caller == lister_render`): `ENTER` → `CHOOSE`, `UP DOWN` → `MOVE`, `PGUP PGDN` → `PAGE`, `BKSP` → `DELETE` on the left; `ESC` → `CLOSE` on the right.
  - query bar (`get_active_query_bars` non-empty): `ENTER` → `OK` on the left; `ESC` → `CANCEL` on the right.
- Owner: `crates/fiveed-ui/src/draw.rs` (footer gate at ~104 and ~548) and `crates/fiveed-ui/src/hints.rs` (`key_hints`).
- Scope and affected surfaces: the bottom hint row while any `Prompt` is open in the active pane; the prompt's own drawing (`draw_menus`) is not changed.
- Uncertainty: none. The 40 px footer strip is already reserved when `self.prompt.is_some()` (`draw.rs` ~104 `if self.hints || self.prompt.is_some() || !self.message.is_empty()`), so drawing the row needs no layout change.

## Design decision

When a prompt is open, keep the key-hint row drawn in its reserved strip with the prompt's own context, mirroring the frozen C++ handler:

- lister prompt (a prompt that has a menu: `self.menu(&prompt).is_some()`, menus.rs ~201 `fn menu`): left `ENTER CHOOSE`, `UP DOWN MOVE`, `PGUP PGDN PAGE`, `BKSP DELETE`; right `ESC CLOSE`.
- plain query bar (a prompt with no menu): left `ENTER OK`; right `ESC CANCEL`.

These prompt hints are literal keycaps (no bindings lookup), like the frozen handler wrote them out. The existing contexts (agent, notepad, editor) are unchanged.

## Reuse

- The hint tuple/loop in `hints.rs`: `key_hints() -> (Vec<(String, &'static str, bool)>, Option<&'static str>)` and the right-side/left-side drawing in `draw_key_hints` (`take(8)`, right side stays visible). The right flag already marks the right group (`ESC CLOSE`, `ESC CANCEL`).
- `keycap(key, mods)` in `hints.rs` for capitalisation; for literal keycaps with no modifiers pass mods = 0 (e.g. `keycap("Return", 0)` → `ENTER`, `keycap("Escape", 0)` → `ESC`, `keycap("Backspace", 0)` → `BKSP`, `keycap("PageUp", 0)` → `PGUP`, `keycap("Up", 0)` → `UP` — check what `keycap` does with `"Up"`/`"Down"`/`"Space"`: it uppercases the key name, and there is no mapping for `"Space"` (will print `SPACE`, which matches the frozen `"space: stage"` → `SPACE`/`STAGE` style used elsewhere in git footers — fine).
- `Prompt` struct (`crates/fiveed-ui/src/lib.rs` ~136: `target, cmd, input, selected, open: Option<open::Open>`) and `self.menu(&self.prompt)` (`menus.rs` ~201) to tell lister from query bar.
- Exemplar: the agent notepad/editor branches in `key_hints()`.
- No new primitive is needed: the prompt branches return literal (keycap, label, right) rows exactly like the fixed agent hints do; the `(cmd, label)` + bindings lookup path stays for the command-driven contexts only.

## Changes

1. `crates/fiveed-ui/src/hints.rs` — `key_hints()`
   - Change: add a prompt context as the first branch: when `self.prompt.is_some()`, if `self.menu(prompt).is_some()` return the lister hints (left: ENTER CHOOSE, UP DOWN MOVE, PGUP PGDN PAGE, BKSP DELETE; right: ESC CLOSE), otherwise the query-bar hints (left: ENTER OK; right: ESC CANCEL). Literal keycaps, no `bindings.key_for` lookups; no note.
   - Preserve: the agent_focused / notepad / editor branches, their bindings lookup, the right-side ordering, and the `note` for the agent context.
   - Verify: `key_hints()` with a lister prompt yields exactly the five lister hints; with a plain query bar, ENTER OK / ESC CANCEL; with no prompt, the editor context as now.

2. `crates/fiveed-ui/src/draw.rs` — the footer branch (~548)
   - Change: when `self.prompt.is_some()` the row must still be drawn in the deck chrome: draw the menus and then, if `self.hints && deck`, `draw_key_hints(r, Rect::new(0, footer, w, h - footer))`. Restructure the `if/else if` chain so `draw_menus` no longer excludes the hint row (message and non-deck branches keep current precedence; when a prompt is open the message text is not drawn — current behaviour — keep that).
   - Preserve: `draw_menus` output, the message branch, the non-deck hint path (`else if self.hints`), and the footer reservation at ~104.
   - Verify: with the command lister open the boottom strip shows `ENTER CHOOSE · UP DOWN MOVE · PGUP PGDN PAGE · BKSP DELETE` left and `ESC CLOSE` right, and the lister panel above is unchanged; Esc closes it and the editor context row returns.

3. Tests
   - Change: add or extend a unit test in `crates/fiveed-ui/src/tests.rs` / `crates/fiveed-ui/src/tests/session.rs` in the style already there that exercises `key_hints()` for the lister and query-bar prompt states, if the existing harness allows constructing those states; otherwise state in the completion summary what was checked instead.
   - Verify: `cargo test -p fiveed-ui` passes.

## Scope

- Inherit: every prompt opened from the editor panes (command lister, open lister, buffer switcher, search/replace query bars).
- Verify: the editor, notepad and agent contexts still render identically; the right side stays visible in narrow windows (existing draw loop handles it).
- Exclude: the git panel's own prompt hints (separate plan), the non-deck fallback hints, the menu/row drawing itself.

## Validation

- Product: open the command lister (`alt+x`) in the editor → the key-hint row shows the five lister hints; close it (`Esc`) → the editor context returns. Open a search query bar (`ctrl+f`) → `ENTER OK` left, `ESC CANCEL` right; `Esc` → editor context returns.
- Interface: lister with a typed query; query bar; narrow window — the right group stays visible; no overlap with the prompt content above.
- System: no second hint system; reuse `keycap` + the existing draw loop.
- Repository: `source ~/sysroot-bootstrap/env.sh`, then in `/opt/data/repos/5ed`: `cargo fmt --all --check` → clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` → clean; `cargo test --workspace --locked` → all pass; `bash ~/sysroot-bootstrap/shot.sh /opt/data/profiles/eng/cache/scratch/ui-shots-fix1` → inspect `04-lister.png` (hint row present while the lister is open).

## Stop conditions

- Stop if the prompt context cannot be returned through `key_hints()`'s tuple contract without touching the callers of other contexts (report before widening).
- Stop if drawing the row with a prompt open overlaps the prompt content (the strip is reserved; if it is not, report).

## Design documentation

- After acceptance and validation: none — `docs/design/command-deck/PLAN.md` and `docs/themes.md` already state the behaviour; no doc text changes.
