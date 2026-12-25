> **Historical record (point-in-time).** This audit is retained for context and is not current security guidance; verify current code and process behavior before relying on it. See [README](README.md) and [docs](docs/README.md).

# Security audit and hardening (security stream)

Branch: `sec/swarm` (worktree `/home/samh/Work/5ed-wt-sec`).

## Scope and method

The audit covered every untrusted-input surface called out in
`HARDENING_PLAN.md`:

- Parsers: `fiveed-config` (config, themes, bindings, references/cycles),
  `fiveed-project` (`project.5ed`, diagnostics, build/job launching),
  `fiveed-terminal` (escape parser, emulator, screen/reflow, selection,
  mouse/key encoding), `fiveed-syntax` (byte lexer and index).
- Buffers and UI: `fiveed-core` (file I/O, gap buffer, edit/reload/find),
  `fiveed-ui` (wrap/virtual indent, search/replace, open lister, start
  screen, git panel, listers, clipboard, path handling).
- Process and filesystem safety: `fiveed-git` process runner, ref/path/
  argument validation, history editing environment, flatpak-spawn wrapping;
  `fiveed-project` build discovery and jobs; terminal PTY spawn; start-screen
  git calls; document save/rename/delete/symlink handling.
- Unsafe code: all `unsafe` blocks in `fiveed-render` (`lib.rs`, `theme.rs`)
  and `fiveed-platform` (`lib.rs`, `selection.rs`), including atlas bounds,
  FreeType bitmap assumptions, GL object lifetimes and pointer conversions.
- Dependencies: manual inspection of `Cargo.lock` and `deny.toml` only;
  `cargo-audit`, `cargo-deny` and advisory databases were not available
  offline.

Method: source review of every input-driven path, seeding of hostile inputs
(extreme numbers and nesting, invalid UTF-8, NUL, unterminated constructs,
huge files and single-line files, hostile repository names/messages,
extreme window/grid/scale values), grep audit of `unwrap`/`expect`/indexing
in input-driven code, deterministic seeded PRNG tests (fixed xorshift seeds,
bounded iterations), and regression tests for every fixed finding. All new
tests are offline and fast.

Behaviour for ordinary valid input is unchanged. The new bounds only apply
to pathological input far outside normal use (see residual notes for the
exact caps).

## Threat model

The editor opens files, project files, themes, config/bindings, git
repositories and agent/build output that may come from an untrusted source.
Untrusted input must not cause a panic, unbounded allocation or CPU work,
memory unsafety, control-character injection into the UI, argument/option
injection into git or build commands, or unintended file operations. Project
commands and agents remain explicit user features; project build commands
still require the existing approval flow.

## Findings

