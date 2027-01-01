> **Historical record (point-in-time).** This audit was written before the TUI pivot removed the graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`); references to them describe the former tree. See [README](../../README.md) and [docs](../README.md) for the current tree.

# Code Quality Audit — 5ed Rust Workspace

**Date:** 2026-12-24
**Scope:** `/home/samh/Work/5ed` (Rust crates, build/CI scripts, current user docs)
**Out of scope / not duplicated:** security and unsafe-code hardening already covered by
`SECURITY_AUDIT.md`, `HARDENING_PLAN.md`, and `RUST_INTEGRITY_AUDIT.md`. This audit focuses on
maintainability, error handling, module/state design, docs/tooling drift, and test gaps.

## Verification snapshot

All repository gates pass in the audited tree:

| Gate | Result |
| --- | --- |
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked` | PASS (362 tests; 2 ignored heavy tests) |
| `scripts/check-docs.sh "$PWD"` | PASS |
| `scripts/count-rust-lines.sh` | 29,605 product lines |
| `git status` | clean (apart from an unrelated untracked `MOBILE.md`) |

The codebase has a strong baseline: a large fuzz-test suite, headless Sway smoke tests that
exercise real EGL rendering, project builds, Git, agents/PTYs, themes, wrapping and input
(`scripts/smoke-rust.sh`), and a strict clippy/fmt CI job. The findings below are therefore mostly
about drift, latent panic/resource traps, and architecture that will make future changes harder,
not about a broken build.

---

## High

### H1. `FEATURES.md` is an obsolete C++ build guide and contradicts the current tree

**Evidence**
- `FEATURES.md:7,15` — entry point is documented as `./build/5ed`.
- `FEATURES.md:13` — install/configure instructions require `g++`, `-DCMAKE_CXX_COMPILER=g++`,
  and `-DFIVEED_EDITOR=cpp`.
- `FEATURES.md:21,39-47` — references scripts that do not exist in this tree (`smoke-gui.sh`,
  `smoke-wayland.sh`, `check-opengl.sh`, `check-release-link.sh`, `test-check-opengl.sh`,
  `smoke-wayland-input.sh`) and C++ source/tests under `src/platform/...`.
- `README.md:45` and `docs/README.md` describe the current Rust 2.0 application; the actual
  binary is `5ed-rs` (`crates/fiveed-app/Cargo.toml:17-19`), built with Cargo/CMake.
- `scripts/check-docs.sh:75,94` only validates a fixed list of `docs/` pages plus links in
  `README.md`; it does not check `FEATURES.md`, so this file can rot indefinitely.

**Problem**
A contributor or packager following `FEATURES.md` gets a build invocation that cannot work. It
also creates conflicting instructions for the project and documents removed C++ ownership paths.
This is real user/contributor-facing documentation breakage, not a style preference.

**Recommendation**
Rewrite `FEATURES.md` as a short, current feature overview (or delete it and point to README/docs,
in which case remove it from the repository rather than leaving stale instructions). At minimum,
replace the build section with the Cargo/CMake instructions from `docs/getting-started.md`, and
add a docs check for active root-level Markdown files or explicitly mark legacy design records as
archived.

---

## Medium

### M1. `scripts/bench.sh` is broken after the C++ source removal and is not covered by CI

**Evidence**
- `scripts/bench.sh:29` requires an executable named `$BUILD/5ed`, but the Rust binary is
  `5ed-rs` (`crates/fiveed-app/Cargo.toml:17-19`).
- `scripts/bench.sh:213` fails unless `src/custom/5ed_helper.cpp` exists; that file is gone.
- `scripts/bench.sh:215,339` build/use the benchmark corpus by scanning `src` for `*.cpp`/`*.h`;
  `find src -name '*.cpp'` now returns nothing, so the "200,000-line" corpus and source-reload
  scenario cannot be produced.
- `.github/workflows/rust.yml:23-25` runs only `tests/test_bench.py` (parser/validator unit test),
  not the actual `scripts/bench.sh` harness, so CI cannot catch this.

**Problem**
The benchmark harness fails immediately on a fresh tree ("missing benchmark corpus") and, before
that, looks for the wrong binary name. Performance comparisons are therefore either silently
abandoned or run against stale manual artifacts.

