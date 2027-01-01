> **Historical record (point-in-time).** This audit was written before the TUI pivot removed the graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`); references to them describe the former tree. See [README](../../README.md) and [docs](../README.md) for the current tree.

# Rust duplication and consolidation audit

Date: 2026-12-24
Scope: `/home/samh/Work/5ed/crates/*` (product Rust only for line estimates; test-only duplication is listed separately)
Method: ripgrep + line counts, Python 5-line exact-block scan, and normalized function-body similarity scan (`difflib`), followed by targeted source inspection. No source files were modified.

## Bottom line

- Prior shrink work left **very little exact copy-paste** in product code. A 5-line sliding-window scan found only ~18 blocks of six or more matching lines, and almost all of those are face tables, test fixtures, or short local helpers.
- There is nevertheless **structural / semantic near-duplication** in a handful of places: lister choice providers, process spawning/timeout handling, sanitization/truncation helpers, process-group lifecycle code, draw helpers, and a few tightly related core/terminal routines.
- Realistic, behavior-preserving savings are **low hundreds of product lines total (~230–350 lines, roughly 0.8–1.2% of the current 29,605 product lines)**, not thousands. Getting a much larger reduction would require changing behavior or removing features, which is out of scope for a dedup audit.
- The current product count is **29,605 lines**, above the 26,991 final figure recorded in `HARDENING_PLAN.md` (the tree has since grown through later audit/hardening work). The old "no dead code or duplicated blocks left" claim is accurate for literal block copies but does not cover the structural consolidations below.

## Prioritized opportunities

| Rank | Opportunity | Key evidence (`file:line`) | Proposed shared abstraction / location | Effort | Est. product lines saved | Risk |
|---:|---|---|---|---:|---:|---|
| 1 | Consolidate lister/query choice providers and filtered counts | `crates/fiveed-ui/src/query.rs:52-91`, `182-196`, `365-401`; `buffers.rs:7-82`; `completion.rs:264-328`; `navigation.rs:300-345` | A small choice-source/descriptor helper in `fiveed-ui/src/query.rs`, with per-provider row/filter helpers reused by both `choices` and `choices_len`/`total` | M | 45–65 | Medium |
| 2 | Unify bounded sanitize/truncate helpers in UI text module | `crates/fiveed-ui/src/lib.rs:60-165` (`clean_limited` vs `clean_lines`, `raw_prefix`, `finish_limited`) | One internal `bounded_clean(s, max, clean_fn)` helper; keep `clean_controls` delegating to `fiveed_git::clean`; optionally align with `fiveed-git/src/lib.rs:32-53` (`clean`/`label`/`truncate`) | S–M | 20–25 | Medium |
| 3 | Reuse the bounded git command runner instead of a second `git log` implementation | `crates/fiveed-ui/src/start.rs:282-386` (`bounded_log` + `read_git_log`, ~105 lines) vs `crates/fiveed-git/src/process.rs:300-390` (`Guard`/`exec`, timeout, output cap, kill/cancel) | Expose a bounded command/log helper from `fiveed-git::process` (or a reusable runner method) and call it from `start.rs`; preserve the specific env/config flags and log cap | M–L | 45–70 | High |
| 4 | Share process-group spawn/terminate lifecycle helpers | `crates/fiveed-project/src/jobs.rs:87-125`, `155-250`; `crates/fiveed-terminal/src/lib.rs:89-130`, `340-388`; `crates/fiveed-git/src/process.rs:55-80`, `311-375` | Small shared process utility (new tiny internal crate or common module) for `process_group(0)`, TERM→grace→KILL, and child reaping; keep each caller's I/O loop | L | 25–45 | High |
| 5 | Consolidate draw primitives and duplicated sizing/painting helpers | `crates/fiveed-ui/src/draw/build_panel.rs:247-281` (`round_corner`); `deck.rs:296-312` (`mood_width` duplicates `chrome::mood_pill` sizing); `menus.rs:1424-1440` (`rect_right`, `rect_bottom`, `intersect`) | Use `chrome::boxed`/`round_rect` for the build card if pixel comparisons allow; export a `chrome::mood_pill_size`; use `Rect::intersect` and add `Rect::right/bottom` | M | 35–55 | Medium–High (visual) |
| 6 | Collapse duplicated undo/redo and save validation paths in core | `crates/fiveed-core/src/lib.rs:672-703` (`undo`/`redo`); `crates/fiveed-core/src/file.rs:245-290` (`save`/`prepare_save`) | Internal `apply_history_step` helper; shared save preflight returning target/current state | S–M | 20–30 | Medium (data-loss/undo semantics) |
| 7 | Share terminal row-scrolling and mode logic | `crates/fiveed-terminal/src/screen.rs:94-165` (`scroll_up`/`scroll_down`); `386-445` (`set_mode`/`mode_state`) | Internal `scroll_rows(direction, ...)` helper preserving work-cost accounting; shared mode-bit helper | M | 15–25 | High (emulator golden tests) |
| 8 | Reduce repeated panel key-dispatch prologues and confirm/question boilerplate | `crates/fiveed-ui/src/git/branches.rs:14-100`, `files.rs:7-70`, `commits.rs:231-320`, `stash.rs:6-18` | Small helper for shift-only gating and shared question formatting where the messages are identical; keep the per-list key tables explicit | S–M | 10–20 | Medium |
| 9 | Remove dead/test-only wrappers and tiny duplicate geometry helpers | `crates/fiveed-ui/src/build.rs:77-105`; `menus.rs:88-92`; `menus.rs:1424-1440` | `#[cfg(test)]` where test-only, delete unused wrappers; `Rect` helpers | S | 10–15 | Low |

## Detailed findings

### 1. Lister / query choice providers and filtered counts (highest-value consolidation)

The command/lister architecture already has a single `Query::choices` entry point, but the same lister-kind dispatch and filtering logic is reimplemented for every count/total path:

- `crates/fiveed-ui/src/query.rs:52-91`: `CommandQuery::choices` and `choices_len` repeat the same `command::Lister` match arms and filter predicates (`contains`, projects, agents, buffers, choices, themes).
- `crates/fiveed-ui/src/query.rs:182-196`: `Query::total` repeats the same lister-kind match again to report unfiltered totals.
- `crates/fiveed-ui/src/query.rs:365-401`: `command_choices`, `project_choices`, and `agent_choices` each independently build rows from filtered iterators.
- `crates/fiveed-ui/src/buffers.rs:7-82`: `buffer_choices_len` reimplements the path/label construction, sanitization, dirty marker, and lowercase filtering from `buffer_choices`. It duplicates ~25 lines and, despite the comment "without formatting the rows", still formats and sanitizes every label.
- `crates/fiveed-ui/src/completion.rs:264-328`: `choice_list`, `choice_list_len`, and `choice_total` repeat the `ChoiceLister` match and snapshot candidate filtering three times.
- `crates/fiveed-ui/src/navigation.rs:300-345`: `jump_choices` and `jump_choices_len` repeat jump-list lookup, line extraction, lowercase conversion, and filter matching.
- `crates/fiveed-ui/src/menus.rs:540-542`: `theme_choices_len` and `theme_choices` already share `themes::choices`, which is the right pattern to extend to the other listers.

Proposal: keep `Query::choices` as the public entry point, but introduce an internal descriptor/source helper that answers both "filtered rows" and "filtered count" from the same filter function. For example:
- per provider, a `matches(&self, filter)` / filtered-iterator function used by both row construction and counting;
- a single `lister_info` match in `query.rs` returning title/filterable source/total;
- for buffers, extract `search_label(&File) -> String` so both paths agree on sanitization and filtering, and let the count path avoid constructing `Choice` objects while still applying the same predicate.

This removes drift between row filtering and counts (selection clamping depends on `choices_len`, while display and Enter resolution use `choices`), with the main risk being accidental changes to case folding or ordering; existing lister tests in `crates/fiveed-ui/src/tests/listers.rs` and inline tests cover much of this.

### 2. Sanitization and truncation helpers

- `crates/fiveed-ui/src/lib.rs:106-165`: `clean_limited` and `clean_lines` are near-identical copies (similarity ~0.88 from the function scan). Both call `raw_prefix`, check for control characters, fast-path non-control prefixes, otherwise clean and call `finish_limited`; the only real difference is cleaning all controls (`fiveed_git::clean`) versus keeping `\n`/`\t` (`clean_multiline`).
- `crates/fiveed-ui/src/lib.rs:60-64`: `clean_controls` is a thin delegate to `fiveed_git::clean`; that layering is already reasonable, though the naming suggests two separate sanitizers.
- `crates/fiveed-git/src/lib.rs:32-53`: `clean`, `label`, and `truncate` duplicate the same concepts (control replacement, char-boundary byte cap, ellipsis) as the UI helpers, but for repository text.
- `crates/fiveed-app/src/main.rs:693-695`: `ime_text` intentionally *drops* control characters instead of replacing them with U+FFFD; it should not be merged into `fiveed_git::clean`.

Proposal: in `fiveed-ui/src/lib.rs`, factor `clean_limited`/`clean_lines` through a single `bounded_clean(s, max, is_allowed/clean)` helper, preserving the current fast-path and exact truncation behavior. Consider moving the generic `raw_prefix`/ellipsis-at-char-boundary logic into a small shared utility if `fiveed-git::truncate` can reuse it without adding a dependency cycle (`fiveed-ui` already depends on `fiveed-git`). Keep `ime_text` separate and document why.

Risk comes from security-sensitive sanitization tests (`lib.rs` clean tests and fuzz tests): the output bytes, replacement characters, and truncation boundary must remain identical.

### 3. Bounded `git log` runner in the start screen

`crates/fiveed-ui/src/start.rs:282-386` implements an entire bounded command runner for the start screen:

- `bounded_log` assembles `git -C ... -c core.fsmonitor=false -c color.ui=false log ...` with `GIT_PAGER`, `GIT_EDITOR`, `GIT_TERMINAL_PROMPT`, `GIT_OPTIONAL_LOCKS` hardening.
- `read_git_log` spawns the child, creates a reader thread, enforces `GIT_LOG_LIMIT` via `Read::take`, polls with `recv_timeout`, kills/waits on timeout, disconnect, or overflow, and then polls `try_wait` to collect the exit status.

`crates/fiveed-git/src/process.rs` already contains closely related machinery: `Guard` drop kills the process group, `exec` drains bounded stdout/stderr with poll, enforces timeouts, handles cancellation with SIGTERM→grace→SIGKILL, and reports status/output. The two implementations are not byte-for-byte duplicates, but they represent two separate solutions to "run a hardened git command with bounds and timeout". The start implementation also runs a blocking spawn in a helper used by `collect_commits`; preserve its non-blocking/stale-result behavior (`start.rs:963` test) when consolidating.

Proposal: add a public bounded runner API in `fiveed-git::process` that accepts an explicit `Command`, timeout, and byte limit (or a `run_log` helper built on it), implemented using the existing guard/drain/poll facilities. Then either:
- have `start.rs` call that API while keeping its command construction in one place, or
- route `git log` through `Runner::run_with` with a configurable timeout/limit; this requires care because `Runner` currently picks timeout/limit by subcommand name and includes filter discovery.

This is the largest single estimated saving (45–70 lines), but also the highest-risk functional change because it touches timeout, pipe draining, process-group cleanup, and UI background polling. Do this with dedicated regression tests for slow/hostile git output and timeout paths.

### 4. Process-group lifecycle across project, terminal, and git

All three crates independently implement "spawn in a new process group, then terminate child and group with grace periods and reap":

- `crates/fiveed-project/src/jobs.rs:87-125`: `Job::spawn` uses `.process_group(0)` and nonblocking pipe; `155-250` handles signal, stop, poll (`try_wait`), Drop, and kill.
- `crates/fiveed-terminal/src/lib.rs:89-130`: PTY spawn via `setsid`/`flatpak-spawn`; Drop at `370-388` sends `SIGHUP`, polls `try_wait` for up to ~200 ms, then `SIGKILL` and wait.
- `crates/fiveed-git/src/process.rs:55-80`: `Guard` kills the process group and child on drop; `311-375` implements TERM/grace/KILL cancellation during polling.

The I/O loops differ enough (pipe vs PTY vs poll/event wake) that a single all-encompassing runner would be a poor fit. The common part is the small child-lifecycle contract: spawn in a process group, drop guard, grace-step termination, and reap. A small internal process helper crate (or module in a shared lower-level crate) could own that, leaving each subsystem with its own poll/drain loop. Estimate 25–45 lines saved with high effort and high risk because signal delivery and shutdown behavior are hardened; not worth doing opportunistically without dedicated process tests.

### 5. Draw primitives and duplicated sizing/painting helpers

Checked the draw stack in `chrome.rs`, `menus.rs`, `deck.rs`, `draw/build_panel.rs`, `draw/panes.rs`, `git/draw.rs`, `start.rs`, and `agents.rs`.

Real consolidation candidates:

- `crates/fiveed-ui/src/draw/build_panel.rs:247-281` (`round_corner`) manually rasterizes four rounded corners plus straight hairline edges (`35-85`). `chrome::boxed` / `chrome::round_rect` already draw a rounded border with inner fill via the renderer shader (`crates/fiveed-ui/src/chrome.rs:184-190`, `337-348`). Replacing the manual corner trimming with `chrome::boxed(r, card, rad, palette.margin, palette.panel)` (and/or `r.outline`) would save ~35–40 lines, but may change anti-aliasing/pixel output in the Command Deck build card; keep only if screenshot comparisons confirm equivalence.
- `crates/fiveed-ui/src/deck.rs:296-312` (`mood_in_bar`, `mood_width`) duplicates the small mood-pill sizing formula already embedded in `chrome::mood_pill` (`crates/fiveed-ui/src/chrome.rs:270-315`: `5 + SMALL_PX + 5 + measure + 9`, height `22.max(line + 4)`). Add a `chrome::mood_pill_size` or return width from a sizing helper; saves ~8–12 lines and prevents the two variants from drifting.
- `crates/fiveed-ui/src/menus.rs:1424-1440` defines local `rect_right`, `rect_bottom`, and `intersect`; `intersect` duplicates `Rect::intersect` in `crates/fiveed-render/src/lib.rs:93-101`. Moving `right()`/`bottom()` onto `Rect` (or using existing expressions) removes ~10–15 local lines.
- `deck.rs:239-293` `spill` and `right_spill` repeat pill width (`text_w + dot_w + 18`) and layout calculations; a small `spill_size` helper removes a few lines.

Checked but not recommended:
- `menus.rs:244-263` `dot` is a crisp integer-rasterized dot, while `chrome::round_rect`/`r.rounded` uses the anti-aliased SDF shader. They are intentionally different visual primitives.
- `menus.rs:95-118` `wrap_lines` wraps at word breaks using renderer measurement, whereas `wrap.rs` manages buffer wrapping/columns. Their contracts are different; a shared helper would add complexity without meaningful savings.
- `start.rs` drawing functions (`section_header`, `draw_status`, `draw_chord`) mostly compose `chrome` helpers already; no large duplicated primitive block was found.
- `git/draw.rs` has its own card layout and row rendering but uses `chrome` for pills/keycaps/dots; its layout math is git-panel-specific rather than a duplicate of generic draw helpers.

### 6. Core history and save validation

- `crates/fiveed-core/src/lib.rs:672-703`: `undo` and `redo` are nearly identical (body similarity ~0.91): pop from one stack, apply text changes forward/reverse or returns state, update state, push to the other stack. A shared helper taking the source stacks and direction would save ~10–15 lines.
- `crates/fiveed-core/src/file.rs:245-290`: `save` and `prepare_save` duplicate the same preflight: require path, check stamp against disk, refuse if changed, no-op if clean, choose canonicalized target if existing else original/new path. Factoring a `preflight()` helper returning `(path, target, current, data)` would save ~12–16 lines and prevent the two paths from diverging.
- `crates/fiveed-core/src/lib.rs:175-200`: `common_prefix` / `common_suffix` are symmetric block-comparison helpers (~0.76 similarity). They are performance-sensitive (4 KiB memcmp blocks before byte-by-byte tail) and small; not worth abstracting unless touched for another reason.
- Risk: undo/redo and save path/atomic-write logic are correctness- and data-safety-critical. Pure helper extraction is reasonable only with existing safety tests.

### 7. Terminal emulator scroll and mode helpers

- `crates/fiveed-terminal/src/screen.rs:94-140` `scroll_up` vs `141-165` `scroll_down` repeat work-cost charging, blank-row creation, rotate, and clearing logic. A shared `scroll_rows(direction)` helper could save 15–20 lines.
- `screen.rs:386-445` `set_mode` and `mode_state` repeat private-mode dispatch/bit patterns; another ~5–10 lines could be saved with a shared mode descriptor.

Risk is high: the emulator is validated against a golden file and recorded streams, and the work-budget accounting (`charge`) must remain exact to avoid hostile-stream behavior changes. Treat as low priority unless the emulator is already being modified.

### 8. Panel listers and key dispatch

The git panel key handlers (`git/branches.rs`, `git/commits.rs`, `git/files.rs`, `git/stash.rs`) all start with repeated modifier gating (`shift_only`, `mods != 0`/control special cases) and many `ask`/`confirm` calls; `git/menu.rs` separately maintains the command label table and replay encoding. The higher-level structures are already separate per list, and the actual key semantics differ enough that a giant dispatcher would reduce clarity.

Reasonable small consolidation: a helper for the repeated shift-only prologue and shared confirmation/message formatting where strings are identical, or a small `Panel::confirm_with` wrapper. Estimated 10–20 lines saved, risk medium because key handling is user-visible and covered by menu/list tests.

### 9. Dead-code / tiny cleanup

- `crates/fiveed-ui/src/build.rs:77-80`: `warning_count` is marked `#[allow(dead_code)]`; `build.rs:99-103` `ViewContext::build_warnings` is also `#[allow(dead_code)]`, while the actually used test helpers in `impl Editor` are already `#[cfg(test)]` (`build.rs:119-131`). Remove the unused non-test wrapper or gate it with `cfg(test)`.
- `crates/fiveed-ui/src/menus.rs:88-92`: `matched_runs` is marked `#[allow(dead_code)]` and is referenced only by tests (`menus.rs:1513-1519`); production uses `matched_runs_parts`. Move/gate it with test code or remove the allow.
- No other meaningful dead product functions were found by `#[allow(dead_code)]` or reference scans. Public APIs like `fiveed_syntax::Lexer::saw_end` and `fiveed_core::Document::prepare_save_new` are exercised by integration tests and should remain public.

## Test-only duplication (excluded from product line estimates)

These are not counted toward the 29,605 product-line metric and do not affect binary size; they only matter for test maintenance/CI time.

- Identical `code_editor` fixture (11 significant lines, similarity 1.0) repeated in `crates/fiveed-ui/src/input.rs:303`, `code.rs:285`, and `editing.rs:485`. Centralizing in `crates/fiveed-ui/src/tests/mod.rs` (already has an `editor` fixture) would remove ~22 test lines.
- `crates/fiveed-ui/src/lib.rs:198-220` `old_clean_limited`/`old_clean_lines` are intentionally retained reference implementations used as test oracles for the optimized sanitizers (~0.98 similarity). Keep them; they are valuable regression protection.
- Similar FIFO/symlink timeout test setup in `start.rs:904-949` and `themes.rs:379-428` (~0.64 similarity); budget-test setup in `files.rs:664-711` and `build.rs:622-673`; repeated click/drag fixtures in `fiveed-terminal/src/select.rs:151-245`; repeated drain-timeout setups in `fiveed-platform/src/selection.rs:275-330` (already has a small `pipe()` helper). Consolidating test helpers could save roughly 40–80 test lines, but should be done only to reduce flakiness/maintenance, not for size.

## Checked and intentionally not merged

- **Path handling:** `fiveed-ui/src/open.rs:214-228` `normalize`, `deck.rs:83-93` `tilde`, `134-181` `header_dir`/`compact_path`, `start.rs:493-501` `path_name`, and `fiveed-project/src/lib.rs:77-91` `discover` each have different semantics (lexical `..` resolution, home/base shortening, display basename, directory ancestry search). Only tiny shared display helpers (e.g. home-relative prefix) are plausible; estimated <10 lines, not worth abstraction churn.
- **Parsers:** `fiveed-config/src/lib.rs:129-260` is a config lexer/parser; `fiveed-project/src/lib.rs:92-110` reads parsed `Value` fields; `fiveed-project/src/diagnostics.rs` parses compiler diagnostic locations; `fiveed-project/src/reprint.rs` serializes config back to text. They operate on different grammars and should not share a parser.
- **Wrap/layout:** `fiveed-ui/src/wrap.rs` handles buffer columns/rows; `menus.rs::wrap_lines` handles pixel-measured UI text. Not duplicates.
- **Input-method sanitization:** `fiveed-app/src/main.rs:691-695` drops controls from IME text rather than replacing them, unlike `fiveed_git::clean`; keep distinct.
- **Draw primitives that look similar but are not:** crisp `dot` rasterizer vs shader `rounded`; git card layout vs generic pane chrome; face ASCII-art tables are data, not duplication.

## Suggested order of work

1. Lister/query `choices` + `choices_len`/`total` consolidation (`query.rs`, `buffers.rs`, `completion.rs`, `navigation.rs`) — best savings-to-risk ratio.
2. Unify `clean_limited`/`clean_lines` behind one bounded sanitizer helper (`fiveed-ui/src/lib.rs`).
3. Only after dedicated process tests, consolidate the bounded git log runner and, if justified, small process-group lifecycle helpers.
4. Defer visual draw changes (`round_corner`, mood sizing) until screenshot regression checks are available.
5. Treat core undo/save, terminal emulator, and panel key refactors as low-priority opportunistic cleanups when those areas are already being changed.
