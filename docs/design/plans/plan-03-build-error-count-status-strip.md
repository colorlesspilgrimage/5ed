# The status strip shows the last build's error count in red

Written against: `ca584ba` (branch `fix/command-deck-chrome`)

## Evidence chain

- Surface: the Command Deck pane status strip (`draw_status_bar`) in the build-result state, after a build that reported errors (`*compilation*` panel visible, `!` marks in the source gutter).
- Problem: after a failing build the status bars read only `5ED · 4 LINES LN 1 COL 1 · 47 LINES LN 1 COL 1`; no error count appears anywhere. `crates/fiveed-ui/src/deck.rs` `draw_status_bar` (lines 291–364) takes `(active, follow, (lines, row, col))` and has no error-count path; `crates/fiveed-ui/src/build.rs` `Builds` tracks only `status: String` and `scanned: usize` — the poll loop parses diagnostics (lines 247–260) but counts nothing.
- Design evidence: `docs/themes.md:9` — "Build results appear above `*compilation*`, with a `!` in the source gutter for each reported line and an error count in the status strip."; `docs/design/command-deck/PLAN.md` step 9 — "Both panels' status bars show the error count in red text."; frozen baseline `dfd2c38` `src/custom/5ed_draw.cpp:1198–1215`: while the last build has errors the right end of the status bar shows `%d ERROR%s` in red (`defcolor_special_character`), and `*compilation*` shows `EXIT %d`. The frozen order right-to-left was: `LN … COL …`, then the error count, then the line count.
- Owner: `crates/fiveed-ui/src/build.rs` (`Builds`, `poll_build`), `crates/fiveed-ui/src/deck.rs` (`draw_status_bar`); call site `crates/fiveed-ui/src/draw.rs` (~498 `draw_status_bar(r, …, active, …, position)`).
- Scope and affected surfaces: the pane status strip of every pane while the last build reported errors; nothing else.
- Uncertainty: the exit-code segment (`EXIT n` on `*compilation*`) is not added: the Rust build panel header already prints `… FAILED (exit status: 1)` (`draw.rs` build panel title ~525) and `docs/themes.md` names only the error count.

## Design decision

- `Builds` gains `errors: usize` — the count of `Severity::Error` diagnostics parsed from the current/last build's output. Reset to 0 when a build starts; incremented in the poll parse loop.
- `draw_status_bar` draws `1 ERROR` / `N ERRORS` in `defcolor_special_character` at the right side of the strip when `self.build.errors > 0` — positioned between the right-aligned `LN … COL …` block and the line count, i.e.: position drawn right-aligned first (existing code reduces `max_x`), then the error count right-aligned at the new `max_x`, then `max_x` reduced before the line-count block draws left of it.
- The build panel header, the gutter `!` marks and the other status segments are unchanged.

## Reuse

- `Severity::Error` from `fiveed_project::Diagnostic` (`crates/fiveed-project/src/diagnostics.rs`: `Severity { Error, Warning, Other }`); the diagnostics already parsed in `build.rs` `poll_build` (`Diagnostic::parse`, `.severity`).
- `draw_status_bar`'s existing pattern: `self.ink("defcolor_pop1", fallback)` for theme colors — use `self.ink("defcolor_special_character", 0xffff0000)` (the shipped `theme-command-deck.5ed:31` sets it to `0xFFFF8482`); `text_in_bar` for the text.
- The right-alignment idiom already in `draw_status_bar` (the `position` and `count` blocks: `let left = max_x - pad - r.measure(text, true)` … `max_x = left - pad`).
- Exemplar: the `position` block in `draw_status_bar`.

## Changes

1. `crates/fiveed-ui/src/build.rs`
   - Change: add `pub errors: usize` to `Builds` (init 0 in `new()`); reset to 0 where a build starts (the block around lines 185–200 where `build.status = "RUNNING"` and `build.scanned = 0` is set; also `automatic_build`); in `poll_build`'s diagnostics loop (lines 247–260) count the parsed diagnostics with `severity == Severity::Error` into `self.build.errors` (mind the `self.files` borrow: aggregate in a local counter inside the loop, add after the loop).
   - Preserve: diagnostic parsing, jump hits, the log size limits.
   - Verify: a failing build that reports N `error:` diagnostics gives `errors == N`; a clean build gives 0; starting a new build resets it.

2. `crates/fiveed-ui/src/deck.rs` — `draw_status_bar`
   - Change: after the position block and before the line-count block, if `self.build.errors > 0`, draw `1 ERROR` or `N ERRORS` (`format!("{} ERROR{}", n, if n == 1 { "" } else { "S" })`) right-aligned at `max_x - pad - measure`, in `self.ink("defcolor_special_character", 0xffff0000)`, then reduce `max_x` by its width + padding so the line count sits left of it. Clip via the bar's existing `r.clip` handling.
   - Preserve: the mode segment, FOLLOW/agent segments, position, line count, and their fit checks.
   - Verify: after a failing build the strip shows the red error count on both panes; startup and after a clean build no segment appears; a narrow pane drops the segment when it does not fit (like the other right-side items).

3. Tests
   - Change: add a unit test where the harness allows (e.g. in `crates/fiveed-ui/src/tests.rs` / `tests/session.rs` — check its patterns): either a `poll_build`-level check that a `cc`-style error line increments `errors`, or, if the UI test harness can drive a build, an assertion on `self.build.errors`. Otherwise state in the completion summary what was exercised instead (the render check below covers the visible outcome).
   - Verify: `cargo test -p fiveed-ui` passes.

## Scope

- Inherit: every pane's status bar (the frozen C++ showed the count on all panes: "Both panels' status bars show the error count in red text").
- Verify: the `*compilation*` pane's own status bar shows the count too (same rule; the Rust header already shows the exit status); no count while the build is still running with zero parsed errors (matches the frozen `errors > 0` rule); after a passing build the count resets to none.
- Exclude: the build panel header wording, gutter marks, the `EXIT n` segment (see Uncertainty), other status-bar content.

## Validation

- Product: `bash ~/sysroot-bootstrap/shot3.sh /opt/data/profiles/eng/cache/scratch/ui-shots-fix3` → after the failing `cc` build the status strip shows the red error count (matching the number of `error:` diagnostics in the build output / `!` gutter marks); screenshot `07-buildresult.png` shows it.
- Interface: startup (no build) → no segment; clean build → clears; failing build twice → count resets, not accumulates; both panes; narrow pane truncation.
- System: the count comes from the parsed `Diagnostic`s, not a second text scan.
- Repository: `source ~/sysroot-bootstrap/env.sh`, then in `/opt/data/repos/5ed`: `cargo fmt --all --check` → clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` → clean; `cargo test --workspace --locked` → all pass.

## Stop conditions

- Stop if the `poll_build` borrow structure or missing `Severity` classification makes the count unobtainable without restructuring beyond this plan (report what blocks it).
- Stop if the status-strip right-alignment cannot fit the count without changing the existing segments' positions beyond the two right-side blocks described.

## Design documentation

- After acceptance and validation: none — `docs/themes.md:9` and `PLAN.md` step 9 already state the behaviour.