**Recommendation**
Either:
1. Update the script to run `5ed-rs` and build a deterministic corpus from the Rust sources
   (`crates/**/*.rs`) with a checked-in generator/fixture; or
2. Retire `scripts/bench.sh` and its stale documentation if benchmarks are no longer maintained.

If retained, add a fast `--dry-run`/corpus-check test for the harness to `rust.yml` so the path and
corpus assumptions are validated in CI.

### M2. EGL startup panics on a machine with no matching EGL config instead of returning an error

**Evidence**
- `crates/fiveed-platform/src/lib.rs:76-84`:
  ```rust
  .build(events, ConfigTemplateBuilder::new(), |configs| {
      configs
          .min_by_key(|c| c.num_samples())
          .expect("no EGL configs")
  })?;
  ```
- `Display::open` returns `Result<(Self, glow::Context), Box<dyn Error>>` and already propagates
  other setup errors with `?`.

**Problem**
A normal environment failure (unsupported headless/software renderer, no suitable EGL config)
crashes the process with a panic rather than reaching the application's error path.
This is precisely the kind of fallback failure a `Result`-returning constructor should report
gracefully.

**Recommendation**
Replace the `expect` with `ok_or("no EGL configs")` (or a typed error), and add a test around the
selection helper if the EGL builder callback is made testable. Keep panics only for true internal
invariants, not external environment capability.

### M3. Background syntax worker can leak closed-buffer mirrors and the `dead` set grows without bound

**Evidence**
- `crates/fiveed-syntax/src/index.rs:336` — worker job queue is a bounded
  `sync_channel::<Work>(2)`.
- `crates/fiveed-syntax/src/index.rs:424-426`:
  ```rust
  pub fn forget(&self, key: u64) {
      self.dead.lock().unwrap().insert(key);
      let _ = self.queue.try_send(Work::Forget(key));
  }
  ```
- `crates/fiveed-syntax/src/index.rs:350-358` — the worker only removes a buffer mirror when it
  processes `Work::Forget` or when a later `Work::Job` for a dead key arrives.
- `crates/fiveed-ui/src/buffers.rs:105` calls `worker.forget(id.0)` when closing a buffer.
- `crates/fiveed-syntax/src/index.rs:358` checks `dead`, but keys are never removed from `dead`.

**Problem**
If a buffer is closed while two indexing jobs are queued, `try_send(Work::Forget)` fails and the
forget request is dropped. Because the buffer is closed, no later job for that key is submitted,
so its mirrored bytes remain in the worker's `mirrors: HashMap<u64, Vec<u8>>` for the lifetime of
the process. Separately, `dead` accumulates one entry per closed buffer forever. The leakage is
bounded by closed code buffers during a session, but it is a real lifecycle hole for a long-running
editor and easy to hit while closing large files during active indexing.

**Recommendation**
Make buffer dismissal reliable:
- Track pending forgets in `Worker` (or use a dedicated reliable control channel / retry on each
  `submit`/poll) instead of discarding a full-queue `Forget`.
- Have the worker remove the key from `dead` once `Forget` has processed the mirror (keys are
  documented as never reused, so this bounds the set).
- Add a worker test that fills the queue, closes keys, drains, and asserts mirrors/dead entries
  are released (can assert via an observable shrink/counter or test-only introspection).

### M4. Error handling relies on stringly typed errors and compares rendered error text

**Evidence**
- `crates/fiveed-git/src/process.rs:51` defines `pub(crate) const CANCELLED: &str = "Cancelled";`
  and the cancellation path returns an `io::Error` whose message is that string.
- `crates/fiveed-ui/src/git.rs:489-494` branches on `if e == "Cancelled"` after converting the
  error to a `String`:
  ```rust
  let e = e.to_string();
  ...
  self.log = if e == "Cancelled" { ... } else { format!("git failed: {e}") };
  ```
- `crates/fiveed-config/src/lib.rs:58` (`Config::parse`) and `load` at line 425 return
  `Result<_, String>`; `crates/fiveed-render/src/lib.rs:154,262,286,302` return
  `Result<_, String>`; `fiveed-git`/`fiveed-project` mainly use `io::Result`; the app uses
  `Box<dyn Error>` (`crates/fiveed-app/src/main.rs:28`). No structured error crate is used
  (`grep` finds no `thiserror`/`anyhow`).

