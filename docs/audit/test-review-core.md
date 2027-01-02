# Test review — core stream (core, syntax, project, config, gl, gfx)

Scope: `blood/pkg/fiveed.{core,syntax,project,config,gl,gfx}/tests/*.blood`.
Spec: `docs/plans/audit-pass-plan.md`, Pass 2 "Test review rubric" (a test stays only
if it can fail when the code is wrong). Source files were not touched.

## Deleted tests

| test | file | verdict | reason |
|---|---|---|---|
| a new buffer is empty and clean | core/tests/buffer_test.blood | deleted | Constructor/defaults smoke (`is_empty`, `!is_dirty`, `line_count >= 1`). The empty-buffer line count is already pinned by the flat-model fuzz checks (Model.new(b"") → line_count == 1) and the wrap tests. |
| non-ASCII bytes are word bytes and ASCII takes one byte | core/tests/text_test.blood | deleted | Duplicate: `is_word(200)` is re-asserted in the shared-primitives test; `char_len(b"a", 0) == 1` is in "char_len reads valid UTF-8 sequence lengths". |
| width measures display cells with std.text.str_width | core/tests/text_test.blood | deleted | Calls no code under test — only `std.text.str_width`. Cannot fail when fiveed.core.text is wrong. |
| a scratch document keeps its id | core/tests/file_test.blood | deleted | Accessor round-trip: `Document.scratch(7)` then `Document.id(d) == 7` / path none. |
| MAX_FILE_BYTES cap is 256 MiB and small files open and reload | core/tests/file_test.blood | deleted | Constant literal (`MAX_FILE_BYTES == 268_435_456`) plus a small open/reload smoke already covered by the reload and round-trip tests; the cap itself is never exercised. |
| reads accept the first edits at start middle and end | core/tests/file_test.blood | deleted | Duplicate of buffer edit coverage (fuzz edit models cover every position; Document edits are covered by "large files save and reload exactly" and the save tests). Assertions only re-read the inserted byte. |
| indent_columns returns bounded columns | syntax/tests/indent_test.blood | deleted | Smoke: asserts only `len <= 65_536` on empty input. The bound is properly asserted on huge input by "indentation is bounded for huge inputs". |
| index constants and empty parse are available | syntax/tests/index_test.blood | deleted | Constant literal `MAX_ENCLOSING_DEPTH == 256` plus constructor/empty-parse smoke; empty parse is exercised by the enclosing-walk test. |
| lexer constants and constructors are available | syntax/tests/lex_test.blood | deleted | Constant literal `MAX_TOKENS == 4_000_000` plus smoke (`saw_end` false, `next` is Some); duplicates "lexer honors an explicit token budget" and the kinds table tests. |
| project errors classify permission denied separately | project/tests/project_test.blood | deleted | Duplicate: `kind(PermissionDenied)`, `kind(Changed) == Other` and the Changed message literal are all asserted end-to-end in the same file (lines 138, 157–158, 583–584 of the original). |
| build loader refuses group writable sources | project/tests/project_test.blood | deleted | Duplicate of jobs_test "Build.discover refuses group-writable build scripts": same 0o660 → refused → 0o755 → ok path, stronger there (also checks error kind and resolved root). |
| trust failures stop build discovery | project/tests/project_test.blood | deleted | Duplicate of the jobs_test test of the same name: identical nested `build.sh` 0o666 discovery, same kind assertion. |
| modifier bits are defined | config/tests/bindings_test.blood | deleted | Constant literals `CONTROL/ALT/SHIFT/SUPER == 1/2/4/8` plus empty-config smoke. The app converts terminal mod bits to these symbols, so the literals are not an external contract; unbound lookups are covered by the shipped-bindings golden test. |
| budgets and value accessors are defined | config/tests/parse_test.blood | deleted | Six budget constant literals plus `Value` accessor defaults that "list members and named fields" and "string number flag accessors default on missing or wrong type" already cover. |
| paths holds its search directories | config/tests/paths_test.blood | deleted | Struct literal round-trip: `Paths { dirs }` then `p.dirs == dirs`. |

