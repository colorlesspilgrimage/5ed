# Test review — `fiveed.app` (Pass 2, stream tests-app)

Spec: `docs/plans/audit-pass-plan.md` § Pass 2 → Test review rubric.
Scope: `blood/pkg/fiveed.app/tests/**` (15 files, 258 tests). No source file touched.

Result: **12 tests deleted, 246 kept.** `blood check` ok, `fiveed.app` 246/246 pass,
full workspace 618/618 pass (was 630).

## Deleted tests

| test | file | verdict | reason |
| --- | --- | --- | --- |
| `app: State.new renders a frame through TestApp` | app_test.blood | deleted | Smoke ("painted > 0", contains "5ED"/"Ln 1 Col 1"); the editor empty golden renders the same state at the same 40x8 size and pins every cell. |
| `app: frame matches the golden` | app_test.blood | deleted | Duplicate: identical 40x8 empty-buffer frame already pinned by `editor: empty buffer golden` (`tests/golden/empty.txt`), which is file-based and blessable. |
| `app: golden_diff reports a changed frame` | app_test.blood | deleted | Exercises the `tui.golden_diff` helper, not app code; the one app behaviour it touches (`State.note` changes the frame) is pinned by `editor: hazard string golden`. |
| `app: Exit5ed command quits` | app_test.blood | deleted | Duplicate of the quit path: `keys: on_key routes through the focused map` and `app: Exit5ed key binding quits through on_event` both drive `space q` → `.Quit` + `s.quit` through `apply(Exit5ed)`. |
| `editor: notepad cursor is distinct` | editor_test.blood | deleted | Asserts only that the cursor cell is `ATTR_REVERSE` — the same assertion as `editor: file with cursor and mark golden`; notepad's actual distinct trait (selection background) is asserted in `editor: notepad mode golden`. |
| `input: default mode is command; enter enters insert and escape exits` | input_test.blood | deleted | Every assertion is duplicated: `Command` default and `enter → Insert` in `input: insert mode types printable keys...`; `escape → Command` in `input: prompt and lister keep the editor mode`. |
| `build panel: execute_any_cli target names its output buffer` | build_panel_test.blood | deleted | Repeats `start`/`push_line`/`finish` from `build panel: new, start, clear, push_line and finish` and target-in-frame from `build panel: frame shows the target, status and the output tail`, only with the literal `"*dump*"` instead of `"cargo build"`. |
| `jumps: allow_mouse and default_view_input_handler` | jumps_test.blood | deleted | Accessor round-trip (`AllowMouse` sets `s.mouse`, assert `s.mouse`) plus a no-op arm (`DefaultViewInputHandler` returns `.None`). |
| `parity: app module files exist on disk` | parity_test.blood | deleted | `stat` on six `.blood` source files; a missing module already fails `blood check`/compile. |
| `app: mouse press focuses the overlay surface` | parity_test.blood | deleted | Smoke: asserts only `act is .Redraw`, never the focus change its name claims; cannot fail if mouse press focuses the wrong surface. |
| `app: GitSelect and ListerPick drive panel state` | parity_test.blood | deleted | Only assertion is `s.listers.open == false`, which is already false before the two messages; nothing about panel state is asserted. |
| `listers: frame shows the filter count and only matching rows` | listers_test.blood | deleted | Duplicate of `listers: golden frame` (same `Commands` items, same `sav` query, same 70x16 draw); the golden pins the full frame including `Commands (2/4)`, `> Save all`, and the absence of `Open file`/`Quit`. |

`app_test.blood` had no tests left after the four deletions, so the file was removed
(its `empty_state()` helper was private to it).

## Kept tests (per file)

| file | before | after | kept because (one line) |
| --- | --- | --- | --- |
| agent_panel_test.blood | 10 | 10 | Prompt/session/pty lifecycle, sanitisation, lister, status bar; end-to-end. |
| app_test.blood | 4 | 0 | file deleted (all 4 above). |
| build_panel_test.blood | 16 | 15 | Diagnostic parsing, output cap, scroll clamp, key routing, jumps, goldens. |
| editor_test.blood | 17 | 16 | 8 goldens (incl. hazard/notepad/wrapped), cursor/mark attrs, config flags, insert bar cursor. |
| follow_test.blood | 11 | 11 | Watch caps, diff algorithm, playback timing, agent tags, status sanitisation, golden. |
| git_panel_test.blood | 45 | 45 | Real-git porcelain/history/write tests, patch staging, log ring, URL scrubbing, goldens. |
| input_test.blood | 15 | 14 | Key routing, leader, paste/escape sanitisation, resize clamp, kitty-frame trust. |
| jumps_test.blood | 32 | 31 | Scope edits, jump stack, project trust refusal, quoted paths, fkey errors. |
| keys_test.blood | 42 | 42 | 215-command table, binding table, key names, no-op arms, command dispatch. |
| listers_test.blood | 15 | 14 | Filter/target/clamp, cache invalidation, search caps, sanitisation, 2 goldens. |
| motion_test.blood | 9 | 9 | Hard-coded step/mask/timing literals, zero-clock edge, observe transitions. |
| parity_test.blood | 21 | 18 | CLI args, on_msg transitions, job queue, project_reprint, snippet/command picks, main PoolTasks. |
| pixels_test.blood | 6 | 6 | Ring order, 10 fps quantisation boundaries, spinner glyphs, march head wrap. |
| prompt_test.blood | 9 | 9 | Minibox render, second input, confirm button routing, toast, ask/reword sanitisation. |
| wire_test.blood | 6 | 6 | End-to-end agent wire, disk reload replay, run_step deadline, gfx drain order. |