**Problem**
Cancellation is a control-flow outcome, not text. Any change to the message (localization,
context wrapping, adding a command name prefix) silently breaks the branch and turns a user
cancellation into a "git failed" error. More generally, callers cannot match variant-specific
failures (cancelled, timeout, output too large, permission denied, parse error) without parsing
human-readable strings, and `Box<dyn Error>` in main erases context at the CLI boundary.

**Recommendation**
Introduce a small typed error type per crate where callers need to distinguish causes (for
example `GitError::{Cancelled, Timeout, OutputLimit, Io(io::Error), ...}`), or at minimum a
`GitCommandError` enum wrapping `io::Error` for the process runner. Keep `io::Result` where only
I/O errors occur, but never branch on `Display` output. In `fiveed-config`, a parse error type
with position/source context would let the UI present diagnostics without string matching.

### M5. State-dependent `unwrap`/`expect` sites turn invariant regressions into runtime panics

**Evidence (representative production sites, verified outside test modules)**
- Pane/pointer layout: `crates/fiveed-ui/src/draw/panes.rs:44` (`pane.rect.unwrap()`),
  `crates/fiveed-ui/src/pointer.rs:41` (`pane.rect.unwrap()`).
- Menu cache: `crates/fiveed-ui/src/menus.rs:537`
  (`c.as_ref().expect("menu cache populated")`).
- Git UI flow: `crates/fiveed-ui/src/git.rs:544` (`prompt.take().unwrap()`), `:561`
  (`submit().unwrap()`), `:620` (`stage.as_mut().unwrap()`); `git/commits.rs:232`
  (`history.drill.as_mut().unwrap()`).
- Build UI: `crates/fiveed-ui/src/build.rs:244` (`project.as_ref().unwrap()`), `:351,377`
  (`build.output.unwrap()`).
- Agent panes: `crates/fiveed-ui/src/agents.rs:350,359,567` (`session_mut(...).unwrap()` /
  `session(...).unwrap()`).
- Editor mutation helpers: `crates/fiveed-ui/src/editing.rs:52,171,192,254`,
  `code.rs:69,158`, `replace.rs:63`, `follow.rs:78` (`expect(...)` on computed ranges/lines).
- Syntax parser: `crates/fiveed-syntax/src/index.rs:171`
  (`nests[enclosing.unwrap()]`).
- Project/process/syntax boundaries: `crates/fiveed-project/src/jobs.rs:32,207`,
  `crates/fiveed-project/src/lib.rs:279`, `crates/fiveed-git/src/process.rs:312-313`,
  `crates/fiveed-render/src/lib.rs:235` (`self.post.take().unwrap()` in a guarded `if let`
  branch, safe today).

These are guarded by invariants built elsewhere (`Layout::arrange` populates pane rectangles,
`build.output` is set when a build starts, `Files` indexes only valid ids, the parser's `pending`
stack is paired with `nests`). The fuzz/smoke suites pass, so this is not a claim that current
inputs crash the editor. The issue is that the failure mode of a future invariant slip is an
abort in the event/render path rather than a recoverable no-op or error, and several are in code
that handles untrusted or externally changing state (project files, Git prompts, agent sessions).

**Recommendation**
- Convert state-dependent lookups to graceful returns where the surrounding function already
  returns `Result`/`Option`: EGL/display already covered; `build.rs` project/output, `git.rs`
  prompt/stage, `agents.rs` session lookups, and `files.rs:50,70` (`expect("valid file id")`)
  should return `Err`/`None` or a diagnostic message.
- For tight inner-loop invariants (pane rects, parser nests, editor range helpers), add
  `debug_assert!` plus a safe fallback (e.g. skip paint for an unarranged pane; clamp/return
  `None` for an invalid range) so release builds cannot panic.
- Add one unit test per invariant that currently relies on `unwrap` where practical; especially
  guard `menus::cached_menu`, `Layout` before first arrange, and empty/malformed parser input.
- Do not simply replace every `unwrap` mechanically; a `panic!` for a true programmer bug is
  acceptable if documented, but it must not be the only handling for user/config-derived state.

### M6. `fiveed-ui` is a tightly coupled god-object with very large mixed-purpose modules