## Kept tests (per-file summary)

| file | before | after | kept | why the kept set stands |
|---|---|---|---|---|
| core/tests/buffer_test.blood | 27 | 26 | 26 | Gap-buffer invariants, model-based fuzz (two seeds + long sessions), search/anchor/undo/line-index edge cases, overflow and pathological buffers. |
| core/tests/endings_test.blood | 8 | 8 | 8 | 8192-byte window bound, binary/lone-CR detection, view remapping + single-undo normalize, mixed endings. Also removed the dead `returns_ready()` stub wrapper and three `std.test.skip` branches (test-only guard for the retired M0.0 stub) — a regression now fails instead of skipping. |
| core/tests/file_test.blood | 18 | 15 | 15 | SEC-02 mode preservation (0600 default), SEC-13 O_EXCL rename/save_new (`IoKind.Exists`, inode kept), atomic save inode swap + temp cleanup, failed-save cleanup, symlink handling, reload policy parity, byte-exact round trip, 24 MiB file, background-read discard. |
| core/tests/text_test.blood | 25 | 23 | 23 | UTF-8 decoding and hostile bytes, boundary/word stepping, display width of invalid bytes, tab stops, wrapping at word/blank/wide-char/tab/trivia-heavy/capped cases. |
| syntax/tests/indent_test.blood | 4 | 3 | 3 | Brace/paren/preprocessor column table (literal expectations), cap on huge inputs, tab + multibyte column parity. |
| syntax/tests/index_test.blood | 20 | 19 | 19 | Declaration/nest parsing, worker mirroring and lost-mirror full copy, token/nest size budget, preallocation cap, capacity release, enclosing cap, budget edge, fuzz + pathological linearity. |
| syntax/tests/kind_test.blood | 2 | 2 | 2 | Category table (independently transcribed) and absolute discriminant positions of boundary variants. |
| syntax/tests/lex_test.blood | 18 | 17 | 17 | Keyword/directive/operator/literal tables, lex errors on hostile bytes, directive flag and `defined`/`##`, include/#error payloads, `saw_end` lookahead contract, token budget edge, fuzz/pathological/golden corpus. |
| project/tests/diagnostics_test.blood | 5 | 5 | 5 | Jump-format parsing, malformed/empty rejection, Windows paths/column defaults, severity + sub-diagnostic flag, random/hostile line fuzz. |
| project/tests/jobs_test.blood | 15 | 15 | 15 | Host-mode opt-in only on literal `1`, argv contract, Build.discover precedence/missing, spawn error naming, SEC-14 trust re-check at spawn, duplicate trust tests kept here (stronger copies), stop/escalate/grandchild/reap. |
| project/tests/project_test.blood | 21 | 18 | 18 | Discovery filters + approval, scan limits, oversize refusal, recheck on grow, glob linearity, hostile patterns, symlink/ACL/group-write trust, NUL path fail-closed, canonical reprint. |
| project/tests/reprint_test.blood | 4 | 4 | 4 | Shipped-layout golden, minimal project + control-character escaping, hostile fixture name round trip, seeded fuzz. |
| config/tests/bindings_test.blood | 12 | 11 | 11 | Fallback chain table, chord lookup, Kitty shift regression, duplicate last-wins, `Command` → SUPER, warning/skip on bad entries, shipped bindings golden + no Control/Alt chords, all `keys_space_*` maps, SEC-06 large-set lookup. |
| config/tests/commands_test.blood | 1 | 1 | 1 | Generated command table integrity (non-empty names/descriptions, save → `Command.Save`). |
| config/tests/parse_test.blood | 20 | 19 | 19 | Cyclic-ref O(1) lookup, assignment/value/list/word/nesting budgets, list members/fields, escapes/hex/negative, duplicates last-wins, accessor defaults, colour palette cycling, 1-based error lines, Unicode whitespace, comments, golden parse tree, fuzz + extreme inputs. |
| config/tests/paths_test.blood | 9 | 8 | 8 | User dir precedence (user > XDG > HOME, relative XDG ignored), discover order, first-existing find, missing/oversize/non-UTF-8/parse-failure errors. |
| gl/tests/gl_test.blood | 5 | 5 | 5 | Kept as instructed: the four EGL-guarded tests (open + wipe/row/left render bands) are the only coverage of the GL renderer; "open rejects zero and absurd sizes" pins the SEC-11 size clamp. |
| gfx/tests/gfx_test.blood | 5 | 5 | 5 | Escape-byte contract (`at`/`back`), SEC-08 reply framing (`reply_ok`), SEC-11 pbuffer clamp. |