| ID | Severity | Component | Input / impact | Fix | Regression test |
| --- | --- | --- | --- | --- | --- |
| SEC-01 | High | `fiveed-terminal/emulator.rs`, `screen.rs` | `Emulator::new`/`resize` accepted `u16::MAX` rows/cols and allocated a 65535x65535 grid (OOM kill). | Clamp emulator grid to 1024 columns and 512 rows, matching the PTY clamp in `lib.rs`. | `fiveed-terminal/tests/fuzz.rs::extreme_resize_is_clamped` |
| SEC-02 | High | `fiveed-terminal/parser.rs` | CSI `I`/`Z` (CHT/CBT) looped up to 999999 params, each scanning the tab line; tiny escape sequence caused a multi-second CPU spike. | Cap iterations at `cols` (exactly equivalent because each step moves at least one cell to the edge). | `fiveed-terminal/tests/fuzz.rs::huge_graphics_params_are_bounded_work` |
| SEC-03 | Medium | `fiveed-terminal/parser.rs`, `emulator.rs` | Overlong UTF-8 (e.g. `E0 80 9B`) decoded to C0 controls and C1 controls were stored in cells, allowing control characters to reach selection/copy and display. | Validate minimum code point per sequence length; map C0/C1/DEL/surrogates/out-of-range to U+FFFD. | `fiveed-terminal/tests/fuzz.rs::overlong_utf8_cannot_store_control_characters` |
| SEC-04 | Medium | `fiveed-terminal/parser.rs` | OSC 0/2 titles kept C1 control characters (valid UTF-8) and could carry terminal controls into UI title state. OSC 52/8 are ignored (verified). | Filter all `char::is_control` from decoded title; still bounded to 256 bytes. | `fiveed-terminal/tests/fuzz.rs::title_and_osc_strings_drop_control_characters` |
| SEC-05 | Medium | `fiveed-terminal/parser.rs` | CSI `b` (REP) repeated up to 65536 times per ~6-byte sequence; amplification on small terminals. | Cap repeats to `min(cols*rows, 65536)` (at least 1), preserving normal screen-sized repeats. | `fiveed-terminal/tests/fuzz.rs::huge_graphics_params_are_bounded_work` |
| SEC-06 | Low | `fiveed-terminal/input.rs` | `encode_mouse` computed `x.max(0)+1` / `v+32` on `i32`; extreme coordinates overflowed (debug panic / release wrap). | Use saturating arithmetic for coordinate and SGR/UTF-8 conversions. | `fiveed-terminal/tests/fuzz.rs::mouse_encoding_handles_extreme_coordinates` |
| SEC-07 | Medium | `fiveed-project/lib.rs` | A hostile `project.5ed` could set `load_paths` to `/` (recursive, `*` patterns) and make the editor walk/open an unbounded tree. | Bound project scans to 100,000 files and 1,000,000 directory entries; return a clean error. | `fiveed-project/src/lib.rs::tests::project_scan_limits_stop_hostile_trees` |
| SEC-08 | Medium | `fiveed-ui/wrap.rs`, `editing.rs` | A single huge line (e.g. 100 MB without a newline) with wrapping built an unbounded row list (memory/time blowup) and long-row scans repeated each frame. | Cap wrap rows per line at 8192, bound locate/position/indent scans (64 KiB), cap column scans (64 KiB + 1 col/byte approximation), and wrap runs of blank bytes at the width limit. Ordinary lines are exact. | `fiveed-ui/src/tests/fuzz.rs::giant_single_line_wrap_is_capped_and_bounded`, `wrapping_and_cursor_motion_on_pathological_lines` |
| SEC-09 | Medium | `fiveed-git`, `fiveed-ui` (start, open, navigation) | File names, commit subjects, refs, paths and lister entries could contain ESC/C0/C1 controls and reach UI labels/status; very long subjects/names could inflate display work. | Sanitize control characters (tabs/newlines keep visible escapes in git labels) and bound display lengths; keep raw names for opening. | `fiveed-git/src/lib.rs::tests::hostile_paths_and_subjects_have_controls_removed`, `fiveed-ui/src/open.rs::tests::lister_labels_sanitize_control_characters_but_keep_the_real_name`, `fiveed-ui/src/tests/fuzz.rs::untrusted_labels_drop_control_characters` |
| SEC-10 | Medium | `fiveed-ui/start.rs` | Start screen ran `git log` with `Command::output()` and no output cap or `--no-show-signature`; a hostile commit subject could buffer huge output (and trigger signature checks). | Spawn with piped stdout, read at most 1 MiB and kill on overflow, ignore stderr; add `--no-show-signature`. | `fiveed-ui/src/tests/start.rs::collect_commits_reads_a_real_repository_when_git_is_available` (extended with 2 MiB subject) |
| SEC-11 | Low | `fiveed-render/lib.rs` | Glyph upload checked pixel mode and pitch but not that the FreeType bitmap buffer actually held `w*h` bytes; `add_face` did not clamp size; surface target could be arbitrarily large from extreme window sizes. | Add `glyph_fits` bounds check (`w*h` buffer length), clamp `add_face` to 6..128, cap render surface to 16384 and window sizes in `fiveed-app`. | `fiveed-render/src/lib.rs::tests::glyph_upload_bounds_checks_pixels_pitch_mode_and_length`, `surface_dimensions_are_clamped` |
| SEC-12 | Low | `fiveed-ui/menus.rs` | `matched_runs` mapped byte indices between a string and its lowercase form and could slice on non-boundaries after Unicode case folding. | Guard boundaries/lengths and use the lowered needle length; mismatch falls back to unhighlighted text. | `fiveed-ui/src/menus.rs::tests::matched_runs_handles_unicode_case_folding_without_panicking` |
| SEC-13 | Low | `fiveed-platform/lib.rs` | `CString::new(name).unwrap()` in the GL loader closure could panic on a NUL-containing symbol name. | Treat a failed conversion as a null symbol pointer. | (covered by inspection; loader names are static, no input-driven test) |

