# Test review: fiveed.git, fiveed.proc, fiveed.agentterm

Scope: every test in `fiveed.git` (107), `fiveed.proc` (11) and `fiveed.agentterm`
(35) on branch `fix/tests-git`, reviewed against the Pass 2 test rubric in
`docs/plans/audit-pass-plan.md`. A test was deleted only when it could not fail
for any bug that the remaining suite does not already catch. Source files were
not modified.

## Deleted tests

| test name | file | verdict | reason |
|---|---|---|---|
| signal reaches a spawned child and reap returns its exit | fiveed.proc/tests/proc_test.blood | deleted | Same input and assertion (SIGTERM exit) as "terminate stops early when the signal ends the child"; the rest is a `pid_of` accessor round-trip. `Group.reap` stays covered by the kill and attach tests. |
| an agent keeps its configured fields | fiveed.agentterm/tests/agent_test.blood | deleted | Constructor round-trip of struct fields plus `MAX_AGENT_NAME == 1024` literal (also exercised by the max-name boundary test). |
| a pane's queue and read budgets are bounded | fiveed.agentterm/tests/term_test.blood | deleted | Asserts constant literals (`QUEUE_LIMIT`, `QUEUE_CHUNKS`, `READ_CHUNK`, `MIN_ROWS/COLS`) and builds a channel as smoke; no behaviour depends on the exact values being restated. |
| the directory watch limits match the ported watcher | fiveed.agentterm/tests/watch_test.blood | deleted | Asserts constant literals (`MAX_DIRS`, `MAX_DEPTH`, `MAX_FILE_SIZE`, `NUL_SCAN_BYTES`, `MAX_PENDING`, `MAX_SCAN_ENTRIES`, `MAX_PANE_FILES`); each limit's behaviour is tested by the bound/truncation tests below. |
| change forwards status flags | fiveed.git/tests/model_test.blood | deleted | Constructor plus trivial forwarding of `Status.staged/fully_staged/conflicted`; the flag logic is covered by "porcelain status maps to typed flags" and the forwarding is exercised through integration tests. |
| invalid refs are refused | fiveed.git/tests/model_test.blood | deleted | Only caller of the private `model.clean_ref`, which is now dead in `model.blood` (see notes). The live `model.check_ref` is tested in repo_test. |
| lists hold rows per kind | fiveed.git/tests/model_test.blood | deleted | Container push/get/set round-trip for one kind; the same accessors are exercised on every list by the repo/ops integration tests. |
| cancelled errors are recognised | fiveed.git/tests/process_test.blood | deleted | Strict subset of "git errors are typed with stable names", which asserts `is_cancelled` (free and method) for Cancelled, TimedOut, OutputLimit, Io and Failed. |
| ignore_line anchors and escapes a path | fiveed.git/tests/ops_test.blood | deleted | Plain path is pinned by "ignore_file creates and appends to .gitignore" (`/fresh\n`), and bracket/space escaping is pinned by "ignore_line escapes globs, comment and negation markers" (`sub/[ab]`, `trail `). |
| clean_ref refuses empty, option-like and NUL names | fiveed.git/tests/history_test.blood | deleted | Duplicate of repo_test "reference names refuse empty, option-like and NUL names" (same `model.check_ref`, same refusals); used a test-only `ref_ok` wrapper, now removed. |
| labels escape newlines and tabs and truncate at a char boundary | fiveed.git/tests/history_test.blood | deleted | Duplicate of model_test "hostile paths and subjects have controls removed" and "truncate keeps a char boundary and appends an ellipsis" (same `display_label`/`truncate` functions; the `a…b`/2 cut is the same mid-scalar boundary as `éé`/3). |
| an empty task has no result and closes cleanly | fiveed.git/tests/repo_test.blood | deleted | Smoke on the constructor `Task.empty`: poll none / running none / close. "a task can be cancelled before it starts" covers the same path and the `running is None` branch of `Task.cancel`. |
| porcelain status detects an unborn branch | fiveed.git/tests/repo_test.blood | deleted | `parse_porcelain_status` has no unborn branch (it returns the head text verbatim); the three `unborn()` assertions are copied from model_test "unborn headers are recognised". Header parsing is covered by "porcelain status parses tracked, renamed and untracked records". |
| labels escape controls and truncate on a character boundary | fiveed.git/tests/repo_test.blood | deleted | Duplicate of refs_test "display label sanitizes controls and truncates at a char boundary" (which pins the exact 4096/4097 boundary) and model_test's `display_label` test. |

## Kept tests (per-file summary)

