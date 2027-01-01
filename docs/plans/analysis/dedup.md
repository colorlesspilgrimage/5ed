# Wave B2 — deduplication audit of the surviving core crates

Scope: `crates/fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`, `fiveed-syntax`,
`fiveed-terminal` (post-Wave-A set). `fiveed-ui`, `fiveed-render`, `fiveed-app`,
`fiveed-platform` are slated for deletion and were not audited.

Read-only audit. No product code was changed. Line numbers are against the `feat/audit-dedup`
worktree base (integration branch `feat/tui-pivot`).

Crate dependency facts that constrain "where the single source lives":

- `fiveed-config` and `fiveed-syntax` have **no dependencies**.
- `fiveed-project` and `fiveed-terminal` already depend on `fiveed-config`.
- `fiveed-git` and `fiveed-core` depend on nothing in-workspace.
- `rustix` (process) is already a dependency of `fiveed-git`, `fiveed-project`,
  `fiveed-terminal`; `fiveed-config` has no `rustix`.

So `fiveed-config` is the natural home for pure, std-only helpers (it already exports
`CONTROL`/`ALT`/`SHIFT` to `fiveed-terminal`), at the cost of one new path dependency for
`fiveed-git`. Rustix-backed process helpers cannot go there without breaking config's
zero-dependency property; they would need a new leaf crate or stay duplicated.

---

## Ranked targets

### 1. Flatpak host-mode detection + `flatpak-spawn` wrapping (3 crates) — HIGH payoff, LOW risk

Three crates independently answer "am I inside a Flatpak and should I escape to the host?" with
identical semantics, and each re-implements the probe and the argv wrapping.

`host_mode` (identical bodies):

- `crates/fiveed-project/src/jobs.rs:139-141` (`pub fn host_mode`)
- `crates/fiveed-git/src/process.rs:212-214` (`pub(crate) fn host_mode`)
- `crates/fiveed-terminal/src/lib.rs:159-161` (`fn host_mode`)

Environment probe (identical, same order, same result):

- `crates/fiveed-project/src/jobs.rs:99-103`
- `crates/fiveed-git/src/process.rs:736-740`
- `crates/fiveed-terminal/src/lib.rs:116-120`

`flatpak-spawn --host --env=…` argv wrapping (same intent, three hand-written variants):

- `crates/fiveed-project/src/jobs.rs:72-88` (`Job::argv`)
- `crates/fiveed-git/src/process.rs:216-232` (`git_command`)
- `crates/fiveed-terminal/src/lib.rs:121-127` (`Terminal::spawn`)

The three test suites also each restate the same truth table
(`fiveed-project/tests/lifecycle.rs:68-79`, `fiveed-git/src/process.rs:1039-1050`,
`fiveed-terminal/src/lib.rs:598-620`).

**Single source of truth:** new `fiveed-config/src/host.rs`, exported as
`fiveed_config::host`:

```rust
pub const FLAG: &str = "FIVEED_HOST_COMMANDS";
pub fn in_flatpak() -> bool;          // FLATPAK_ID || /.flatpak-info
pub fn host_mode() -> bool;           // flag == "1" && in_flatpak()
pub fn host_command(program: &OsStr, args: impl IntoIterator<Item = OsString>) -> Command; // wraps in flatpak-spawn --host when needed
pub fn host_env(name: &OsStr) -> Option<OsString>; // --env=NAME=VALUE pair
```

`fiveed-project` and `fiveed-terminal` already depend on `fiveed-config`; `fiveed-git` adds
`fiveed-config = { path = "../fiveed-config" }` (zero-dep crate, no transitive cost).

**Net LOC:** ~ -30 (three ~14-line copies collapse to one ~15-line module; callers become one
call each). **Effort:** S (≤1h). **Risk:** low — the three bodies are textually identical in
logic; behaviour is covered by each crate's existing tests.

---

### 2. Process-group signal → grace wait → SIGKILL → reap (3 crates) — HIGH LOC, MEDIUM risk

Three independent copies of the same lifecycle:

- `crates/fiveed-git/src/process.rs:107-161` (`Guard`: `kill_group`, `terminate`, `Drop`)
- `crates/fiveed-project/src/jobs.rs:155-187` (`Job::signal`, `Job::kill`) and `:236-253`
  (`Drop for Job` grace loop)
- `crates/fiveed-terminal/src/lib.rs:388-405` (`Drop for Terminal`)