## Verified existing protections (no change needed)

- Config parser: depth limit 64, unterminated strings/constructs return
  errors, reference and palette cycles terminate (bounded walks). Covered by
  `fiveed-config/tests/fuzz.rs` and `crates/fiveed-config/tests/compat.rs`.
- Git command safety: every ref/branch/tag/stash name passes `clean_ref`
  (rejects empty, leading `-`, NUL) and sits after `--`/`--end-of-options`
  where supported; paths follow `--`; commit hashes are validated hexadecimal;
  commit messages go through stdin (`commit -F -`); history editing uses
  `GIT_SEQUENCE_EDITOR`/`GIT_EDITOR` shell text that expands values inside
  double quotes (`"$FIVEED_GIT_TODO"`, `"$FIVEED_GIT_MESSAGE"`), never parsed
  by the shell; `GIT_EDITOR=true`, `GIT_PAGER=cat`, `GIT_TERMINAL_PROMPT=0`,
  `--no-ext-diff`, `--no-textconv` and `core.fsmonitor=false` are forced.
  `flatpak-spawn --env=NAME=VALUE` keeps each variable in one argument.
  Existing tests: `fiveed-git/tests/refs.rs::names_that_look_like_options_are_refused`,
  `history.rs::edit_stops_and_reword_keeps_shell_text_literal`,
  `history.rs::stale_snapshots_and_option_names_are_refused`, plus new
  `invalid_refs_are_refused`.
- Project/build safety: ownership/permission/symlink checks for `project.5ed`,
  `build.sh` and `Makefile`; commands require explicit approval and refuse if
  the project file changed; jobs run in their own process group with bounded
  poll output and stop/kill escalation; flatpak argv uses `--`.
- Terminal PTY spawn uses `setsid --ctty -- <program>` after `flatpak-spawn`
  `--`, so program/args starting with `-` are not parsed as options; input
  queues and scrollback are bounded; replies are capped at 1024 bytes.
- Files: `Document` refuses special files, handles symlinks without
  destructive follow, atomic saves, permissions/ACL preservation, external
  change detection, and rejects huge sparse reserves via `try_reserve`.
- Other unsafe review notes: `fiveed-render` and `fiveed-platform` keep GL
  objects owned by the renderer/display whose drop order is documented;
  shader source NUL check; post-pass fullscreen triangle uses an empty VAO to
  avoid out-of-bounds vertex fetch; selection/clipboard reads are time- and
  size-bounded.

## Round 2 (adversarial second pass)

Branch: `sec2/swarm` (worktree `/home/samh/Work/5ed-wt-sec2`).

### Wave-1 verification

- SEC-01 (emulator grid clamp): verified in both `Emulator::new` and
  `Screen::resize`; `extreme_resize_is_clamped` passes.
- SEC-02..06 (CSI `I`/`Z` and REP caps, UTF-8 validation, OSC title
  filtering, mouse saturating arithmetic): reviewed and current fuzz tests
  pass. No bypass found.
- SEC-07 (project scan limits): **bypassed** — the file/entry budget was
  recreated for every `load_paths` entry, so a project with many paths could
  multiply the bound. Fixed in SEC-21.