## Borderline keeps

- core/endings "newline bytes follow the ending": two-variant literal mapping, but it
  is the byte contract used by `editor.blood` when inserting a newline; kept.
- syntax/index "tokens stay small enough for huge files" (`size_of<Token>() == 12`) and
  "delimiter heavy sources are bounded and compact" (`size_of<Nest>() <= 24`): struct
  size literals kept as memory-budget regression guards for huge files.
- syntax/kind "boundary variants sit at their discriminant positions": overlaps the
  kind-table test's index round-trip, but pins variant identity at absolute
  discriminants even if enum and table were reordered together.
- core/file "fs wiring: read_disk refuses a missing file under MemFs": overlaps one
  line of "background read applies like reload", but is the dedicated missing-file
  error path for `read_disk`.
- core/text "wrapped row count matches the reference split": word wrap again at a
  different width; kept for the exact-fit width-6 boundary.
- project "acl write xattr is refused when supported": no-op when `setfacl` is absent,
  but it is the only integration check of the xattr branch (the byte-level ACL parser
  test covers the format).
- gl "gl: open context": EGL-guarded like the render tests; asserts shader attribute
  and uniform locations resolve.

## Counts before / after

| package | before | after | deleted |
|---|---|---|---|
| fiveed.core | 78 | 72 | 6 |
| fiveed.syntax | 44 | 41 | 3 |
| fiveed.project | 45 | 42 | 3 |
| fiveed.config | 42 | 39 | 3 |
| fiveed.gl | 5 | 5 | 0 |
| fiveed.gfx | 5 | 5 | 0 |
| total | 219 | 204 | 15 |

## Patterns found

1. Constructor/accessor round-trips (4 deletions): `Document.scratch(7).id == 7`,
   `Paths { dirs }.dirs == dirs`, `Buffer.new` defaults, `Index.new` emptiness. All
   restate the literal that was just constructed.
2. Constant literals bundled with a smoke assertion (5 deletions): `MAX_FILE_BYTES`,
   `MAX_ENCLOSING_DEPTH`, `MAX_TOKENS`, the six config budgets, and the four modifier
   bits. The smoke half (`is_err`-free parse, `Some`, `len <= cap`) never failed when
   the code was wrong; the literal half pins a `pub const` value, which the rubric
   sends to deletion.
3. Duplicate end-to-end trust tests: the Build trust checks existed twice
   (project_test + jobs_test), with the project_test copies strictly weaker; the
   `ProjectError.kind`/`message` classifier test repeated assertions already made by
   the end-to-end tests in the same file. Kept the stronger/named copies in jobs_test.
4. Stale M0.0 stub guards: endings_test still carried a `returns_ready()` wrapper and
   three `std.test.skip` branches after `set_returns` landed. Removed so a regression
   fails instead of skipping.
5. A test of the stdlib, not the package: text_test asserted `std.text.str_width`
   values directly and never called fiveed code.
6. The rest of the suite is already strong: fuzz/parity models, golden fixtures,
   hostile bytes, caps, and trust re-checks dominate. 204 of 219 tests kept.