**Evidence**
- `crates/fiveed-ui/src/editor.rs:52-68` defines `ViewContext`, and `:70-112` defines `Editor`
  with dozens of `pub(super)` fields embedding nearly every subsystem (`git`, `agents`, `build`,
  `files`, `themes`, `start`, `clipboard`, `cursors`, `wrap`, `query`, `worker`, `reader`,
  `reload_scan`, etc.).
- `grep -rn 'impl Editor' crates/fiveed-ui/src` finds **37** `impl Editor` blocks spread across
  modules. Most mutation modules reach `pub(super)` fields directly rather than calling narrow
  state methods.
- `fiveed-ui` product lines: **17,389 / 29,605 = 58.7%** of the workspace product code, up from
  the 15,950 baseline recorded in `HARDENING_PLAN.md:23`.
- Largest UI files (including tests):
  - `crates/fiveed-ui/src/menus.rs` — 1,523 lines (production logic through ~1,439 plus tests):
    menu cache, key matching/wrapping, deck geometry, query bars, deck/plain listers, theme
    preview and theme swatches all in one module.
  - `crates/fiveed-ui/src/git/draw.rs` — 1,106 lines.
  - `crates/fiveed-ui/src/start.rs` — 998 lines: recents file persistence/symlink handling,
    Git log subprocess polling, start-screen state and rendering/tests in one module.
  - `crates/fiveed-ui/src/git.rs` — 997 lines: panel state, task polling, prompt/stage handling,
    key dispatch and tests.
  - `crates/fiveed-ui/src/wrap.rs` — 927; `deck.rs` — 799; `files.rs` — 731; `build.rs` — 709.

**Problem**
The `Editor` struct is the single coordination point for almost every feature. Because fields are
`pub(super)`, module boundaries do not enforce ownership or invariants (e.g. `build.output` and
Git prompt/stage state are validated separately from the code that mutates them), and adding a
feature tends to add another field plus another `impl Editor` block. Large files mixing state,
protocol/IO, layout, drawing, and tests make review, navigation, and isolated testing harder.
This is architectural debt rather than a bug; it is included because the growth is measurable and
the file sizes cross the 700-line boundary flagged in the task.

**Recommendation**
Incremental split, not a rewrite:
1. Separate pure state/reducer logic from drawing for the largest modules: e.g.
   `menus/{cache, matching, listers, draw, preview}.rs`, `git/{state, task, input, draw}.rs`,
   `start/{recents, commits, state, draw}.rs`.
2. Move subsystem state behind small methods/types (`BuildState`, `GitPanelState`,
   `MenuCache`, `PaneLayout`) so `Editor` orchestrates rather than exposes every field as
   `pub(super)`; make fields private where no cross-module mutation is required.
3. Set a review guideline (e.g. new modules target <=600-700 lines, tests in separate sibling
   files) and track `scripts/count-rust-lines.sh` in CI or a periodic report.
4. Prefer targeted extraction of `start.rs` commit polling and `menus.rs` drawing first; both
   have clear I/O vs rendering seams.

### M7. Test coverage is weakest exactly where failure modes are least visible (render, platform, app/CLI, error paths)

**Evidence**
- Per-crate `#[test]` counts: `fiveed-ui` 194, `fiveed-git` 39, `fiveed-terminal` 35,
  `fiveed-core` 34, `fiveed-project` 24, `fiveed-syntax` 15, `fiveed-config` 9, `fiveed-app` 5,
  `fiveed-platform` 4, `fiveed-render` 3.
- `fiveed-render` tests (`crates/fiveed-render/src/lib.rs:786-828`) cover only pure helpers
  (`glyph_fits`, `clamp_surface`, `place_glyph`); there are no tests for `Renderer::new`,
  `set_scale`/`add_face` error handling, frame `begin`, shader/custom-program fallback, or
  `Drop` cleanup ordering.
- `fiveed-platform` has 4 tests, all selection-clipboard tests (`selection.rs:280-333`); no tests
  for `Display::open` config selection or failure paths (see M2).
- `fiveed-app` has 5 tests total (`bench.rs`, `decorations.rs`, one in `main.rs:707`); CLI
  argument parsing is inline in `run()` (`main.rs:552-598`) and not unit-tested. The parser
  accepts unknown `-` flags by breaking out of arg parsing (`main.rs:597`) and silently ignores
  missing values for `-L`, `-h`, `-d`, `-D`, `-p` (`main.rs:591-596`), which is hard to notice
  without tests.