- SEC-08 (wrap caps): verified; giant-line wrap and cursor pathology tests
  pass, and reflow/selection review found no new panic (see SEC-17 for
  unrelated terminal query panics).
- SEC-09 (label sanitization): **incomplete** — git/start/open labels were
  covered, but other display paths (build output, git preview/log, listers,
  keycaps, buffers, themes, agents, IME) still allowed controls. Fixed in
  SEC-22 and SEC-26.
- SEC-10 (bounded start-screen git log): output cap worked, but the reader
  blocked on a child/grandchild that never closed stdout and had no timeout
  or kill on read error. Fixed in SEC-23.
- SEC-11..13 (render clamps, Unicode case-fold, GL loader NUL): verified by
  review and existing tests.
- Wave-1's git hardening enforced `--no-show-signature` only on some
  commands; repository-configured signature checks were still reachable
  (SEC-14).

### New findings

| ID | Severity | Component | Input / impact | Fix | Regression test |
| --- | --- | --- | --- | --- | --- |
| SEC-14 | High | `fiveed-git/process.rs`, `history.rs`, `lib.rs` | A hostile repository's `.git/config` can set `log.showSignature=true` and `gpg.program=<command>`. `git reflog` (run on every refresh) and `git stash show` did not disable signature display, so merely opening the git panel ran the repository-configured helper. | Pass `-c log.showSignature=false` to every git invocation in the runner; add `--no-show-signature` to both `reflog` calls and `stash show`. | `fiveed-git/tests/refs.rs::previews_do_not_run_signature_checks_from_repository_config` (fake `gpg.program` marker must never be created). |
| SEC-15 | Medium | `fiveed-git/refs.rs` | `PushNew` passed the branch name directly as a push refspec; `+name` is a valid git branch name and is parsed by git as a force-push prefix, so pushing `+main` force-pushed local `main` to remote `main` instead of the selected branch. | Validate with `clean_ref`, then prefix the source as `refs/heads/<branch>`. | `fiveed-git/tests/refs.rs::push_new_branch_with_leading_plus_is_not_a_force_refspec` |
| SEC-16 | Low | `fiveed-git/lib.rs` | `Action::Revert` validated its commit argument with `clean_ref` instead of the strict hexadecimal commit validator, accepting arbitrary ref names where a commit id is expected. | Use `history::hash` (hex only). | Extended `fiveed-git/tests/refs.rs::names_that_look_like_options_are_refused` (`Revert("HEAD")` refused). |
| SEC-17 | Medium | `fiveed-terminal/emulator.rs`, `cell.rs` | Extreme line ids passed to `Emulator::select_text` looped over the whole `i64` range (CPU hang); `view_line` overflowed `usize` or panicked on `rows == 0`; `word_range(&[], ...)` indexed an empty slice. | Clamp selection iteration to existing line ids; saturating arithmetic and row clamp in `view_line`; return `(0, 0)` for an empty slice. | `fiveed-terminal/tests/fuzz.rs::extremal_view_and_selection_queries_stay_bounded` |
| SEC-18 | Medium | `fiveed-terminal/watch.rs` | A directory with very many new files pushed every path into an unbounded pending queue (memory growth / watch thread work), and silently lost entries once drained. | Cap queued files at `MAX_PENDING = 1024`; set `truncated` when the cap is exceeded; expose it. | `fiveed-terminal/src/watch.rs::tests::a_directory_with_too_many_files_is_bounded_and_reported` |
| SEC-19 | Medium | `fiveed-config/lib.rs` | `Paths::load` used unbounded `read_to_string`; an oversized config/bindings file caused unbounded allocation. | Read through `File::take(4 MiB + 1)` and return a clean "too large" error. | `fiveed-config/tests/fuzz.rs::paths_load_refuses_oversized_config_files` |
| SEC-20 | Medium | `fiveed-project/lib.rs` | `Project::load` read unbounded; `reprint` and `command` re-read `project.5ed` without a bound, so a file grown after loading could allocate without limit during a re-check. | Shared `read_source` helper with a 4 MiB `take`-bounded read; used by load, reprint and command verification. | `fiveed-project/src/lib.rs::tests::oversized_project_file_is_refused_before_reading_it_all`, `project_recheck_and_command_refuse_a_file_grown_after_load` |
| SEC-21 | Medium | `fiveed-project/lib.rs` | Wave-1 SEC-07 scan limits were recreated for each `load_paths` entry, allowing a hostile project with many paths to exceed the documented 100k-file / 1M-entry bound. | Make the remaining budget a single `&mut` pair shared across every load path. | Extended `fiveed-project/src/lib.rs::tests::project_scan_limits_stop_hostile_trees` |
| SEC-22 | Medium | `fiveed-ui` (build, git, menus, buffers, files, deck, agents, chrome, editor, open) | Remaining UI display paths did not sanitize controls: compiler/diagnostic output in the build panel, git diff preview lines and result logs, git header/service prompts, lister query/rows/badges/details, buffer lister paths, new/renamed file labels, branch/follow/theme/agent names, keycaps from user bindings, and message log. | Add `clean_multiline`/`clean_lines`/`display_line`/`preview_line`; sanitize and length-bound at creation or draw boundaries; keep raw strings for git/file operations. | Extended `fiveed-ui/src/tests/fuzz.rs::untrusted_labels_drop_control_characters`; new `fiveed-ui/src/tests/files.rs::hostile_file_names_are_sanitized_in_labels_and_buffer_lister` |
| SEC-23 | Medium | `fiveed-ui/start.rs` | Start-screen `bounded_log` had no timeout and ignored reader errors (a hostile repo whose git log blocks, e.g. via a config include of a FIFO, hung the event loop); `recent-projects.txt` was read and parsed without byte/line/path caps and quadratic dedupe. | Read git output on a reader thread with a 3 s timeout and kill on timeout; cap state file at 1 MiB, 512 lines, 4096-byte paths. | `fiveed-ui/src/tests/start.rs::start_log_helper_honours_the_timeout_and_byte_limit`; extended `recents_file_round_trip_dedupe_and_cap` |
| SEC-24 | Low | `fiveed-ui/open.rs`, `files.rs` | Directory listing and "open all code" walked unbounded entries/files (a huge flat or recursive tree caused long UI stalls and large allocations). | Cap one listing at 50,000 entries; cap code scan at 100,000 entries and 10,000 files with a clean error. | `fiveed-ui/src/open.rs::tests::directory_listing_is_bounded`; `fiveed-ui/src/tests/files.rs::code_scan_is_bounded_by_entries_and_files` |
| SEC-25 | Medium | `fiveed-ui/themes.rs`, `palette.rs` | Hostile theme files allowed near-4 MiB assignment tables (O(n) lookup repeated per colour per frame), huge `defcolor_*_cycle` lists (per-frame allocation/lookup), and unbounded `.5ed` files in a hot directory; theme read checked metadata then used unbounded `read_to_string`. | Limit themes to 4,096 settings, 512 theme files per folder, 1,024 cycle slots; read theme files with a bounded `take`. | `fiveed-ui/src/themes.rs::tests::theme_limits_refuse_hostile_files`; `fiveed-ui/src/palette.rs::tests::giant_colour_cycles_are_capped` |
| SEC-26 | Low | `fiveed-app/main.rs` | `WindowEvent::Ime(Ime::Commit)` bypassed the keyboard text filter and could insert control characters into a buffer. | Strip control characters from IME commit text before input; ignore an all-control commit. | `fiveed-app/src/main.rs::tests::ime_text_drops_control_characters` |