Shared shape: `Pid::from_raw(child.id())` → `kill_process_group(pid, sig)` → poll `try_wait()`
with a 5–10 ms sleep until deadline → `kill_process_group(pid, KILL)` → `child.kill()` /
`wait()`. Differences are only parameters (signal: TERM vs HUP; grace: 100 ms vs 2 s vs 500 ms).

**Single source of truth:** a leaf crate `fiveed-proc` (rustix `process` only, no other deps)
with one type:

```rust
pub struct Group { pid: Pid }
impl Group {
    pub fn new(child: &Child) -> Self;
    pub fn signal(&self, sig: Signal);
    pub fn terminate(&mut self, child: &mut Child, sig: Signal, grace: Duration);
    pub fn kill(&mut self, child: &mut Child);
}
```

`Guard`, `Job` and `Terminal` hold a `Group` and call `terminate(child, SIG, grace)` from
`Drop`. Do **not** put this in `fiveed-config` (would add `rustix` to the zero-dep crate).

**Net LOC:** ~ -55 (≈100 duplicated lines → ≈45-line helper). **Effort:** M (half day; needs
the new crate wired into the workspace, `Cargo.toml`, and the CI clippy/test gates).
**Risk:** medium — signal/escalation semantics are safety-critical and the three grace values
must stay per-caller; a bug here leaks processes or kills too early. Keep each caller's
existing lifecycle tests as the acceptance gate.

*Note:* Wave C plans a Blood rewrite of these crates. If Wave D budget is tight, this is the
one target where "document and defer" is defensible; targets 1, 3, 4 are cheaper wins.

---

### 3. `git <subcmd>  <first line>` write-result summary (within `fiveed-git`) — MEDIUM, LOW risk

Two copies of "run a mutating git command, check status, format the first non-empty output line
as `git {name}  {line}`":

- `crates/fiveed-git/src/lib.rs:609-620` (`Repository::write`)
- `crates/fiveed-git/src/history.rs:274-292` (`run`)

`history::run` is the superset (it also accepts env pairs and reads from `bytes` then `error`);
`Repository::write` is the no-env, no-input special case.

**Single source of truth:** `Repository::write` (lib.rs) owns the helper; give it an env
parameter and a `first_line` closure, and have `history::run` delegate:

```rust
// fiveed-git/src/lib.rs
impl Repository {
    pub(crate) fn write_env(&self, args: Vec<OsString>, env: &[(&str, &OsStr)], input: Option<&[u8]>) -> io::Result<String>;
}
// history.rs
fn run(...) -> io::Result<String> { repo.write_env(args, env, None) }
```

**Net LOC:** ~ -12. **Effort:** S. **Risk:** low — the only behavioural difference is which
buffer's first non-empty line is reported; unify on `history`'s rule (bytes, then error) and the
existing `history` and `ops` tests cover it.

---

### 4. Wide-character selection widening (within `fiveed-terminal`) — SMALL, TRIVIAL risk

The "if the span starts/ends on a wide-char tail, pull the span out by one cell" block appears
three times:

- `crates/fiveed-terminal/src/emulator.rs:199-206` (inside `select_text`)
- `crates/fiveed-terminal/src/select.rs:126-133` (inside `selection_span`)
- `crates/fiveed-terminal/src/emulator.rs:301-305` (overwrite of half a wide char in `print`)

**Single source of truth:** `select.rs::selection_span` already is the exported helper
(`fiveed_terminal::selection_span`); have `emulator.rs::select_text` call it instead of
recomputing, and expose the small "clear the tail" helper for the print path:

```rust
// select.rs
pub(crate) fn widen(cells: &[Cell], first: &mut usize, last: &mut usize);
pub fn selection_span(ends: (Pos, Pos), id: i64, cells: &[Cell]) -> Option<(usize, usize)> { /* uses widen */ }
```

**Net LOC:** ~ -12. **Effort:** S (30 min). **Risk:** very low; `encoding.rs::selection` and
`fuzz.rs::extremal_view_and_selection_queries_stay_bounded` cover it.

---

### 5. Bindings fallback chain (within `fiveed-config`) — SMALL, LOW risk

The `keys_code → keys_file → keys_global` fallback table is written three times:

- `crates/fiveed-config/src/lib.rs:388-392` (`resolve`, `or_else` chain)
- `crates/fiveed-config/src/lib.rs:396-400` (`key_for`, `chain` match)
- `crates/fiveed-config/src/lib.rs:411-415` (`chords`/`chords` — `chords`, `chain` match)

**Single source of truth:** one private helper in the same file:

```rust
fn chain(map: &str) -> &[&str] {
    match map {
        "keys_code" => &["keys_code", "keys_file", "keys_global"],
        "keys_file" => &["keys_file", "keys_global"],
        _ => std::slice::from_ref(&map),
    }
}
```

