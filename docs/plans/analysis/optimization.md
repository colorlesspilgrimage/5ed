# Core crates optimization audit (Wave B1)

Status: read-only report. No product code changed.
Branch: `feat/audit-opt`. Scope: the six crates that survive the UI prune —
`fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`, `fiveed-syntax`,
`fiveed-terminal` (11,587 product lines; `fiveed-ui`, `fiveed-render`,
`fiveed-app`, `fiveed-platform` are out of scope and being deleted in Wave A).

Method: source reading with `read_file`/`search_files` only. **No `cargo` build
or test was run** (a sibling stream owns the build cache), so every number below
is a reasoned estimate from code shape and known cost of the syscalls involved,
not a measurement. Estimates are marked `est.` and the arithmetic is shown so a
later remediation PR can check them. Nothing here duplicates
`docs/audit/dedup.md` (duplication) or `docs/audit/security-*.md` (hardening);
where a change touches security-relevant behaviour it is flagged in the risk
column.

## Ranking (highest impact first)

| # | Finding | Where | Est. impact | Effort | Risk |
|---:|---|---|---|---|---|
| 1 | Git refresh spawns ~14 `git` processes sequentially; 2–3 are filter-discovery overhead paid by every task | `fiveed-git/src/process.rs:542`, `lib.rs:670`, `process.rs:741` | 50–70% of panel refresh wall time; ~66% of a one-file preview | M | Medium (security-relevant) |
| 2 | Terminal reflows the whole scrollback (up to 5000 rows) on every width change, once per frame during a drag | `fiveed-terminal/src/screen.rs:455`, `:533` | 10–100 ms per resize event, per agent pane | M | Medium (golden tests) |
| 3 | Syntax re-lexes and rebuilds the whole index on every edit; token prealloc is up to 4 B per source byte and is retained for the session | `fiveed-syntax/src/index.rs:105`, `:108`, `:499`, `:533` | 1 core busy while typing in large files; up to 48 MB pinned | S (cap) / L (incremental) | Low / Medium |
| 4 | Buffer search is a byte-at-a-time KMP over the whole buffer, rebuilding two prefix tables per call, on the event thread | `fiveed-core/src/lib.rs:431`, `:221`, `:441` | 7–15 ms per keystroke on a 7 MB buffer | S–M | Low |
| 5 | `normalize_endings` copies and scans the entire buffer before it knows whether anything changes | `fiveed-core/src/endings.rs:65` | 1 full copy + 1 scan (7 MB for a 7 MB file) per save/convert | S | Low |
| 6 | Git label building allocates ~5–7 times per row, and `text()` copies the whole `git log` output | `fiveed-git/src/lib.rs:34`, `:40`, `:48`, `history.rs:140` | ~35k small allocations per 5000-commit refresh (est. 1–3 ms) | S | Low |
| 7 | Project file scan does linear glob matching against every pattern for every directory entry | `fiveed-project/src/lib.rs:310`, `:189` | up to N× more glob work for N patterns; matters on 10k+ file trees | S–M | Low–Medium |
| 8 | Terminal `scroll_rows` allocates two `Vec`s per scrolled line | `fiveed-terminal/src/screen.rs:119` | 2 allocations per line of program output | S | Low |
| 9 | `Bindings::chords`/`key_for` scan all bindings and sort on each call | `fiveed-config/src/lib.rs:395`, `:410` | small, unless called per frame | S | Low |

Quick wins (each independently landable, low risk) are #5, #6, #8, #9 and the
capacity cap in #3. Larger refactors are #1 (cross-task filter cache), #2
(coalesced reflow) and the incremental re-lex half of #3.

---

## 1. Git: ~14 sequential `git` spawns per refresh, plus per-task filter discovery

**Where**
- `crates/fiveed-git/src/process.rs:542-580` — `Runner::filter_vars`, cache
  comment at `:540` ("The cache lives only for this `Runner` (one task)").
- `crates/fiveed-git/src/process.rs:603-652` — `initialized_submodules`.
- `crates/fiveed-git/src/lib.rs:670-687` — `Task::start` builds a fresh `Runner`
  for every task, so the filter cache is cold every time.
- `crates/fiveed-git/src/process.rs:741-743` (in `Runner::run`) — every read
  command pays it.