| test name | file | verdict | reason |
|---|---|---|---|
| 11 of 14 kept | fiveed.git/tests/model_test.blood | kept | Porcelain flag mapping, stage-byte table, tabs invariant, display-label/truncate sanitisation, changes parser + malformed records, unborn headers, hunks/offset and preview-hunk literals. |
| 11 of 11 kept | fiveed.git/tests/lines_test.blood | kept | Hard-coded expected patch literals for every branch: empty, no hunk, added/removed selection, inclusive ranges, staged direction, side choice, multi-hunk, no-newline marker, create/delete/mode. |
| 12 of 13 kept | fiveed.git/tests/process_test.blood | kept | Filter neutralisation (repo + worktree), filter cache revalidation, typed cancellation, empty-args rejection, missing git, timeout kill of group, output limit, env overlay, stdin, nonzero status. |
| 12 of 13 kept | fiveed.git/tests/ops_test.blood | kept | Op/MARKS contract, ignore_line escaping table, ignore_file create/append/refusals (tracked, newline path, symlink), merge/rebase/cherry-pick/revert/abort in linked worktrees, discard (`-f`, glob paths, conflicted, rename), cancel hanging fetch, local writes not cancellable. |
| 12 of 14 kept | fiveed.git/tests/history_test.blood | kept | Reflog undo parsing (incl. option-like target), Info.find lookup, hex commit-name validation, parse_log/parse_diff_tree literals + malformed, log rows, squash/fixup/move, reword shell-literal injection, stale snapshot refusals, reset/revert/checkout, cherry-pick/undo, commit files/diff/message. |
| 19 of 19 kept | fiveed.git/tests/refs_test.blood | kept | Info remote preference + split, status summary branches, track counts parser, display-label 4096 boundary, worktree/submodule row parsing, RefAction argv literals, checkout/delete/push/worktree/submodule flows, option-like refusals end-to-end, `+refspec` not forced, no signature checks from repo config, bounded branch header. |
| 12 of 15 kept | fiveed.git/tests/repo_test.blood | kept | Cancel-before-start branch, porcelain parser, `check_ref`, `hash_name` bounds, and the integration/security tests for staging, stashing, stale positions, filters, external diff and submodule filters. |
| 2 of 2 kept | fiveed.git/tests/parity_probe_test.blood | kept | Pins `pkg/git` capability probe behaviour (unsupported extensions / format fail closed) against real repositories. |
| 5 of 5 kept | fiveed.git/tests/parity_reads_test.blood | kept | Parity fixtures pinning byte-identical porcelain output and fast-path reads against the git CLI. |
| 10 of 11 kept | fiveed.proc/tests/proc_test.blood | kept | Terminate grace/escalation/reap-early branches, kill, attach bounds, host-mode truth table, env_arg/host_argv wrapper literals, empty-args edge. |
| 4 of 5 kept | fiveed.agentterm/tests/agent_test.blood | kept | Config parsing: order and full field set, absent/not-a-list, malformed entries skipped, 1024-byte name boundary. |
| 18 of 19 kept | fiveed.agentterm/tests/term_test.blood | kept | Real pty session, spawn cwd/size clamp, missing program, poll_read activity/idle/promptness, 1.1 MB burst, mouse protocol gating + cap, resize debounce/clamp, key encoding, paste sanitisation + bracketing, reply queue, emulator wrapping, stop/kill. |
| 10 of 11 kept | fiveed.agentterm/tests/watch_test.blood | kept | Watcher filter rules, dir/file/depth/scan/pane bounds, new-directory watch, text-file filter edge cases (dots, backups, NUL at boundary, exact size), non-directory open error. |

## Borderline keeps

- `fiveed.git` repo_test "commit names are hexadecimal and bounded" and history_test
  "valid_commit accepts only hexadecimal object names": two functions with
  overlapping rules (`repo.hash_name`, `history.valid_commit`); each is the only
  test of its own function, so both stay.
- `fiveed.git` refs_test "info new, push remote and split remote": opens with
  `Info.new()` default assertions (weak) but the remote-preference and
  longest-match split logic is non-trivial and only covered here.
- `fiveed.git` refs_test "status summary names upstream, ahead, behind and gone":
  formatting helper, but the branch precedence (gone over ahead/behind) is real
  and the status-header integration tests depend on the wording.
- `fiveed.proc` proc_test "env_arg is one argument": small formatting helper, but
  it pins the `--env=K=V` argument contract with the host-spawn wrapper.
- `fiveed.git` repo_test "a task can be cancelled before it starts": uses the
  test-only `Task.empty` constructor, but it is the only test of `Task.cancel`'s
  `running is None` branch.

## Notes for follow-up (source untouched)

- `fiveed.git/model.blood` private `clean_ref` is now unreferenced; it was kept
  alive only by the deleted "invalid refs are refused" test. `model.check_ref`
  is the live validator. Candidate for deletion in a source pass.
- `fiveed.git/repo.blood` `Task.empty` is now referenced only by repo_test's
  cancel-before-start test (public API, but no production caller).

## Before / after counts

| package | before | after | deleted |
|---|---|---|---|
| fiveed.git | 107 | 97 | 10 |
| fiveed.proc | 11 | 10 | 1 |
| fiveed.agentterm | 35 | 32 | 3 |
| total | 153 | 139 | 14 |

Workspace total: 630 before, 616 after. `blood check`: ok. All remaining tests
green, 0 skipped, 0 refused.

## Patterns found

- **Constant-literal tests.** `agentterm` had three tests whose entire body was
  `assert CONST == <literal>` (plus a channel constructor as smoke). The
  behaviour behind each limit is already tested by the bound/truncation cases;
  the literal restatement cannot fail for any bug those miss.
- **Constructor round-trips.** `Agent { ... }` field reads, `Task.empty()`
  poll/running none, `Lists.push/get/set` on one kind, `Change` forwarding
  `Status` flags. These assert the language's field storage, not 5ed logic.
- **Triplicated helpers.** `display_label`/`truncate` were tested four times
  across model_test, history_test, repo_test and refs_test; `check_ref` twice
  (model_test via a dead private copy, repo_test directly, history_test via a
  test-only `ref_ok` wrapper). Kept the strongest per behaviour: model_test for
  escaping/char-boundary truncation, refs_test for the exact 4096 boundary,
  repo_test for `check_ref`.
- **Test-only wrappers.** `history_test`'s `ref_ok` existed only to call
  `model.check_ref`; the private `model.clean_ref` existed only to be called by
  "invalid refs are refused". Both are now gone from tests; `clean_ref` is dead
  source.
- **Smoke on a parser that has no branch.** "porcelain status detects an unborn
  branch" did not exercise detection at all: the parser returns the header
  verbatim, and the `unborn()` assertions were a copy of model_test's.