Round 2 added 13 test functions and extended five existing ones (scan budget,
oversized project, recents, label sanitization, invalid refs). All tests are
deterministic and offline.

### Round 2 residual risks / not checked

- Git still honours untrusted repository hooks (`core.hooksPath`), remote
  helpers (`core.sshCommand`, `remote.*.uploadpack`), and submodule config
  for explicit write/fetch/push actions, as in Round 1; those are standard
  git features but mean repositories must still be trusted before running
  those actions.
- Build scripts/Makefiles are checked for ownership/mode/content before
  approval/spawn, but the path is checked then reopened by the shell/make
  (TOCTOU); a same-user process racing the file can still swap it. Build
  commands remain an explicit user feature requiring approval.
- Dependency advisories, kernel/FreeType/GL driver behaviour, Wayland
  clipboard provider bugs and terminal emulator compatibility against real
  applications were not re-checked (same offline/headless constraints as
  Round 1).
- Invalid UTF-8 filenames are displayed lossily (U+FFFD) in the open
  lister; opening a crafted invalid-name entry can therefore address a
  same-displayed valid-UTF-8 name if both exist in the same directory
  (no privilege boundary, noted as residual correctness risk).
- The start-screen recents file remains user-writable state; caps bound the
  work but a hostile local writer could still point recent entries at
  arbitrary readable directories for the user to open (the user must select
  and confirm opening).