- `crates/fiveed-git/src/lib.rs:388-438` — `snapshot()`.
- `crates/fiveed-git/src/refs.rs:118, 125, 183, 208, 234, 238, 250`,
  `history.rs:179`, `ops.rs:58-71`, `lib.rs:377`.

**Why it is slow**

`Repository::snapshot` runs one `git` process per piece of information, all
sequentially on one task thread:

| # | spawn | site |
|---:|---|---|
| 1 | `rev-parse --show-toplevel` (discover) | `lib.rs:377` |
| 2 | `status --porcelain=v1 --branch -z --untracked-files=all` | `lib.rs:389` |
| 3 | `log -N --format=…` | `history.rs:125-138` |
| 4 | `stash list --format=…` | `lib.rs:411` |
| 5 | `remote` | `refs.rs:118` |
| 6 | `for-each-ref refs/heads` | `refs.rs:125` |
| 7 | `for-each-ref refs/remotes` | `refs.rs:183` |
| 8 | `for-each-ref refs/tags` | `refs.rs:208` |
| 9 | `worktree list --porcelain -z` | `refs.rs:234` |
| 10 | `rev-parse --show-superproject-working-tree` | `refs.rs:250` |
| 11 | `reflog -n 1 --format=%gs` | `history.rs:179` |
| 12 | `rev-parse --git-path …` ×5 markers | `ops.rs:58-71` |
| 13 | `config --includes --get-regexp ^filter\.` (filter discovery) | `process.rs:590` |
| 14 | `config --file .gitmodules --get-regexp …` (filter discovery) | `process.rs:622` |

(`submodule status` at `refs.rs:238` is a 15th when `.gitmodules` exists, and
`initialized_submodules` adds one `config` spawn per initialized submodule at
`process.rs:565-575`.)

A `git` process start is roughly 3–10 ms before it does any work, so the fixed
cost alone is est. 50–140 ms per refresh, and `git status` on a large tree adds
its own time on top. The two filter-discovery spawns are pure overhead: for a
plain repository with no `filter.*` keys they return nothing. Worse, the cache
is per `Runner`, and `Task::start` makes a new `Runner` per task, so **every**
task pays them — including a single-file diff preview
(`lib.rs:439-469`), where one useful `git diff` is preceded by two useless
`git config` spawns (est. 3× the latency it needs).

Note `process.rs:609-623` runs `git config --file .gitmodules` unconditionally,
while `refs.rs:237` already guards the same query with
`repo.root.join(".gitmodules").exists()`.

**Concrete change** (all in `fiveed-git`, semantics preserved)
1. Guard the `.gitmodules` query with `dir.join(".gitmodules").exists()` —
   one-line, drops spawn #14 on every repository without submodules.
2. Hoist the filter-override cache out of `Runner` so `Snapshot::preview` /
   `Snapshot::execute` tasks share it: a `static`/`OnceLock` map keyed by
   repository root plus the `(mtime, size)` of `.git/config` and `.gitmodules`,
   invalidated when either changes. Must keep the current behaviour of
   re-querying when the config files change, because the neutralization is a
   security property (a repository-configured filter must not run during a
   read — see `process.rs:532-541` and the tests at `process.rs:869-971`).
3. Fold the three `rev-parse` uses into one call per refresh: `discover`,
   `--show-superproject-working-tree` and the five `--git-path` markers can be
   requested in a single `rev-parse` invocation (`--git-path` repeats fine
   alongside `--show-toplevel`), or `discover` can be skipped entirely when the
   caller already knows the root (the `Task` is always started from a known
   directory).
4. Merge the three `for-each-ref` calls into one invocation over
   `refs/heads refs/remotes refs/tags` with a superset `--format`, then sort in
   Rust (heads by `%(HEAD)`, remotes by committerdate, tags by creatordate).
   The `--sort` flag differs per namespace, which is why they are separate
   today; sorting 3 lists in Rust is free compared to two process spawns.

Result: 14 spawns → 5–6 (discover folded, one `rev-parse`, one `for-each-ref`,
one shared filter query). Est. 50–70% off refresh wall time and ~66% off preview
latency.

**Effort** M. **Risk** medium: the filter path is security-relevant and
`tests/repo.rs` / `tests/refs.rs` assert on parsed rows; the row-shape tests
must keep passing after the `for-each-ref` merge.

---

## 2. Terminal: full scrollback reflow on every width change, once per frame while dragging