and let `resolve` iterate `chain(map)` too (it currently rebuilds the same order with `or_else`).

**Net LOC:** ~ -6. **Effort:** XS. **Risk:** low; `tests/compat.rs::command_metadata_and_bindings`
covers precedence. Bonus: removes the latent divergence between `resolve` (uses `&[map]` by
`or_else`) and `key_for`/`chords` (uses `from_ref`).

---

### 6. Reflog query args (within `fiveed-git`) — SMALL, LOW risk

Same seven-argument list in two places:

- `crates/fiveed-git/src/history.rs:179-186` (`read`, HEAD reflog subject)
- `crates/fiveed-git/src/history.rs:431-437` (`Edit::Undo` reflog lookup)

**Single source of truth:** a private `const` + helper in `history.rs`:

```rust
const REFLOG_ARGS: &[&str] = &["log", "--no-show-signature", "-n", "1", "--format=%gs", "HEAD", "--"];
fn reflog_subject(repo: &Repository) -> io::Result<Option<String>>;
```

**Net LOC:** ~ -6. **Effort:** XS. **Risk:** low; `tests/history.rs::cherry_pick_and_undo` covers.

---

### 7. Char-boundary truncation (2 crates) — SMALL, LOW risk

Two hand-written "walk back to a UTF-8 boundary" loops:

- `crates/fiveed-git/src/lib.rs:52-61` (`truncate`)
- `crates/fiveed-terminal/src/lib.rs:38-47` (`bounded_agent_name`)

**Single source of truth:** `fiveed_config::text::truncate_at(s: &str, max: usize) -> &str`
(or `fn truncate(s, max, ellipsis) -> String` if the `…` suffix is wanted at the call site).
`fiveed-terminal` already depends on `fiveed-config`; `fiveed-git` gains the dependency (same
one as target 1).

**Net LOC:** ~ -9. **Effort:** XS. **Risk:** low; behaviour is a pure function, and `fiveed-git`'s
`tests/refs.rs::status_header_sanitizes_and_bounds_branch_names` covers the ellipsis path.
Only worth doing together with target 1 (same new dependency edge).

---

### 8. `fiveed-git` integration-test helpers duplicated across test files — TEST-ONLY, LOW risk

`tests/common/mod.rs` exists (`wait`, `git`, `init`) but four test binaries re-declare the same
helpers:

- `read(root) -> Arc<Snapshot>`: `tests/history.rs:11-13`, `tests/ops.rs:29-30`,
  `tests/refs.rs:48-49`, `tests/repo.rs:13-14` (4 identical copies)
- `commit(...)`: `tests/history.rs:15-19`, `tests/ops.rs:41-45`, `tests/refs.rs:30-35`
  (3 near-identical variants)
- git-config/init setup: `tests/refs.rs:12-23` (`configure`, `init_at`) duplicates
  `tests/common/mod.rs:36-48` (`init`)

**Single source of truth:** move `read` and `commit` into `tests/common/mod.rs` and `use
common::*;` from each test file.

**Net LOC:** ~ -24 (test code). **Effort:** S. **Risk:** none to product code; test-only churn.
Do it only if the file is being touched anyway.

Note: `crates/fiveed-git/src/process.rs:787-799` (`git`) and `:854-866` (`repo`) duplicate
`tests/common/mod.rs` from inside a unit-test module, where the integration-test helper is not
importable. That one is *deliberate* (unit vs integration test boundary); leave it.

---

### 9. Per-crate `Rng` test harnesses — TEST-ONLY, mostly deliberate mirroring

Each crate's fuzz/random tests carry their own tiny PRNG so the test target stays
dependency-free:

- `crates/fiveed-config/tests/fuzz.rs:4-17`
- `crates/fiveed-core/tests/fuzz.rs:4-17`
- `crates/fiveed-core/tests/session.rs:9-16` (LCG variant)
- `crates/fiveed-project/tests/fuzz.rs:7-20`
- `crates/fiveed-syntax/tests/fuzz.rs:5-18`
- `crates/fiveed-syntax/tests/golden.rs:236-250` (splitmix64 variant)
- `crates/fiveed-terminal/tests/fuzz.rs:4-19`
- inline xorshift in `crates/fiveed-core/tests/safety.rs:269-280`