## Residual risks and unchecked areas

- **Dependency advisories**: `cargo-audit`/`cargo-deny` are not installed and
  no advisory database/network is available. `Cargo.lock` (186 packages) was
  inspected manually: duplicates are mostly platform/transitive splits
  (`bitflags 1/2`, `rustix 0.38/1.1`, `syn 2/3`, `thiserror 1/2`,
  `windows-sys 0.52/0.59/0.61/0.101`, `objc2 0.5/0.6`, `linux-raw-sys
  0.4/0.12`, `redox_syscall 0.4/0.9`, `jni-sys 0.3/0.4`, `windows-link
  0.2/0.101`). All sources are crates.io; `deny.toml` restricts licenses and
  sources, but license compliance was not mechanically re-verified.
- **C libraries**: FreeType (`freetype-sys 0.23`) parses font files (including
  fonts named by `config.5ed`). Malicious font files are outside the Rust
  memory-safety guarantees; no font fuzzing/harness was available.
- **Git configuration in untrusted repositories**: git hooks
  (`.git/hooks`/`core.hooksPath`), `core.sshCommand` and remote helpers are
  honoured by git on writes/fetch/push because disabling them would break
  standard repository behaviour. Users should not run build/commit/fetch
  actions in repositories they do not trust (the editor already disables
  pager/ext-diff/textconv/fsmonitor/editor prompts and validates names/paths).
- **Wayland compositor and GL driver**: treated as trusted environment.
  Extreme compositor sizes are clamped (16384), but driver-level texture
  limits/behaviour and clipboard provider bugs remain external.
- **Pathological huge lines**: beyond the caps (8192 wrapped rows, 64 KiB
  row/column scans, 100k project files / 1M entries, 1 MiB start-screen git
  output) display/column positions are approximated or truncated rather than
  exact; memory and time stay bounded.
- **Known-flaky tests**: `fiveed-core/tests/safety.rs` reload test and the
  `fiveed-terminal` watch test may need standalone reruns (unchanged).
- Not fuzzed with coverage-guided tooling or external sanitizers (none
  available offline); tests use fixed-seed deterministic fuzzers.

## Tests added

29 new test functions (plus hostile-case assertions added to the existing
start-screen git test), all deterministic and offline:

- `fiveed-config/tests/fuzz.rs`: 3 (seeded config text, extreme nesting/
  numbers/quotes, reference and palette cycles).
- `fiveed-project/tests/fuzz.rs`: 3 (seeded project files, load-path scan,
  diagnostic line parser).
- `fiveed-project/src/lib.rs`: 1 (scan file/entry limits).
- `fiveed-syntax/tests/fuzz.rs`: 3 (seeded random sources, pathological
  sources, unterminated/giant tokens).
- `fiveed-core/tests/fuzz.rs`: 2 (seeded edit/undo/redo/reload/find model,
  pathological buffers).