**Where**
- `crates/fiveed-terminal/src/screen.rs:455-524` (`resize`), `:477` call,
  `:533-729` (`reflow_main`), `:553-557` (drains all scrollback + main into
  `sources`), `:700-722` (rebuilds `scrollback` and `main`).
- `crates/fiveed-terminal/src/lib.rs:201-211` (`Terminal::resize`).
- `crates/fiveed-terminal/src/lib.rs:143` — scrollback cap 5000.
- Caller evidence (deleted crate, but shows the access pattern the TUI will
  repeat): `crates/fiveed-ui/src/agents.rs:547-552` calls `t.resize(rows, cols)`
  from the draw path every frame; it early-returns only when the size is
  unchanged, so during a window/pane drag it reflows **every frame**.

**Why it is slow**

`reflow_main` is O(rows × cols): it moves every scrollback row and every main
row into `sources`, then re-emits each cell through `ReflowCells`. With the
5000-row cap and an 80-column pane that is 400k cells (a `Cell` is 16 bytes, so
~6.4 MB of cell traffic) plus per-cell `char_width`/`wide_tail` work, per resize
event. At 200 columns it doubles. A drag that fires a size change on 20 frames
pays this 20 times.

**Concrete change**

Coalesce at the `Terminal` boundary, not in the emulator: `Terminal::resize`
records the requested size and only applies it (calls `tcsetwinsize` and
`parser.resize`) when the requested size has been stable for a frame, or when
the screen is next read (`screen()`/`view_line`). Because the final size is
still applied exactly once, the golden reflow results
(`tests/cases.rs:76-84`, `tests/fuzz.rs`) are unchanged; the fuzz test calls
`term.resize` directly, so either keep `parser.resize` synchronous (it is the
emulator API the tests use) or expose the deferred variant only on `Terminal`.
The simpler and safer option is a second entry point, e.g.
`Terminal::request_size(rows, cols)` that the UI calls from draw, with
`Terminal::resize` left as the immediate path used by tests and the PTY
SIGWINCH handler.

Second-order, optional: `reflow_main:546-551` scans for the last non-blank row
with `iter().all(Cell::is_blank)` per row (O(rows × cols)) before doing any
real work; it can stop at the first non-blank row from the bottom, which it
already does — no change needed.

**Effort** M (S if only the deferred entry point is added). **Risk** medium:
reflow semantics are pinned by the terminal golden tests and by the
`reflow_output_window_stays_bounded` unit test (`screen.rs:882-898`); any change
that alters the emitted rows will fail them, which is the desired tripwire.

---

## 3. Syntax: full re-lex and index rebuild per edit; oversized retained token capacity

**Where**
- `crates/fiveed-syntax/src/index.rs:105-257` (`parse_into`), `:128` (`'tokens`
  loop over the whole `Lexer`), `:108-111` (preallocation), `:499-503` (worker
  calls it for every snapshot).
- `crates/fiveed-syntax/src/index.rs:533-541` (`retire` — one spare `Index`
  kept alive), `:109-111` (capacity only ever grows).
- `crates/fiveed-syntax/src/lib.rs:12` (`MAX_TOKENS = 4_000_000`).
- Test that pins the growth: `index.rs:715-735`
  (`assert!(reused.tokens.capacity() >= tokens_cap)`).

**Why it is slow / wasteful**

Two separate issues.

(a) *Throughput.* Every edit submits a `Job::Changes` (`index.rs:325-329`) and
the worker applies it to its mirror (`:461-485`) then re-lexes **the entire
buffer** (`:499`) and rebuilds tokens, symbols, declarations and nests from
scratch. `Job::Changes` exists to avoid copying the buffer, but the lex is still
O(file) per keystroke. For a 7 MB source a byte lexer runs est. 15–35 ms per
keystroke on one core. It is off the event thread and the editor keeps the
previous index until the next snapshot arrives, so this is a CPU/throughput and
highlight-lag problem rather than an input-latency one — but it pegs a core
while typing.

(b) *Memory.* `want = (src.len() / 3).clamp(16, MAX_TOKENS)` tokens, at 12 bytes
per `Token` (asserted by `index.rs:711`), is up to 4 bytes of token storage per
source byte. A 3 MB file reserves ~1M tokens (~12 MB); at `MAX_TOKENS` it is
48 MB. `parse_into` only grows the vectors and `Worker::retire` keeps the spare
`Index` alive for the session, so **the largest file opened once pins that
capacity until the process exits**. The same applies to the mirrored text buffer
recycled through `spare` (`index.rs:546-555`).