**Single source of truth (if wanted):** a `fiveed-testutil` dev-dependency crate with
`Rng::next/below/pick/text`; `syntax/golden.rs`'s splitmix64 variant would become a second
constructor. But these are tests, each crate is independently testable today, and the harnesses
differ on purpose (different generators/alphabets per crate). **Recommendation: leave as is**,
or do it only as part of a shared test-support crate. **Net LOC:** ~ -60 test lines.
**Effort:** S–M (new dev crate, 6 `Cargo.toml` dev-deps). **Risk:** low, but zero product payoff.

---

### 10. Terminal grid bounds and queue limit literals (within `fiveed-terminal`) — TRIVIAL

- `crates/fiveed-terminal/src/lib.rs:163-165` (`dimensions`) clamps to `2..512` rows and
  `2..1024` cols with magic numbers that mirror
  `crates/fiveed-terminal/src/emulator.rs:12-13` (`MAX_COLS = 1024`, `MAX_ROWS = 512`).
  The lower bounds differ on purpose (PTY needs ≥2, emulator accepts 1); only the upper bounds
  are duplicated. Fix: `use crate::emulator::{MAX_COLS, MAX_ROWS}` in `dimensions` and keep the
  `2` floors local.
- `crates/fiveed-terminal/src/lib.rs:325,326,333` repeat the literal `1024 * 1024` instead of
  the existing `QUEUE_LIMIT` const declared at `:176`.

**Net LOC:** ~ -3. **Effort:** XS. **Risk:** none; `fuzz.rs::extreme_resize_is_clamped` covers.
Fold into target 4 if touching the terminal crate anyway.

---

### 11. Core edit-position shifting (within `fiveed-core`) — LOW payoff, LOW–MEDIUM risk

- `crates/fiveed-core/src/lib.rs:20-32` (`View::adjust`) shifts marks/positions by
  `(range, inserted)`.
- `crates/fiveed-core/src/lib.rs:545-556` (`Buffer::apply`) adjusts anchors with the same
  `pos > range.end → +inserted`, `pos in range → clamp` rule, written inline.

**Single source of truth:** one private `fn shift(pos: usize, range: Range<usize>, inserted: usize) -> usize`
in `fiveed-core/src/lib.rs`, called from both. `View::adjust` keeps its loop; `apply` calls
`shift` per anchor.

**Net LOC:** ~ -6. **Effort:** S. **Risk:** low–medium — this is the edit hot path; the change is
small but must be checked against `tests/fuzz.rs` and `tests/session.rs` (no cargo run in this
audit). Coordinate with Wave B1 (optimization) before touching the hot path.

---

### 12. `find_match` forward/reverse loops (within `fiveed-core`) — LOW payoff, MEDIUM risk

`crates/fiveed-core/src/lib.rs:238-300` contains two near-identical KMP scan loops (forward
`:263-275`, reverse `:278-289`) that differ only in direction.

**Single source of truth:** a private `fn scan(needle, hay, from, reverse) -> Option<usize>`
using a direction-neutral iterator over the search region; `find` dispatches on direction.

**Net LOC:** ~ -10. **Effort:** S. **Risk:** medium — search is on the interactive hot path and
the reverse scan has a subtle wrap index; do not fold this into a cleanup PR without the
existing `tests/edit.rs::find_*` tests plus a benchmark from Wave B1.

---

### 13. POSIX ACL xattr name constant (2 crates) — TRIVIAL

- `crates/fiveed-core/src/file.rs:112` — `const ACL: &str = "system.posix_acl_access";`
- `crates/fiveed-project/src/lib.rs:27` — `const ACL_ACCESS: &str = "system.posix_acl_access";`
  (plus `ACL_DEFAULT` at `:28`)

**Single source of truth:** `fiveed_config::fs` or a shared `const` in `fiveed-core` (which
`fiveed-project` does not currently depend on). Given the semantic difference (core copies ACL
bytes on save; project *parses* ACLs to check write permission), sharing a single string
constant saves one line and couples two crates that have no other relationship.
**Recommendation: leave as is.** **Net LOC:** -1. **Effort:** XS. **Risk:** none.

---

## Deliberate mirroring — do not "fix"

These look like duplication but are intentional; merging them would couple unrelated
semantics or hurt clarity.

