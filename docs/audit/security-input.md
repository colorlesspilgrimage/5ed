> **Historical record (point-in-time).** This audit was written before the TUI pivot removed the graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`); references to them describe the former tree. See [README](../../README.md) and [docs](../README.md) for the current tree.

# Security audit — input, parser and UI display paths (residual pass)

Scope: `fiveed-terminal` (parser/emulator/screen/input/watch), `fiveed-config`
(config/theme/bindings/project references), `fiveed-syntax` (lexer/index),
`fiveed-core` (buffers/file loading), `fiveed-project` (diagnostics and
project-file parsing), and `fiveed-ui` (search/replace, wrapping, rendering,
listers/labels/menus/start screen). Read-only source review of the current
tree; process spawning, filesystem policy, packaging, CI, dependencies and
`unsafe` blocks were left to the separate workstream.

Method: reviewed SEC-01..SEC-26 and the Round 3/4 follow-ups against the
current source; traced untrusted inputs (file bytes, repository text, config
and theme files, terminal escape streams, build/agent output) into every
input-driven allocation, scan and draw path; checked bounds/overflow/indexing
and control-character handling. Existing deterministic fuzz tests were run as
a sanity check (`cargo test -p fiveed-terminal --test fuzz --locked` and
`cargo test -p fiveed-config --test fuzz --locked`, both passing).

Severity is impact on the threat model in `HARDENING_PLAN.md` (untrusted
files/configs/themes/repositories/terminal output must not panic, hang,
amplify memory or inject controls into the editor UI).

## Prioritized findings

### IN-01 — High — `fiveed-ui` giant single-line rendering still scans the whole line every frame

Files:
- `crates/fiveed-ui/src/draw/panes.rs:309-322` (plain-row fast path)
- `crates/fiveed-ui/src/draw/panes.rs:103-115, 381-392` (horizontal offset + slow draw loop)
- `crates/fiveed-ui/src/wrap.rs:274-277, 294-300, 350-356, 406-429` (unwrapped/capped rows and `cells`)

Input / impact:
A code file (wrapping is off by default for code, `editor.rs:171` +
`wrap.rs:33-43`) containing one multi-megabyte line with no newline:
1. With the cursor at the end of the line, `editing::column` caps its scan but
   then approximates the remaining columns (`editing.rs:261-267`), producing a
   huge `visual_col`; `keep_visible` sets `pane.left` near that value
   (`panes.rs:114`). The slow draw path then iterates `shape.cells(&vrow)` from
   the *start* of the line, discarding cells while `at < pane.left`
   (`panes.rs:381-392`, `wrap.rs:406-429`). A 10–100 MB line therefore costs
   O(line length) per frame.
2. On a non-active visible line (`plain_row == true`), `b.slice(vrow.skip..vrow.end)`
   (`panes.rs:318`) covers the whole line, and `all.is_ascii()` and
   `all.contains(&b'\t')` (`panes.rs:320`) scan it completely every frame. If
   the gap is inside the line, `Buffer::slice` allocates a full copy of the
   line on every frame (`fiveed-core/src/lib.rs:367-382`).
3. The capped final row of a huge wrapped line (`wrap.rs:294-300, 350-356`)
   also ends at `range.end`, so the same whole-line scan applies.

Impact: trivial malicious file (multi-MB single line) freezes the UI on normal
navigation (e.g. `End`), and repeated per-frame full-line scans/copies make
the process unresponsive.

Concrete fix:
- In `panes.rs`, never slice or scan beyond the visible window: for the
  plain-row check inspect only the bytes needed to fill `cols` cells (or a
  bounded `MAX_ROW_SCAN` window starting at the visible byte), and only use the
  fast path if that bounded prefix is ASCII/tab-free; otherwise fall back to
  the cell loop.
- Make `Shape::cells` start at a byte position derived from `pane.left` (or
  cap its iteration with a bounded lookahead) instead of walking from
  `row.skip`; add a byte-offset/column mapping that does not require scanning
  from line start. Alternatively cap `pane.left`/horizontal-scroll scans and
  treat beyond-cap columns with the existing approximation without iterating
  the skipped prefix.
- Do not let the capped wrap row cover the whole line for plain-row drawing;
  clamp the drawn prefix to `MAX_ROW_SCAN`/visible width.

Suggested regression test:
- UI fuzz test with a code buffer of 1 MiB of `'x'` (no newline), `wrap =
  Some(false)`, pane width ~32: (a) cursor at `len`, (b) cursor on a second
  short line so the giant line is a non-active visible row. Call the draw path
  (or the extracted row/visible-range helpers) with a timeout (e.g. < 250 ms)
  and assert a bounded amount of scanned bytes/renderer calls (add an
  instrumented helper if needed). Also cover the capped final wrap row.

### IN-02 — High — `replace_all` builds unbounded edit/change lists and uses naive substring search

File: `crates/fiveed-ui/src/replace.rs:35-65` (`replace_all`), called from
`replace_activate` at `replace.rs:225-234`; query sources at `replace.rs:90-100`.

Input / impact:
`replace_all` scans the complete selected range/buffer (or all buffers) with
`data[offset..].windows(needle.len()).position(...)` (`replace.rs:48-50`) and
pushes one `Edit` per match into an unbounded `Vec` (`replace.rs:52-58`).
- A 10 MB file of a single byte and needle `"a"` produces ~10 million `Edit`s
  (`Edit` is a range plus slice, ~32 bytes) plus per-edit old-byte `Vec`s in
  `Buffer::edit_in_group`/undo history (`fiveed-core/src/lib.rs:641-655`),
  causing hundreds of MB to GB of allocation and a long event-loop stall.
- `AllBuffers` multiplies this across every open buffer.
- `.windows(needle.len())` compares `needle.len()` bytes at each position
  (naive O(n·m)); with an 8 KiB typed query or a huge selection/identifier
  query this is another CPU amplification. `start_replace` accepts selection/
  identifier queries of arbitrary length (the 8 KiB query cap only applies to
  typed replacement input, not the initial selection/identifier query).

Concrete fix:
- Cap replacements per invocation (e.g. 100,000) and stop with a clear
  “replacement limit reached” message; use fallible `try_reserve` for the edit
  vector and/or apply in bounded batches so a failed allocation does not abort
  the process.
- Use the linear KMP/`Buffer::find` path (or a single-pass streaming matcher)
  instead of `.windows().position`, and cap the initial selection/identifier
  query length or handle it without a full-file copy.

Suggested regression test:
- `replace_all` on 1 MiB of `'a'` replacing `"a"` with `""` stops at the cap
  (assert replacement count and remaining text), finishes under a short time
  budget, and does not allocate/copy unboundedly. Add a long-needle case
  (e.g. 8 KiB needle missing a final byte in a 1 MiB buffer) asserting bounded
  time and correct result.

### IN-03 — High — Deeply nested scopes make `markers::scopes` collect/render the whole nesting chain every frame

Files:
- `crates/fiveed-syntax/src/index.rs:50-55, 251-266` (`MAX_NESTS = 500_000`,
  unbounded `enclosing` parent walk)
- `crates/fiveed-ui/src/draw/markers.rs:31-59` (`scopes`)
- `crates/fiveed-ui/src/palette.rs:128-139` (`back_cycle`/`text_cycle` per depth)

Input / impact:
A C/C++ file of the form `"{".repeat(250_000) + "x" + "}".repeat(250_000)`
(~500 KB; even smaller with parentheses) parses to ~250k `Nest` entries
(within `MAX_NESTS`). With the cursor inside the nesting, `Index::enclosing`
walks every parent (`index.rs:251-266`), and `markers::scopes` does
`f.syntax.enclosing(v.cursor).collect::<Vec<_>>()` with no cap
(`markers.rs:33`). The loop then performs one `palette.back_cycle(depth)` +
`r.rect` per brace (250k draw calls) and/or inserts ~500k entries into the
matching `HashMap` for parentheses per frame. Existing fuzzers only exercise
`.take(64)` on `enclosing` (`fiveed-syntax/tests/fuzz.rs`), so the UI caller
is untested for this.

Impact: opening/moving the cursor inside a hostile nested source freezes the
editor and allocates tens of MB per frame; the same unbounded `enclosing`
iterator is also a hazard for other future callers.

Concrete fix:
- Bound the nesting depth consumed by the UI (e.g. `MAX_SCOPE_DEPTH = 64` or
  256); in `markers::scopes` use `enclosing(v.cursor).take(MAX_SCOPE_DEPTH)`
  (or have `enclosing` itself stop after a documented limit) and skip
  rectangle/HashMap work beyond it.
- Consider lowering/ documenting the cap on `MAX_NESTS` or keeping index
  construction bounded while guaranteeing linear bounded UI queries.

Suggested regression test:
- UI marker test using `Index::parse` on 20k/100k nested `{`...`}` and `(`...`)`
  with cursor at the inner position, asserting `scopes` returns/executes at
  most `MAX_SCOPE_DEPTH` nest iterations/rects under a tight time bound.
- Syntax test asserting a bounded iterator helper returns at most the cap for
  nested input.

### IN-04 — High — Config/theme parser has no value/list-element budget; tiny files amplify into ~100 MB retained allocations

Files:
- `crates/fiveed-config/src/lib.rs:58-80, 208-228` (`Config::parse`, `Parser::value`)
- `crates/fiveed-ui/src/themes.rs:12-15, 59-74, 88-110, 178-194`
  (4 MiB per theme, 512 files, assignments checked only after parse)

Input / impact:
`Value::List` is built with an unbounded `Vec` and recursive `fields.push(...)`
(`lib.rs:212-228`). Only top-level assignments are capped (`MAX_ASSIGNMENTS =
65,536`; themes additionally check 4,096 *after* `Config::parse` returned).
A valid 4 MiB theme containing one assignment such as
`defcolor_back = {0,0,0,...};` holds ~2 million elements; each
`(Option<String>, Value)` element is ~56 bytes, so the parsed `Config`
retains >100 MiB from a 4 MiB file. `Themes::folder` keeps up to 512 parsed
configs in `themes.entries` (`themes.rs:186-194`); a themes directory of such
files (or repeated hot-directory loads) can exhaust memory at startup. The
same amplification affects config/bindings files and `project.5ed` (project
commands/load paths are lists read through the same parser).

Impact: startup or loading a hostile theme/config triggers large retained
allocations and allocator/CPU work; multiple files can OOM the editor before
any palette selection happens.

Concrete fix:
- Add a total parsed-value/node budget to `Config::parse` (e.g. max 262k
  values/fields across all assignments and nested lists) and/or a per-list
  element cap, returning a clean parse error; decrement the budget in
  `Parser::value` for every scalar/list field.
- Optionally add aggregate theme-file byte/setting budgets in
  `Themes::folder` in addition to the per-file and file-count caps.
- Document the caps in the error messages.

Suggested regression test:
- `fiveed-config` fuzz test parsing a 4 MiB flat list (and nested list) asserts
  `Err`/bounded value count without allocating the whole list, with a time/memory
  smoke budget.
- `fiveed-ui` theme test with a syntactically valid huge-list theme asserts it
  is rejected before insertion into `themes.entries`.

### IN-05 — Medium — Long identifier/selection queries drive unbounded scans and quadratic location search

Files:
- `crates/fiveed-ui/src/replace.rs:23-34` (`File::identifier`, no scan cap)
- `crates/fiveed-ui/src/navigation.rs:111-180` (`find_matches`), query sources
  `navigation.rs:192-203`
- `crates/fiveed-ui/src/commands.rs:510-525` (identifier search)
- `crates/fiveed-core/src/lib.rs:433-438` (`prefix_table` allocation per
  `Buffer::find` query)

Input / impact:
- `File::identifier` walks backwards/forwards over word bytes with no
  `MAX_SCAN`; a file containing one huge alphanumeric token makes identifier
  motion/search/replace start scan the entire token on the event thread.
- `collect_locations` accepts `LocationQuery::Selection` (arbitrary selected
  length) and `LocationQuery::Identifier` (arbitrary token length).
  `find_matches` computes `span = CHUNK.max(qlen)` and `step = span - (qlen-1)`
  (`navigation.rs:135-139`); when `qlen >= 64 KiB`, `step == 1`, so each outer
  iteration slices `qlen` bytes and advances one byte, giving O((n-qlen)·qlen)
  byte comparisons/copies. Even for smaller queries it compares
  `slice == query` at every offset (naive O(n·qlen)).
- A huge selection/identifier query also reaches `Buffer::find` via replace
  (`replace.rs:127-139`), which allocates `prefix_table(query)` (8 bytes per
  query byte) and a reversed pattern/table for reverse searches.

Impact: a large untrusted file plus a normal “search selection”/“replace
selection” or identifier command can pin the UI for seconds/minutes or
allocate large temporary buffers.

Concrete fix:
- Cap identifier scanning (e.g. `MAX_IDENT_SCAN = 64 KiB` like other scans) and
  cap or reject selection/identifier location queries above the existing query
  limit (e.g. 8 KiB), reporting a clean message.
- Replace the windows comparison in `find_matches` with a linear KMP/rope
  search (reuse `Buffer::find` or an overlap-safe chunked KMP) and avoid
  copying the full query per step; use `try_reserve` for prefix tables or cap
  query length before allocating.

Suggested regression test:
- Add a large single-word buffer and assert `identifier` / `SearchIdentifier`
  work is bounded and cursor remains in bounds.
- `collect_locations` with a 200 KiB selection query over a 10 MiB buffer
  finishes within a tight budget (or is rejected by the cap) and returns the
  same matches as a small equivalent case.

### IN-06 — Medium — Terminal reflow can amplify retained scrollback into millions of rows on resize

Files:
- `crates/fiveed-terminal/src/screen.rs:457-528` (`resize`),
  `screen.rs:533-662` (`reflow_main`), `screen.rs:676-687` (`take_row`)
- `crates/fiveed-terminal/src/emulator.rs:12-13`
  (`MAX_COLS = 1024`, `MAX_ROWS = 512`)
- `crates/fiveed-terminal/src/lib.rs:123` (scrollback 5000)

Input / impact:
`reflow_main` drains all scrollback + screen rows into `sources` and builds a
new `out: Vec<Row>` for the complete reflowed content *before* trimming to
`sb_max`/`rows` (`screen.rs:649-656`). A hostile program can fill the 5000-row
scrollback with full-width non-blank lines (e.g. 1023 `x` characters + CRLF at
1024 columns; ~5 MB of terminal output). When the pane is then narrowed (small
split/window, down to 2 columns via `Terminal::resize`), each source row
expands to ~512 rows: ~2.8 million allocated `Row`s (~200 MB+ plus per-row
`Vec` allocations) are built and then almost all discarded. `take_row` also
rejects the old wide rows when their capacity exceeds the new small limit
(`screen.rs:676-687`), forcing a fresh allocation per output row.

Impact: a narrow resize after hostile terminal output causes a large memory
spike/OOM and multi-second UI stall; no existing terminal fuzz test covers
large scrollback × shrink-width reflow.

Concrete fix:
- Bound reflow output by a fixed budget (e.g. cap total `out` rows at
  `rows + sb_max` plus a small margin, or cap cells processed per resize) and
  drop/truncate oldest lines while producing output rather than materialising
  all rows first.
- Reuse/recycle row allocations (adjust `take_row` to reuse capacity or
  resize) and consider charging/limiting reflow work.

Suggested regression test:
- Terminal fuzz/unit test: create a scrollback of 5000 full-width rows at e.g.
  256–1024 columns (or directly via process output), then `resize(rows, 2)` and
  assert elapsed time and resulting row/scrollback counts stay within caps and
  no huge temporary allocation occurs (e.g. test helper exposing reflow row
  count or a process-level memory/time bound).

### IN-07 — Medium — Scope commands collect an unbounded lexer token stream for large unindexed code buffers

Files:
- `crates/fiveed-ui/src/code.rs:9-16` (`File::tokens` uses unbounded
  `Lexer::new(&self.doc.buffer.bytes()).collect()`)
- `crates/fiveed-ui/src/code.rs:18-95` (`scope`)
- `crates/fiveed-core/src/lib.rs:367-390` (`Buffer::bytes` may copy the whole
  buffer when the gap splits it)
- `crates/fiveed-ui/src/code.rs:237-243` (`indents_of` allocates one entry per
  line with no line budget; related large-line-count worker path)

Input / impact:
`File::tokens()` is used by `scope()` whenever the background index is not yet
at the current revision (e.g. immediately after opening/editing a large code
file). It copies the whole buffer via `bytes()` when a gap is present and
collects every token from the lexer without `MAX_TOKENS` / byte bounds. On a
100 MB pathological code file (e.g. many one-byte `(`, `;`, identifiers)
selecting/deleting a scope or auto-indenting a small file list can allocate a
huge token vector (millions of 12-byte `Token`s) and stall the event thread.
`indents_of` (worker) similarly emits one indent entry per line with no
`MAX_LINES` budget when virtual whitespace is enabled on a line-heavy file.

Impact: memory/CPU DoS on large untrusted code files for normal scope commands
or large-file indentation.

Concrete fix:
- Make `File::tokens` bounded/fallible or only use it when the worker index is
  available; for scope operations parse only a bounded prefix/budget (similar
  to `MAX_SYNC_INDENT_BYTES` / syntax `MAX_TOKENS`) and return a clean error or
  rely on the background index. Avoid copying the buffer by using existing
  `Index` when indexed.
- Add a line/cells budget to `indents_of`/`layout_from_tokens` (e.g. stop at a
  cap and mark truncated, or only compute visible lines) and use fallible
  reserve for the per-line output.

Suggested regression test:
- UI test with a large unindexed code buffer (e.g. 20 MB of `(`/`a;`), invoke
  scope select/delete and assert bounded time/memory; verify the index stays
  consistent. Worker test for a 1M-empty-line buffer with virtual whitespace
  enabled asserts bounded indent vector size.

### IN-08 — Medium — Lister row text from config-derived agent/project names is sanitized but not length-bounded per frame

Files:
- `crates/fiveed-ui/src/menus.rs:57-84` (`matched_runs_parts` lowercases full
  text), `menus.rs:1085-1089` (deck lister row), `menus.rs:1251-1252` (plain
  lister row)
- `crates/fiveed-ui/src/query.rs:378-399` (`project_choices`, `agent_choices`)
- `crates/fiveed-terminal/src/lib.rs:42-88` (`Agent::configured` name from config)
- `crates/fiveed-project/src/lib.rs:304-315` (project command names from config
  field keys)
- `crates/fiveed-config/src/lib.rs:167-178` (`Parser::word` has no length cap)

Input / impact:
Agent names and project command names come from config field names/words that
can be megabytes long within the 4 MiB config/theme/project limit. Listers
copy them unbounded into `Choice.text` (`query.rs:394-396`; project choices
`text: name.into()`), and each frame `clean_controls(&row.text)` plus
`matched_runs_parts` (`text.to_lowercase()`) scans/allocates the full multi-MB
string even though the renderer clips at the row width. Opening the agent or
project-command lister (or having one selected row) therefore causes
per-frame multi-MB allocations and CPU. The theme lister is already bounded by
filesystem filename limits; these config-derived names are not.

Concrete fix:
- Bound and sanitize labels at creation: `clean_limited(&name, 1024)` (and/or
  cap identifier/name length in `Config::parse` / agent/project loaders).
- In `menus.rs`, avoid lowercasing/allocating unbounded row text per frame;
  cache cleaned/truncated labels in `Menu`/`Choice` or limit `row_text` size
  before matching.
- Add the same bound for any other config-derived lister text.

Suggested regression test:
- UI test with an agent definition/project command whose name is `"x".repeat(4
  MiB)`; open the respective lister, assert the row text is <= ~1 KiB, contains
  no controls, and a draw/menu build stays under a tight time budget.

### IN-09 — Low/Medium — `theme_log` writes raw untrusted theme/config paths to stderr

File: `crates/fiveed-ui/src/themes.rs:155-158` (`eprintln!("5ed theme: {msg}")`),
called from `themes.rs:175,191,211,239,343` with `path.display()` and config
strings (`default_theme_name` / error text).

Input / impact:
Theme filenames and `default_theme_name` are untrusted strings that may contain
ESC/C1/OSC control characters. `theme_log` already sends the message to the
UI message buffer (`log_to_messages`, which strips controls), but then prints
the unsanitized string to stderr. When the editor is launched from a terminal,
a crafted theme path/name can emit terminal escape sequences (title changes,
OSC 52 clipboard writes, cursor/colour tricks) outside the editor's UI, and
also makes stderr output inconsistent with the hardened UI paths.

Concrete fix:
- Build one sanitized message (e.g. `clean_limited(&clean_multiline(msg),
  4096)` or a control-free stderr variant) and use it for both
  `log_to_messages` and `eprintln!`; strip newlines/ESC for stderr or replace
  them with visible escapes.

Suggested regression test:
- Extract a pure `theme_log_text(msg)` helper and assert it removes all
  `char::is_control` characters/escape sequences and caps length; call with
  `path`/`default_theme_name` containing ESC/C1/OSC bytes.

### IN-10 — Low/Medium (residual) — Core file loading still has no size cap for manually opened files

Files: `crates/fiveed-core/src/file.rs:52-80` (`read_disk`/`read`),
`file.rs:168-181` (`Document::open`), `file.rs:73-75`
(`try_reserve_exact` + `read_to_end`).

Input / impact:
`read` trusts the file metadata length and does
`try_reserve_exact(len + slack)` followed by `read_to_end` with no maximum.
On Linux overcommit a huge sparse regular file (e.g. multi-GB metadata, or a
fast-growing file) can pass `try_reserve_exact` and then be faulted/read into
memory until OOM or a very long stall. Project auto-open has per-file 16 MiB /
aggregate 128 MiB limits (`fiveed-ui/src/files.rs:230-243`), but manual open
and the reload path do not. The prior “rejects huge sparse reserves via
try_reserve” protection is not sufficient under overcommit.

Concrete fix:
- Add a configurable/default maximum open size (e.g. 256 MiB–1 GiB) and read
  with `File::take(limit + 1)` (as config/project already do) returning a clean
  “file too large” error; optionally allow an explicit override. Apply to
  `read`, `read_disk`, reload, and the background reader.

Suggested regression test:
- Create a sparse file with metadata length above the cap (skip if filesystem
  does not support sparse files), assert `Document::open`/`read_disk` fails
  cleanly without reading the body and within a short timeout; also test a
  normal file under the cap still opens/reloads.

## Verified protections (still holding in this tree)

- **Terminal parser/emulator:** CSI/ESC parameter limits, work budget
  (`process` drops input cleanly on exhaustion), REP/CHT/CBT/scroll/erase
  bounds, UTF-8 minimum-code-point validation and C0/C1 reuse rejection, OSC
  title filtering and bounded string buffer, OSC 52/8 ignored, mouse
  saturating arithmetic, grid clamps `MAX_COLS=1024`/`MAX_ROWS=512`,
  selection/line-id bounds, scrollback and input queue caps. `watch.rs` keeps
  `NOFOLLOW|NONBLOCK` regular-file checks, depth/dir/pending/scan budgets and
  reports truncation. Existing terminal fuzz tests passed.
- **Config/bindings:** bounded 4 MiB file read (`take`), depth limit 64,
  65,536-assignment cap, O(1) lookup index, 64 reference/palette hop limit,
  cycle termination; bindings keycaps sanitized/bounded in chrome; existing
  config fuzz tests passed.
- **Syntax/index:** lexer byte bounds/UTF-8-safe token ranges, `MAX_TOKENS`,
  `MAX_NESTS`, `MAX_SYMBOLS`, `MAX_SYMBOL_BYTES`, fallible growth and compact
  `NestClose`; no panic found in lexer/index paths.
- **Core:** edit validation (ordered/non-overlapping/in-bounds ranges), gap
  buffer line index, KMP-based `Buffer::find`, reload diff prefix/suffix
  bounds, CRLF normalization bounds, file read uses `O_NONBLOCK`, rejects
  non-regular files and rechecks stamp/len after read; saves use
  `NOFOLLOW|NONBLOCK` rechecks, atomic temp file and no-clobber new-file
  persist.
- **UI search/replace/wrap:** typed query/replace/open/git prompt fields are
  capped at 8 KiB on character boundaries; wrap rows capped at 8192 and
  row/indent/column scans capped (the rendering residual is IN-01); label/
  lister/status control filtering via `clean_controls`, `clean_limited`,
  `clean_lines`, `clean_multiline` is in place; `menu` Unicode case-fold guard
  from SEC-12 holds; start-screen git log has 1 MiB/timeout bounds and
  recents parsing has byte/line/path caps; theme/recents reads use
  `O_NONBLOCK|O_NOFOLLOW` + regular-file checks; palette colour cycles capped
  at 1024; git row labels are sanitized/escaped and truncated at 4096 and
  diff/log lines are cleaned/capped; build-panel output uses `display_line`
  (4 KiB + control stripping) and caps rows; IME and normal key text reject
  control characters in `fiveed-app/src/main.rs:465-468, 494-498, 692-694`.
- **Renderer (reviewed for input-driven text paths only):** glyph buffer
  bounds check, atlas placement retry/miss cache prevents recursion, missing
  glyphs advance, text drawing clips by visible right edge; unsafe block
  review remains with the other workstream.

## Residual limitations / not fully covered

- Unicode `char::is_control` filters only Cc (and C0/C1 in terminals); Unicode
  format/bidi controls (e.g. U+202E RLO, isolates) are not stripped from
  labels, commit subjects, terminal cells or theme/agent names. This is a
  display-spoofing residual rather than terminal-control injection; escaping
  Cf characters in untrusted labels would be a defence-in-depth improvement.
- Git panel list sizes are bounded only indirectly by the 16 MiB git output
  cap (`fiveed-git/src/process.rs:434-437`); a hostile repository with very
  many files/refs can still produce large `Snapshot` row lists and per-refresh
  lowercasing/filtering work. Likewise the open lister filters up to 50k
  entries with a query of up to 8192 bytes on every keystroke
  (`open.rs:174-206`), which is bounded but still potentially expensive on a
  huge directory.
- Clipboard collection mode (`clipboard.rs:144-145, 341-342`) keeps collected
  one-line labels in an unbounded Vec for the duration of an explicit
  collection session; history itself is capped at 64 entries / 16 MiB except
  for the newest (top) entry, which is necessarily the copied buffer.
- The start-screen recents file remains user-writable and can point at
  arbitrary readable directories (existing residual from SECURITY_AUDIT); opening
  still requires user selection/confirmation.
- Manual huge-file open (IN-10), git hooks/config for explicit write actions,
  FreeType/GL/Wayland driver behaviour, dependency advisories and
  coverage-guided/sanitizer fuzzing were not re-checked (offline/headless
  constraints; dependency/process/unsafe scope owned by the parallel
  workstream).