**Concrete change**

Quick win (memory, S): lower the preallocation estimate — whitespace is a token,
so ~1 token per 1.5–2 bytes is closer to reality for C, meaning `src.len() / 3`
is already an under-estimate for dense code; the problem is the *cap*, not the
divisor. Cap the preallocation at something like `256 << 10` tokens (3 MB) and
let `push_bounded` grow the rest, then in `retire` shrink a spare `Index` whose
capacity is more than 4× the last parse's length. Note this requires relaxing
`index.rs:734` (`capacity() >= tokens_cap`), so it is a test change as well as a
code change — see "Test-bound callouts".

Larger refactor (CPU, L): incremental re-lex. The lexer is a state machine with
a small amount of carried state (`pp`, `include`, `error` at `lib.rs:37-47`),
and `Index` already keeps absolute offsets, so re-lexing from a line boundary
before the first change until the token stream resynchronises (same kind at the
same offset delta) is feasible. This is the single largest algorithmic win left
in the crate, but it changes the worker's contract (`Job::Changes` would become
"reindex from here") and needs new differential tests against `Index::parse`.
Recommendation: land the cap now, schedule incremental lexing only if profiling
of the TUI shows lexing on the critical path.

**Effort** S (cap) / L (incremental). **Risk** low (cap) / medium (incremental;
token digests are frozen by `tests/golden.rs` and `kind.rs:1-2`).

---

## 4. Buffer search: per-keystroke KMP over the whole buffer, tables rebuilt each call

**Where**
- `crates/fiveed-core/src/lib.rs:431-513` (`find`), `:221-236`
  (`prefix_table`, `Vec<usize>` = 8 bytes per pattern byte), `:441-449` (builds
  a reversed copy of the pattern and a second table on every reverse call),
  `:238-293` (`find_match` byte loop), `:483-511` (allocates a boundary buffer
  when the gap splits a candidate match).
- Caller pattern (deleted crate): `crates/fiveed-ui/src/commands.rs:152-175` —
  the search prompt re-runs `find` on every keystroke and may call it twice
  (wrapping from the cursor to the buffer start).

**Why it is slow**

`find_match` is a KMP loop with a per-byte `while k > 0 && b != needle[k]`
fallback; there is no first-byte skip and no vectorised compare, so throughput
is est. 0.5–1 GB/s. On a 7 MB buffer that is 7–14 ms **per keystroke**, on the
event thread. Each call also allocates a prefix table (`q × 8` bytes), and a
reverse search allocates the reversed pattern plus a second table. Searching
forward for the *next* match from a cursor re-scans from the cursor, which is
correct, but nothing is cached between keystrokes: typing one more character
rebuilds the tables and rescans the same region.

**Concrete change**

Two steps, either independently useful:

1. Skip to the first byte before running KMP: scan with
   `hay[i..].iter().position(|&b| b == needle[0])` (LLVM auto-vectorises a
   simple equality scan on a slice in most builds) and only run the KMP loop
   when the first byte matches. For typical text this removes 95%+ of the loop
   iterations. Pure safe Rust, no new dependency, no semantic change — the
   existing `diff_tests` and `oversized_search_queries_are_rejected` cover it.
2. If a dependency is acceptable, `memchr::memmem` (safe, no `unsafe` in our
   code, `#![forbid(unsafe_code)]` stays satisfied at our crate boundary) gives
   SIMD two-way search: typically 5–10× the current throughput on this path.

Optional third: cache the compiled tables in the caller (search prompt) instead
of in `Buffer` — the prompt knows when the query changes. That would require a
new public type, so it is a bigger API change than the two above.

**Effort** S (step 1) / S–M (step 2, dependency decision). **Risk** low: the
search semantics (gap-spanning matches, `from` clamping, reverse direction) are
pinned by `lib.rs:908-931` and the UI tests.

---

## 5. `normalize_endings` copies the whole buffer before deciding it has nothing to do

**Where** `crates/fiveed-core/src/endings.rs:65-83`; `self.bytes()` at `:69`;
`set_returns` at `:85-121`.

