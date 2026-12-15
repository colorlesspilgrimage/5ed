# The Git panel's keys move into the key-hint row; the panel footer stops drawing its own hint line

Written against: `ca584ba` (branch `fix/command-deck-chrome`)

## Evidence chain

- Surface: the Command Deck bottom key-hint row while the Git panel holds focus (`Alt+G`), plus the Git panel's bottom foot line.
- Problem: `crates/fiveed-ui/src/hints.rs` `key_hints()` (lines 49–111) has no git branch, so with the Git panel focused the row falls through to the editor context (`CTRL O OPEN · CTRL I BUFFERS · CTRL S SAVE …`). Meanwhile `crates/fiveed-ui/src/git/draw.rs` draws its own hint line at the foot: `r.text(x + 12, foot + 5 + step, hint, pop, false)` (hint at lines 265–272) — the two collide on screen: the row's `CTRL I BUFF` is clipped behind the git footer text (`Tab lists / filter x menu L log ? keys q close`).
- Design evidence: `docs/design/command-deck/PLAN.md:86` (hint contexts include the git panel) and `PLAN.md:90` ("The git panel's footer … moves into this row: split each `k: label` pair into a keycap and a label, and keep the git panel's own wording for its contexts"); frozen C++ at the baseline `dfd2c38`, `src/custom/5ed_key_hints.cpp`: `key_hints_from_git_footer` (lines 155–200) splits the footer text into key/price parts (separated by two or more spaces; `key: label` pairs), marks `?` and `q` as right-side hints, and when the footer is a message (no pairs) puts the text in the `note`; `key_hints_for_focus` (lines 244–255) calls it for a focused git panel, adds the git panel's Close from the command map on the right, and keeps that way out visible while a message is up. The C++ footer had `key: label` pairs; the Rust port's footer strings use `key label` space-separated parts (see below) — apply the same split rule to the Rust strings.
- Owner: `crates/fiveed-ui/src/hints.rs` (`key_hints`), `crates/fiveed-ui/src/git/draw.rs` (footer hint line), `crates/fiveed-ui/src/git.rs` (panel state: `stage`, `prompt`, `focus`).
- Scope and affected surfaces: the hint row content while `self.git` exists and `g.focus`; the git panel foot loses its hint line (its status line and the prompt title line stay).
- Uncertainty: none. `self.git.as_ref().is_some_and(|g| g.focus)` is already used as the git-focused predicate (e.g. `layout.rs:226`).

## Design decision

While the Git panel is focused, the key-hint row shows the Git panel's hints, parsed from the panel's own footer text (the same wording the panel uses today), with keycaps and labels:

- default list context (`"Tab lists   / filter   x menu   L log   ? keys   q close"`): left `Tab LISTS · / FILTER · x MENU · L LOG`, right `? KEYS · q CLOSE`.
- stage context (`"STAGE …"` / `"UNSTAGE …"`): the leading word (`STAGE`/`UNSTAGE`) is the row's `note` on the left; hints after it: left `Space APPLY · a HUNK · v RANGE · Tab SIDE · Esc BACK`.
- git prompt open (commit/branch/stash/message/confirm/…): the prompt's title/message is the `note` (same text the panel shows today), and the right side keeps a `Close` hint for `git_open` from the bindings when bound (frozen: keep the way out visible while a message is up).

The git panel's own hint line (`r.text(…, hint, …)` in `git/draw.rs`) is removed so the row is the single place the hints appear; the panel's status line and prompt title stay.

## Reuse