- The two heavy session tests are ignored by default in CI:
  `crates/fiveed-core/tests/session.rs:247` and `crates/fiveed-ui/src/tests/session.rs:166`.
- CI has no coverage measurement (`rust.yml` runs fmt/clippy/test/smoke, but no coverage job or
  scheduled ignored-test run).

**Problem**
The headless smoke script is unusually good for integration coverage, but it exercises happy
paths. The lowest-tested crates are the ones with GL/EGL lifecycle and CLI/environment error
paths; regressions there show up as startup crashes or silent flag ignore. Heavy session tests
that may catch long-lived state bugs never run on ordinary pushes.

**Recommendation**
- Extract CLI parsing from `run()` into a pure `parse_args` function returning a result/usage, and
  test `--version`, missing values, unknown flags, `-w/-h` bounds, and file arguments.
- Add renderer tests that do not require a live display where possible (font metric/error
  mapping, shader source/log handling, state transitions), and a small test mode/abstraction for
  GL object lifecycle if practical; otherwise document that smoke tests are the only gate and add
  assertion-capable renderer diagnostics to smoke.
- Run ignored heavy tests on a nightly or scheduled workflow (`cargo test --workspace -- --ignored`
  or targeted ignored tests) rather than leaving them permanently unrun.
- Consider a coverage report job (informational at first) so regressions in low-coverage crates
  are visible; no need to gate on a percentage immediately.

### M8. Quality metrics and documentation drift are not tracked; plan targets are well out of date

**Evidence**
- `HARDENING_PLAN.md:23-25` records a baseline of **26,215** product lines and a target of
  **20,972** lines or fewer; `:135-140` records a later final **26,991** product lines and notes
  the tree was already 6,019 lines above target.
- Current `scripts/count-rust-lines.sh` output: **29,605** product lines
  (`fiveed-ui` 17,389; `fiveed-terminal` 3,028; `fiveed-git` 2,452; `fiveed-syntax` 1,397;
  `fiveed-core` 1,273; `fiveed-app` 1,188; `fiveed-render` 1,002; `fiveed-project` 871;
  `fiveed-config` 564; `fiveed-platform` 441).
  That is **+12.9% vs 26,215**, **+9.7% vs the plan's 26,991 final**, and **+41.1% above the
  20,972 target**. `fiveed-ui` alone grew from 15,950 to 17,389 (+9.0%).
- Root-level historical docs (`HARDENING_PLAN.md`, `SECURITY_AUDIT.md`,
  `RUST_INTEGRITY_AUDIT.md`, `RUST_MIGRATION.md`, `SHRINK_PLAN.md`, `WAYLAND_PLAN.md`) sit next
  to `README.md` without an obvious status/date header in the listing, while `docs/design/README.md`
  explicitly says design/audit plans are point-in-time records. `FEATURES.md` (H1) is an extreme
  example of why this matters.
- `scripts/check-docs.sh:72` still reads the legacy C++ header
  `src/custom/5ed_managed_ids.h` to build its allowlist of `style_*` names, and
  `scripts/test-check-docs.sh:27-29` copies that header as a test fixture. That is the remaining
  build/test-script dependency on a removed C++ source tree.

**Problem**
The plan documents correctly record historical baselines, so this is not "the plan lied"; the
problem is that there is no current quality/line-budget signal, stale root docs are easy to
mistake for current guidance (as happened with `FEATURES.md`), and docs validation still depends
on an obsolete C++ header rather than the Rust source of truth.

**Recommendation**
- Archive point-in-time plans/audits under `docs/design/plans/` (or prefix them with a clear
  "Historical — not current documentation" banner) and keep current user docs at root/docs.
- Re-baseline line counts if the 20,972 target is no longer active, or add a non-blocking CI
  report/diff comment using `scripts/count-rust-lines.sh` so growth is deliberate.
- Remove the `src/custom/5ed_managed_ids.h` dependency from `check-docs.sh`/`test-check-docs.sh`
  by deriving `style_*` names from the Rust theme/palette definitions or a checked-in Rust-side
  list.