**Why it is wasteful**

`normalize_endings(mode)` first calls `self.bytes()`, which returns `Cow::Owned`
with a full concatenation whenever the gap is mid-buffer (i.e. after any edit),
then iterates the whole copy building `old` and `new` offset vectors, and only
then compares them (`:79`). For a file that is already in the requested form —
the common case on save, and the case the function is called for — that is a
7 MB allocation and a 7 MB scan for a no-op. When it *does* change, `set_returns`
rebuilds the buffer (`:86-101`) and re-derives the whole line index
(`:118`), which is unavoidable for a global transformation.

**Concrete change**

Scan the two storage segments directly (the pattern already exists in
`detect_parts` at `:16-46`, and `set_returns` already chains the two segments at
`:88-91`), and early-out when the buffer contains no `b'\r'` and `mode == Lf`
(nothing to strip, nothing to add). Keep the `old != new` comparison for the
CRLF/Lf conversion case.

**Effort** S. **Risk** low — one function, and `detect_parts` already
establishes the "two segments, no join" convention. `endings.rs` has no unit
tests of its own; the behaviour is covered through the save/reload tests in
`fiveed-core/tests`.

---

## 6. Git label building allocates 5–7 times per row; `text()` copies whole outputs

**Where**
- `crates/fiveed-git/src/lib.rs:34-36` — `text()` is
  `String::from_utf8_lossy(bytes).into_owned()`, always an allocation, even for
  valid UTF-8 (the normal case, where the `Cow` is borrowed).
- `lib.rs:40-47` — `clean()` returns `s.to_owned()` on the clean path.
- `lib.rs:48-51` — `label()` does `replace('\n')` + `replace('\t')` + `clean()`
  + `truncate()` = up to 4 allocations.
- `lib.rs:52-61` — `truncate()` allocates even when `s.len() <= max`.
- `lib.rs:315-326` — per status row: `text(line)` then `label(...)`.
- `history.rs:140` — `text(&bytes)` copies the entire `git log` output (up to
  5000 commits at `history.rs:128`, several MB with long subjects) just to call
  `.lines()` on it; `history.rs:161-170` adds `clean`+`truncate` twice per
  commit.
- `refs.rs:151-160`, `:196-202`, `:220-226` — `format!` then `label` per ref row.

**Why it is wasteful**

Allocation and copy churn, not algorithmic work: est. 5–7 heap allocations per
row, so a 5000-commit refresh plus a few hundred refs is ~35k small allocations
and one multi-MB copy. Est. 1–3 ms per refresh — real but not dominant. It also
matters more once the TUI refreshes more often than the old panel did.

**Concrete change**

Change `text()` and `clean()` to return `Cow<'_, str>` (`from_utf8_lossy`
already produces one; `clean` can return `Cow::Borrowed` when no control
character is present, which `:41` already tests). Short-circuit `label()` when
the string contains no `\n`, `\t` or control character, and `truncate()` when
under the limit. Call sites mostly need `Cow` → `&str` coercion; the ones that
build a `String` keep doing so.

**Effort** S. **Risk** low; `lib.rs:803` covers the escaping/truncation contract
including the 4099-byte label bound.

---

## 7. Project scan: linear glob match against every pattern for every directory entry

**Where**
- `crates/fiveed-project/src/lib.rs:310-314` — `blacklist.iter().any(|g| g.matches(name))`
  and `patterns.iter().any(|g| g.matches(name))` per entry.
- `lib.rs:189-223` (`Glob::matches`), `:228-230` (`find` =
  `windows(needle.len()).position(...)`).
- Caps at `lib.rs:235-236` (`MAX_PATTERNS = 1024`), `:254-255`
  (`MAX_PROJECT_FILES = 100_000`, `MAX_PROJECT_ENTRIES = 1_000_000`).

**Why it is slow**

Per entry the scan walks every pattern until one matches, and each match does
`starts_with` + `ends_with` + a `windows().position()` substring search per
middle segment. With P patterns and E entries this is O(E × P) glob evaluations
(up to 1024 × 1M in the worst case the caps allow; realistically 20 patterns ×
50k entries = 1M evaluations). Project loading happens once per project open, so
this is a startup cost, not a per-frame one.

**Concrete change**