### Borderline keeps

- `prompt: confirm draws a modal confirm dialog` — the click-routing test already finds `OK`/`Cancel` in the frame, but only this test asserts the `Confirm` header and the dialog title; kept for that, not for the labels.
- `prompt: execute_any_cli asks for the buffer name and the command` — overlaps the Replace second-input test; kept because `needs_second(ExecuteCli)` is a table entry asserted nowhere else.
- `listers: set_items opens with rows and the kind's title` — mostly open/reset state, but `Buffers` is the one title not covered by `titles for every kind`.
- `listers: snippets kind filters and picks by target` — overlaps the fuzzy-filter test; kept for the `Snippets` kind + `target == 7` literal.
- `pixels: level alpha is a visible ramp and the tail never vanishes` — property of a four-entry constant table; kept as the invariant that the ramp is monotone, non-zero at the tail and opaque at level 3.
- `pixels: orbit comet walks the 5x2 ring with a three-pixel tail` — expected value uses the same distance formula as the code, but the ring layout/order (top L→R, bottom R→L) is an independent expectation.
- `pixels: big orbit walks the 5x4 ring in the same direction` — same reasoning as above, different ring geometry.
- `git panel: box indexes and titles` — `boxes[i].index() == i` is trivial, but the titles and the `from_index(9) → Stash` clamp are a contract.
- `git panel: new, open, needs_refresh and close` — mostly default/flag round-trip; kept for the `needs_refresh` three-state predicate and snapshot clear on close.
- `build panel: new, start, clear, push_line and finish` — opens with constructor defaults, but the diagnostic parsing and the reset-on-start assertions are real.
- `build panel: status_text names the state and the jump count` — literal strings, but pins the singular/plural jump branch and the Missing state the golden does not show.
- `editor: draw is repeatable` — idempotence property (no hidden draw-side state mutation).
- `parity: the checklist table covers every M6 row and has no unchecked row` and `parity: every module named by the checklist is a known file` — self-contained copy of the m6-app §11 checklist rather than a live read of the doc, so they guard drift inside the test data only; kept because the rubric lists parity fixtures as keep.
- `app: main provides PoolTasks so the run loop's forks use worker threads` — greps `main.blood` source text rather than behaviour, but is the regression guard for the Deterministic-tasks fork bug.
- `app: draw_frame renders and on_event handles resize and paste` — partly smoke, but exercises the resize clamp and paste path through `draw_frame`/`on_event`.

No test was found to be weak because the code under it is wrong; no source change needed.

## Patterns found (for the other packages)

1. **Golden plus inline duplicate.** A hand-written frame literal in one test file duplicating a file-based golden (`app_test` `GOLDEN_EMPTY` vs `golden/empty.txt`). Look for inline `const GOLDEN_*` strings in test files that have a `golden/` sibling.
2. **Smoke test above a golden.** `State.new renders a frame` asserting `painted > 0` and two substrings when a golden already renders the same state and size.
3. **Assertion weaker than the test name.** `mouse press focuses the overlay surface` asserting only `.Redraw`; `GitSelect and ListerPick drive panel state` asserting only a flag that was already false. Grep test names for verbs the body does not assert.
4. **Duplicate of a stronger end-to-end test.** `Exit5ed command quits` vs the `space q` binding test; `default mode is command; enter enters insert and escape exits` vs the insert-mode test. Single-assertion tests whose path is driven end-to-end elsewhere.
5. **Same inputs, same draw, non-golden restatement.** `frame shows the filter count and only matching rows` vs the `golden frame` built from the identical state.
6. **Accessor/flag round-trip with a no-op arm.** `AllowMouse` sets a bool and the test checks the bool; `DefaultViewInputHandler` returns `.None`. Also constructor-default assertions inside otherwise useful tests.
7. **Self-test of a helper / source-file existence.** `golden_diff reports a changed frame` tests the comparator; `app module files exist on disk` stats source files the compiler already needs.
8. **Second test for a literal argument.** `execute_any_cli target names its output buffer` is the same state machine test with `"*dump*"` instead of `"cargo build"`.

## Counts

| | before | after | deleted |
| --- | --- | --- | --- |
| fiveed.app tests | 258 | 246 | 12 |
| workspace tests | 630 | 618 | 12 |

Gate: `blood check` → `ok: check`; `blood test 'fiveed.app'` → `ok listed=0 picked=246 executed=246 passed=246 failed=0 skipped=0 refused=0`.