- Extend docs checks to all active Markdown (at least `README.md`, `FEATURES.md` if kept, and
  `docs/*.md`) and optionally verify referenced script/file paths exist, which would have caught
  H1.

---

## Low

### L1. `Config` exposes mutable `assignments` that invalidate its private lookup index

**Evidence**
- `crates/fiveed-config/src/lib.rs:46-53`:
  ```rust
  pub struct Config {
      pub version: Option<u32>,
      pub assignments: Vec<(String, u32, Value)>,
      /// ... Built by [`Config::parse`]; do not mutate `assignments` after parsing.
      index: HashMap<u32, HashMap<String, usize>>,
  }
  ```
- Current workspace uses only read access (`main.rs:639`, `themes.rs:90,103`, tests), so there is
  no active corruption in-tree, but any external/downstream or future caller can mutate or push
  to `assignments` without updating `index`, making `get`/`string`/`number`/`color` silently stale
  or wrong.

**Problem**
The invariant is enforced only by a doc comment and public field visibility. This is a latent
API-design bug rather than an observed failure.

**Recommendation**
Make `assignments` private and expose an iterator/accessor (`iter`, `len`) plus, if mutation is
needed, methods that rebuild `index` (or parse-only construction). Keep `version` read-only unless
mutation is intentional. This also makes future caching implementations safe.

### L2. Dead-code allowances and duplicated test-only wrappers

**Evidence**
- `crates/fiveed-ui/src/menus.rs:88-90` — `#[allow(dead_code)] pub(super) fn matched_runs` is
  used only by tests (`crates/fiveed-ui/src/tests/listers.rs:98`, `menus.rs:1502-1519`); the
  production path calls `matched_runs_parts` directly. The allow hides whether it should be
  `#[cfg(test)]` or removed.
- `crates/fiveed-ui/src/build.rs:77-79,100-103` — `#[allow(dead_code)]` on `warning_count` and
  the `ViewContext::build_warnings` wrapper, while `Editor::build_warnings` is already
  `#[cfg(test)]` (`build.rs:121-126`) and the production caller uses `build_counts`.
- Eight `#[allow(clippy::too_many_arguments)]` sites: `fiveed-terminal/src/screen.rs:532`,
  `fiveed-ui/src/draw/markers.rs:20`, `fiveed-ui/src/clipboard.rs:77`,
  `fiveed-ui/src/deck.rs:238,270,649` (6 UI/terminal sites total).

**Problem**
Blanket allows make dead code and wide parameter lists invisible in normal lint output. This is
mostly hygiene/maintainability, not a runtime defect.

**Recommendation**
Replace test-only dead code with `#[cfg(test)]`, remove production-unused wrappers or use them,
and group repeated drawing parameters into small context structs where a signature is growing.
These are mechanical, low-risk cleanups.

### L3. Detached background threads and unbounded job queues have no explicit shutdown/join lifecycle

**Evidence**
- `crates/fiveed-ui/src/reader.rs:20-35` spawns a detached reader thread fed by an unbounded
  `mpsc::channel`; `Reader::read`/`free` use `send` with no backpressure.
- `crates/fiveed-ui/src/worker_bridge.rs:58-105` spawns a detached reload scanner with unbounded
  `jobs` and `changed` channels; `track`/`untrack` enqueue without bound.
- `fiveed-syntax/src/index.rs:336` is intentionally bounded (sync channel of 2), and Git tasks
  use a sync(1) channel, which is good. The README-level worker threads (`start-commits`,
  reader) are detached and rely on process exit.
- No `Drop` implementer joins these threads or signals shutdown.

**Problem**
In normal use this is harmless because the process exits when the UI loop ends and channels are
bounded by open files/closed buffers. In tests or future embedding/library use, detached threads
can outlive the `Editor`, and bursty `free`/scanner jobs can queue without bound (the reader can
accumulate large freed buffers in its queue if it falls behind). This is a latent lifecycle and
resource-control issue, not an observed hang in current smoke tests.

**Recommendation**
Give long-lived workers a shutdown handle (drop/close channel + `JoinHandle` joined on `Editor`
drop or app exit) or document explicitly that the binary-only lifecycle owns them. Bound the
reader free/read queues or coalesce frees so a burst of closed large buffers cannot queue
unbounded memory. Keep the existing bounded-index queue pattern as the model for new workers.