Bucket patterns by their literal suffix when the pattern is of the form
`*<literal>` (the overwhelmingly common `*.rs`, `*.c`, `*.o` case): one
`HashMap<&[u8], Vec<&Glob>>` keyed on the literal suffix, plus a `Vec<&Glob>`
for everything else (exact names, multi-star patterns). Match the extension
once per entry against the map, then evaluate only the general list. Preserve
the "last segment anchored unless the pattern ends in `*`" rule at `:194-209`,
which is the subtle part.

**Effort** S–M. **Risk** low–medium: `glob_matches_are_linear_and_correct`
(`lib.rs:551-574`) is a good oracle and must stay green; the bucket key must
reproduce the exact anchoring rules.

---

## 8. Terminal `scroll_rows` allocates two `Vec`s per scrolled line

**Where** `crates/fiveed-terminal/src/screen.rs:119-133` (`old: Vec<Row>` and
`blanks: Vec<Row>` inside the scroll-up-with-save branch), reached from
`index()` at `:164-170` on every line feed at the bottom of the screen.

**Why it is wasteful**

Two heap allocations per scrolled line: a `Vec` of moved rows, then a `Vec` of
recycled blank rows. Rows themselves are recycled through `sb_push`, so this is
only the outer vectors — but a program printing 10k lines pays 20k allocations
on top of the actual cell work.

**Concrete change**

Keep a scratch buffer on `Emulator` (`scroll_scratch: Vec<Row>`) and
`clear()`/reuse it, or use a small fixed array for `n <= 8` and fall back to the
`Vec` above that (scrolling by more than a few lines is rare; `n == 1` is the
hot case).

**Effort** S. **Risk** low; the recycling order is observable only through the
`reflow_output_window_stays_bounded` test and the golden screen dumps, which
assert on content, not on allocation.

---

## 9. `Bindings::chords` / `key_for`: full scans and a sort per call

**Where** `crates/fiveed-config/src/lib.rs:395-407` (`key_for`) and `:410-438`
(`chords`, scans every chord of up to three maps and sorts per call).

**Why it is wasteful**

`chords` is O(bindings log bindings) per call and `key_for` is O(bindings) per
call, both over the whole map. With a few hundred bindings this is microseconds,
so the impact depends entirely on how often the TUI asks (once per help/status
line is fine; once per visible row per frame is not). Verify the caller before
spending effort here.

**Concrete change** (only if a caller needs it) Build a
`HashMap<(Command, map), Vec<(key, mods)>>` once in `Bindings::load` and serve
`chords`/`key_for` from it. `load` is called once at startup.

**Effort** S. **Risk** low.

---

## Quick wins (separate from the larger refactors)

Each is a small, self-contained diff with its own test coverage:

| Quick win | Where | Est. gain |
|---|---|---|
| Guard the `.gitmodules` filter query with an `.exists()` check | `process.rs:622` | 1 fewer `git` spawn per task on every repo without submodules |
| Return `Cow` from `text()`/`clean()`, short-circuit `label()`/`truncate()` | `git/lib.rs:34-61` | ~35k fewer allocations per 5000-commit refresh |
| Scan the two storage segments in `normalize_endings`, early-out on no-op | `endings.rs:65-83` | removes a full-buffer copy + scan on every save of an already-normalized file |
| First-byte skip before the KMP loop in `find_match` | `core/lib.rs:238-293` | most of the per-keystroke search time on large buffers |
| Cap `parse_into`'s token preallocation; shrink an oversized retired `Index` | `index.rs:108-111`, `:533-541` | bounds retained memory to the file actually open (requires relaxing `index.rs:734`) |
| Reuse scratch vectors in `scroll_rows` | `screen.rs:119-133` | 2 fewer allocations per scrolled line |
| `Emulator::contents()` into one pre-sized `String` instead of `Vec<String>` + join | `emulator.rs:145-150` | one allocation instead of rows+1 |

## Larger refactors (schedule only with a profile)

| Refactor | Where | Why it is bigger |
|---|---|---|
| Shared cross-task filter-override cache + merged `rev-parse` + merged `for-each-ref` | `fiveed-git` (§1) | touches the security-relevant filter path and the row parsing that four test files assert on |
| Coalesced/deferred terminal resize reflow | `fiveed-terminal` (§2) | changes when reflow runs relative to draw; golden and fuzz tests pin the output |
| Incremental re-lex instead of full re-parse per edit | `fiveed-syntax` (§3) | changes the worker's job contract; needs differential tests against `Index::parse` |
| Pattern bucket index for project scans | `fiveed-project` (§7) | must reproduce the anchoring rules of `Glob::matches` exactly |