| Pattern | Where | Why keep |
| --- | --- | --- |
| Bounded file read (`open` + `take(MAX+1)` + length check) | `fiveed-config/src/lib.rs:476-488` (`Paths::load`, `MAX_CONFIG_BYTES`), `fiveed-project/src/lib.rs:262-276` (`read_source`, `MAX_PROJECT_BYTES`), `fiveed-core/src/file.rs:74-99` (`read`, `MAX_FILE_BYTES`) | Same 4-line shape but different caps, different error types (`ConfigError` vs `io::Error` vs `Error::TooLarge`), and different post-read validation (UTF-8 config text vs source bytes vs raw file). A shared helper would need generic error plumbing for ~4 lines saved. |
| `common_prefix` / `common_suffix` | `fiveed-core/src/lib.rs` (`diff`) | Symmetric pair, block-wise compare tuned for the diff; merging into one function with a direction flag obscures it. |
| Reply escaping in golden dumps vs test `esc()` | `fiveed-terminal/src/emulator.rs:399-405` (`dump`) vs `fiveed-terminal/tests/encoding.rs:8-17` | Test asserts against the C++ golden text format; the production `dump` is the canonical formatter. Mirroring is the point of the test. |
| `git`/`repo` helpers in `fiveed-git/src/process.rs:787-799,854-866` vs `tests/common/mod.rs` | unit-test module vs integration-test helper | Integration-test helpers are not visible to `#[cfg(test)] mod tests` inside `src/`; moving them to a shared module is possible but not worth the indirection. |
| Per-crate `Rng` harnesses (target 9) | six crates' `tests/` | Each crate's tests stay dependency-free and use deliberately different generators/alphabets. |
| Emulator clamp lower bound `1` vs PTY `dimensions` floor `2` | `emulator.rs:82-83` vs `lib.rs:163-165` | Different contracts (emulator can hold a 1-row grid; a PTY cannot); only the upper bounds should be shared (target 10). |
| Literal `SHOW_FLAGS` list in `fiveed-git/src/process.rs` tests | `process.rs:885-917` | Test asserts the *exact* flag list passed to git, so hardcoding it is the assertion; the production list is already single-sourced (`fiveed-git/src/lib.rs:21-26`, used by `lib.rs` and `history.rs`). |
| `args!` macro | defined once at `fiveed-git/src/lib.rs:20`, used by `lib.rs`, `refs.rs`, `ops.rs`, `history.rs` | Already single-sourced; listed here only to confirm it was checked. |

## Already single-sourced (no action)

- `SHOW_FLAGS` (`fiveed-git/src/lib.rs:21-26`) and `LOG_ONELINE` (`:27`) — used by `lib.rs`,
  `refs.rs`, `history.rs`.
- `CONTROL`/`ALT`/`SHIFT` modifier bits — `fiveed-config`, imported by
  `fiveed-terminal/src/input.rs` and `tests/encoding.rs`.
- `line_text` / `word_range` — defined once in `fiveed-terminal`, reused by `emulator.rs`,
  `select.rs`, `screen.rs` and the tests.
- `lines.rs` (`Preview::lines`, `Preview::hunks`) — single implementation used by `lib.rs`
  and the terminal/UI preview paths.

## Summary of payoff

| # | Target | Net LOC | Effort | Risk | Where the SSOT lands |
| --- | --- | --- | --- | --- | --- |
| 1 | Flatpak `host_mode` + probe + argv wrap | ~ -30 | S | low | `fiveed-config::host` |
| 2 | Process-group terminate/reap | ~ -55 | M | medium | new `fiveed-proc` leaf crate |
| 3 | git write-result summary | ~ -12 | S | low | `fiveed-git::Repository::write_env` |
| 4 | Wide-char selection widening | ~ -12 | S | very low | `fiveed-terminal::select::widen` |
| 5 | Bindings fallback chain | ~ -6 | XS | low | `fiveed-config::bindings::chain` |
| 6 | Reflog query args | ~ -6 | XS | low | `fiveed-git::history::REFLOG_ARGS` |
| 7 | Char-boundary truncation | ~ -9 | XS | low | `fiveed-config::text` |
| 8 | git integration-test helpers | ~ -24 | S | none (test) | `fiveed-git/tests/common/mod.rs` |
| 9 | Per-crate `Rng` harnesses | ~ -60 | S–M | low (test) | new `fiveed-testutil` dev crate (optional) |
| 10 | Terminal bounds / queue literals | ~ -3 | XS | none | `fiveed-terminal` internal consts |
| 11 | Core edit-position shift | ~ -6 | S | low–med | `fiveed-core` private `shift` |
| 12 | `find_match` scan loops | ~ -10 | S | medium | `fiveed-core` private `scan` |
| 13 | ACL xattr const | ~ -1 | XS | none | leave |

Realistic product-code reduction from targets 1, 3, 4, 5, 6, 7, 10 (~ -68 lines), plus ~ -55
more if target 2 is accepted. Everything in target 1 is pure refactoring with identical
semantics; target 2 is the only one that adds a workspace crate and touches signal handling.