### L4. `.gitignore` misses the `build-rust` directory used by package scripts/CI

**Evidence**
- `.gitignore:1-6` ignores `build/`, `build-package-*/`, `dist/`, `/target/`, but not
  `build-rust/`.
- `.github/workflows/packages.yml:69-70,113` and `scripts/package.sh:16-21` accept
  `build-rust` as an explicit CMake build directory in the workspace root; local runs leave an
  untracked directory.
- `scripts/package.sh` defaults to `build-package-$kind`, which is ignored, so this only affects
  callers following the workflow command line manually.

**Problem**
Minor developer-hygiene issue; no runtime effect.

**Recommendation**
Add `/build-rust/` (and any other documented out-of-source build directories) to `.gitignore`,
or have `package.sh` default to a `target/package-*`/ignored path for local usage.

---

## Top 10 priority list

| # | Severity | Item | Why it comes first | Suggested effort |
| --- | --- | --- | --- | --- |
| 1 | High | H1: Rewrite/retire stale `FEATURES.md`; add root-doc check | Directly wrong contributor build instructions; contradiction with README | S |
| 2 | Medium | M1: Repair or retire broken `scripts/bench.sh`; validate in CI | Benchmark path cannot run at all after C++ removal | S–M |
| 3 | Medium | M2: Replace EGL `expect` with returned error | Startup panic on unsupported environment from a `Result` API | S |
| 4 | Medium | M3: Make `Worker::forget` reliable; prune `dead` set | Real closed-buffer memory retention and unbounded metadata growth | S–M |
| 5 | Medium | M4: Replace stringly error/cancelled check with typed errors | Correctness coupling in Git UI; foundation for cleanup | M |
| 6 | Medium | M5: Remove/convert state-dependent `unwrap`s in UI/project/syntax | Many runtime paths can abort on invariant slips; wrap with graceful handling | M |
| 7 | Medium | M6: Split largest UI modules and encapsulate `Editor` fields | Largest maintenance bottleneck; 59% of product code; grows fastest | L |
| 8 | Medium | M7: Add CLI/render/platform error-path tests; run ignored heavy tests | Test gap sits on startup/error paths that smoke tests miss | M |
| 9 | Medium | M8: Archive/re-baseline historical plans; remove C++ header from docs tooling | Prevents stale guidance recurring and clarifies line budget | S–M |
| 10 | Low | L1/L2: Encapsulate `Config`, replace `allow(dead_code)`/wide arg allows | Cheap API safety and lint hygiene | S |

## Quick wins

1. **Delete or rewrite `FEATURES.md`** and add it (or all active root Markdown) to
   `scripts/check-docs.sh`. (H1/M8)
2. **Fix `Display::open`**: replace `.expect("no EGL configs")` with `.ok_or("no EGL configs")?`.
   (M2)
3. **Fix `scripts/bench.sh`** executable name to `5ed-rs`, and either point `make_big` at a Rust
   corpus or remove the script; add a cheap harness check to CI. (M1)
4. **Replace `#[allow(dead_code)]`** on `matched_runs`/test-only build wrappers with
   `#[cfg(test)]` or remove dead code. (L2)
5. **Update `Worker::forget`** to retry/deliver forgets reliably and remove processed keys from
   `dead`. (M3)
6. **Make `Config::assignments` private** with read accessors; this has no in-tree call-site
   breakage except reads and tests. (L1)
7. **Remove the `src/custom/5ed_managed_ids.h` dependency** from docs checks by sourcing the
   `style_*` allowlist from Rust theme definitions. (M8)
8. **Add `/build-rust/` to `.gitignore`**. (L4)

## Deliberately not reported as defects (style/history context)

- Root historical plans and `docs/design/plans/*` mentioning C++ files are treated as
  point-in-time design records per `docs/design/README.md`, except where they mislead current
  workflows (`FEATURES.md`, metrics drift noted in M8).
- No security/unsafe-code findings are duplicated here; see the existing security/hardening/
  integrity audits.
- Wide `clippy::too_many_arguments` allowances are style/maintainability items (L2), not bugs.
- The headless smoke tests provide broad integration coverage; missing renderer/platform unit
  tests are a risk gap, not evidence that the renderer is currently broken.