---

## Harness- and test-bound callouts (do not over-claim these)

- **No measurements were taken.** The plan's Wave B1 line asks for "measured
  baselines", but this stream was told not to run `cargo` (shared build cache).
  Every number above is an estimate with its arithmetic shown. If a remediation
  PR wants real numbers, the commands are
  `cargo test -p fiveed-core --release -- --nocapture` style micro-benchmarks or
  a temporary `std::time::Instant` harness; there is no in-tree benchmark to run
  because the bench harness is deleted in Wave A (plan, "Settled decisions").
  **Recommendation:** after the prune, either add a couple of `#[test]`-style
  timing checks in the crates (there is precedent: `index.rs:782`, `safety.rs:375`)
  or accept that these findings stay unmeasured.
- **Existing timing assertions are loose bounds, not benchmarks.**
  `fiveed-syntax/src/index.rs:782` (`< 10s`), `:888` (`< 2s`),
  `fiveed-core/tests/safety.rs:382` (`< 2s`), `fiveed-git/tests/ops.rs:91,276,300`
  and `tests/common/mod.rs:17` (`< 10s`/`< 30s`). They guard against pathological
  blow-ups; they will not detect a 20% regression or confirm a 5× win. Do not
  cite them as evidence of improvement.
- **Frozen token digests pin `Kind` discriminants.** `fiveed-syntax/src/kind.rs:1-2`
  and `tests/golden.rs` fix the enum order and every token boundary. Any lexer
  change (including the incremental re-lex in §3) must produce byte-identical
  token streams.
- **`index.rs:715-735` asserts token capacity never shrinks**, so the
  "shrink a retired index" quick win cannot land without changing that test.
  Flag it in the remediation PR rather than working around it.
- **`index.rs:711` asserts `size_of::<Token>() == 12`** and `:780` asserts
  `size_of::<Nest>() <= 24`; the memory arithmetic in §3 depends on both.
- **`fiveed-core/src/file.rs:325-334` asserts storage capacity is unchanged
  after edits** — the gap-buffer growth heuristic is test-pinned. Not a finding
  (it is already good), just do not "optimise" it without expecting that test.
- **Git tests spawn real `git`** (`fiveed-git/tests/common/mod.rs`, `repo.rs`,
  `refs.rs`, `ops.rs`, `history.rs`). Reducing spawn count is invisible to them
  except through their wall-clock bounds, which are 10–30 s. If §1 lands, add an
  assertion on the spawn count or on rows parsed rather than relying on timing.
- **Terminal golden tests pin reflow and scroll results**
  (`fiveed-terminal/tests/cases.rs:76-84`, `tests/fuzz.rs`,
  `screen.rs:882-916`). §2 and §8 must leave `Emulator`'s output identical.
- **`MAX_QUERY_BYTES` (`fiveed-core/src/lib.rs:219`) and its test at `:898-906`**
  pin the search-table allocation cap; a `memchr`-based search must keep
  rejecting oversized queries the same way.
- **Caller evidence for §2, §4 and §9 comes from `fiveed-ui`**, which is deleted
  in Wave A. Those files are cited only to show the access pattern the code was
  written for; the TUI may call these APIs differently, which is why §9 in
  particular is marked "verify the caller".

## Considered and deliberately not flagged

- `Buffer` gap size growth (`core/lib.rs:535-540`) and the 4 KiB block
  comparison in `common_prefix`/`common_suffix` (`:174-200`) are already the
  right shape for the workload.
- `Document::persist`'s `sync_all` on the temp file and the parent directory
  (`file.rs:292-307`) is durability by design, not waste.
- `Cell` at 16 bytes (`cell.rs:39-45`) and `char_width`'s `< 0x300` fast path
  (`cell.rs:89-92`) are fine for the ASCII-dominated screen path.
- `fiveed-config`'s `Config::index` double `HashMap` (`config/lib.rs:61`,
  `:93-94`) costs one extra hash per `get`; config lookups are not hot.
- `Buffer::prev` (`core/lib.rs:421-426`) tries up to four candidates per call
  but succeeds on the first for ASCII, which is the common case.