- The hint tuple/loop of `hints.rs`: `key_hints() -> (Vec<(String, &'static str, bool)>, Option<&'static str>)`, `keycap()` for capitalised keycaps, `draw_key_hints` layout (`take(8)` left, right side drawn first), `note` support.
- The git panel's footer text already computed in `git/draw.rs` (lines 265–272: the `if let Some(s) = &self.stage { … } else { … }` block) and the prompt title strings (lines 274–290 `match &q.kind`) — lift that computation into a small helper on the git panel (e.g. `pub(super) fn footer_hint(&self) -> &'static str` / `footer_title(&self) -> String`) in `git.rs` or `git/draw.rs` so the row and the panel read one source; the panel keeps drawing whatever the helper returns where it stays visible.
- Bindings lookup for the right-side `Close` hint: `self.bindings.key_for(map, GitOpen)` (same call the other contexts use; the map id comes from the focused pane's buffer as `key_hints()` already does — reuse the `keys_file`/`keys_code` choice or `keys_global`; use whatever the git focus in C++ used — the active view's map).
- Exemplar: the agent context's `note` + hints shape in `key_hints()` (`Some("KEYS GO TO THE AGENT")`).

## Changes

1. `crates/fiveed-ui/src/git/draw.rs` — footer block (~255–300)
   - Change: stop drawing the hint line (`r.text(x + 12, foot + 5 + step, hint, pop, false)`); learn the hint text from the shared helper (item 2) if it is moved.
   - Preserve: the status line (`Running …`, `Reading repository…`, log line), the prompt title/message drawing.
   - Verify: panel foot shows only the status (+ prompt title when a prompt is open); no `Tab lists …` string inside the panel.

2. `crates/fiveed-ui/src/git.rs` (or git/draw.rs) — footer hint helper
   - Change: expose the footer hint text (`"Tab lists   / filter   x menu   L log   ? keys   q close"`, or `"STAGE   Space apply   a hunk   v range   Tab side   Esc back"` / `"UNSTAGE …"`) and the prompt title text from one helper used by both the row and (what remains of) the panel drawing.
   - Verify: one source of truth; the strings match what the panel drew before.

3. `crates/fiveed-ui/src/hints.rs` — `key_hints()`
   - Change: add a branch for a focused git panel (`self.git.as_ref().is_some_and(|g| g.focus)`) returning the parsed hints and the `note` as specified: split the footer hint text on two-or-more spaces; each part is `key label` (first token = keycap via `keycap(token, 0)`, the rest = label); parts whose key is `?` or `q` go on the right: `?` → `keys`, `q` → `close`; the stage word (`STAGE`/`UNSTAGE`) becomes the `note`; while a git prompt is open, the prompt title text is the `note` and the right side shows the bound `Close` (git_open) hint when a binding exists. No `note` and no unknown leftovers.
   - Preserve: the other contexts and their bindings lookups.
   - Verify: focused git panel, default view: row shows `Tab LISTS · / FILTER · x MENU · L LOG` left, `? KEYS · q CLOSE` right; stage view: `STAGE`/`UNSTAGE` note then `Space APPLY · a HUNK · v RANGE · Tab SIDE · Esc BACK`; git commit prompt: the commit title as note + right Close.

4. Tests
   - Change: add/extend a `key_hints()` unit test in `crates/fiveed-ui/src/tests.rs` / `src/tests/session.rs` for the git-focused state if the existing harness allows constructing it (e.g. parse a footer hint string via a small pure parse fn — extract the parser as a free function and unit-test it directly).
   - Verify: `cargo test -p fiveed-ui` passes.

## Scope

- Inherit: git panel focus in any pane; stage/diff view; git prompts.
- Verify: unfocused git panel (panel open but another pane focused) keeps the other pane's context; the editor context unchanged; `q`/`Esc` still close/exit as today; truncation keeps the right side visible.
- Exclude: the git panel's status line wording, the prompt dialogs, the other hint contexts.

## Validation

- Product: `Alt+G` in a git project → focused git panel: row shows the git hints (no editor hints), panel foot shows no `Tab lists` line; `Tab`/`/`/`q` still work; open a stage view → note + stage hints; open the commit prompt → note + Close.
- Interface: default list, stage view, commit/branch/stash prompts, narrow window (right side visible), editor-focused pane with the panel open elsewhere.
- System: one source for the footer text; no duplicate literal strings left in `git/draw.rs` and `hints.rs`.
- Repository: `source ~/sysroot-bootstrap/env.sh`, then in `/opt/data/repos/5ed`: `cargo fmt --all --check` → clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` → clean; `cargo test --workspace --locked` → all pass; `bash ~/sysroot-bootstrap/shot2.sh /opt/data/profiles/eng/cache/scratch/ui-shots-fix2` → inspect `05-git.png`: the row shows the git hints; no clipped text; the git footer line is gone.

## Stop conditions

- Stop if the git footer strings cannot be split unambiguously into key/label parts without changing their wording (report the exact string and the ambiguity before changing wordings).
- Stop if `g.focus` cannot be read from `hints.rs` without widening visibility beyond `pub(super)`.

## Design documentation

- After acceptance and validation: none — `PLAN.md:90` already states the decision; `docs/git.md` does not document the footer line.