- `fiveed-terminal/tests/fuzz.rs`: 6 (seeded random escape streams and
  resizes, huge CSI params, overlong UTF-8 controls, OSC title/52/8, extreme
  resize, mouse coordinate overflow).
- `fiveed-git/src/lib.rs`: 2 (`clean_ref` refusal, control-char labels and
  label length cap).
- `fiveed-ui/src/tests/fuzz.rs`: 5 (wrap/motion pathologies, giant-line wrap
  cap, hostile indentation, binary search/replace, control-char display and
  start-log sanitization).
- `fiveed-ui/src/open.rs`: 1 (lister label sanitization keeps raw name).
- `fiveed-ui/src/menus.rs`: 1 (Unicode case-fold `matched_runs`).
- `fiveed-render/src/lib.rs`: 2 (glyph bounds checks, surface clamp).
- `fiveed-ui/src/tests/start.rs`: existing real-repo test extended with a
  2 MiB commit subject asserting the bounded git log path.

## Round 3 (post-hardening audit fixes)

Branch: `audit/fixes` (integration PR).

This pass reviewed the hardened tree for residual and newly reachable issues and
fixed them in parallel workstreams:

- **Git filter execution on reads:** read-only Git invocations now enumerate
  repository-local/worktree `filter.*` drivers and neutralize them via
  `GIT_CONFIG_*` overrides, preventing `.gitattributes` + `.git/config` filter
  commands from running on `git status`/`git diff`/previews. Explicit write
  actions keep repository filters (documented residual).
- **Project and code auto-open bounds:** project loading and "open all code"
  now enforce file-count, aggregate-byte and per-file size limits, skip
  unreadable/oversized files and report them.
- **Config/project CPU DoS:** `Config::parse` builds an O(1) lookup index, caps
  assignments (65,536) and reference hops (64); project glob matching is linear
  with pattern count/length caps and patterns are pre-resolved; symlink trust
  checks canonicalize and validate the real target's parent folder.
- **Terminal amplification:** parser/screen work is budgeted; `ESC c`,
  scroll/erase and REP operations are bounded and reuse buffers; `DirWatch`
  enforces directory/pending/scan budgets; poll and reflow allocations reduced.
- **Syntax index bounds:** compact `Nest`, token/nest/symbol/name budgets,
  fallible growth and partial indices for pathological input.
- **UI safety:** Command Deck build panel and chrome/title/start labels are
  sanitized and bounded; theme/recents reads use `O_NONBLOCK|O_NOFOLLOW` and
  reject non-regular files; clipboard selections filter controls; query/prompt
  fields are capped (command/replace query inputs added in round 4); reload
  boundary motion no longer loops on a UTF-8 continuation byte; giant-line
  editing scans/copies are capped.
- **Renderer:** glyph placement rejects unplaceable glyphs instead of
  recursing; missing glyphs advance and are cached; uniform locations cached.
- **CI:** joined `flatpak-builder` action pinned to its commit SHA.

Deferred: wiring the new core background-save API (`prepare_save` /
`save_disk` / `apply_save`) into UI commands; full incremental lexer
checkpoint/resume (only the worker mirror tail-splice cost was reduced); UI
coverage of theme/recents FIFO behavior beyond the module tests.

## Round 4 (post-audit follow-up)

- **Query and replacement input caps:** command-lister and replacement prompt
  fields now share the 8192-byte query cap (typed text and clipboard paste),
  closing the gap left by Round 3's open/git prompt caps.
- **Cache keys without pointer addresses:** theme-lister epochs use a
  monotonic revision bumped whenever entries or the active theme change;
  jump-marker caches key on the target file id, document id and revision
  instead of a stack/vector buffer address.
- **Screenshot script scratch dirs:** `compare-screens.sh` and
  `docs-screenshots.sh` reject symlinks, relative or critical paths, paths
  containing the repo/home, and existing custom work dirs that lack their
  own marker file before running `rm -rf`.
- **Removed vendored skill pack:** `.claude/skills/` (72 files of design
  Agent Skills) was deleted and stale references in `docs/design/` updated.
