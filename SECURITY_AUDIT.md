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
