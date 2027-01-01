# Feature-overlap audit — surviving 5ed core crates (Wave B3)

Scope: `crates/fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`,
`fiveed-syntax`, `fiveed-terminal`. Read-only. No builds were run; every claim
below is from reading the source.

Evidence basis: this branch (`feat/audit-overlap`) is cut from the pre-prune
tree (`039af07`), so `fiveed-ui` / `fiveed-app` / `fiveed-render` /
`fiveed-platform` still exist here. They were **not** audited; they were used
only to answer one question that cannot be answered inside the six crates —
"who consumes this API today?". Where a finding says *only the deleted GUI uses
X*, that means: zero call sites in the six surviving crates, call sites only in
`crates/fiveed-ui` / `crates/fiveed-app`. After Wave A lands those consumers
are gone, so such an API is dead in-tree but may still be TUI-reusable.

Ranked summary (impact × confidence; effort S < 1h, M ≈ half day, L > day):

| # | Finding | Type | Effort | Risk |
| --- | --- | --- | --- | --- |
| F1 | 252-command registry with no executor; ~38 GUI-only commands | dead / GUI-tied | M | M |
| F2 | Three copies of the Flatpak host-escape policy | duplicate | S | S |
| F3 | Core has a second, parallel edit mechanism (`Operation::Returns`) | duplicate | M | M |
| F4 | Two revert implementations with different semantics | duplicate, divergent | S | S |
| F5 | Syntax indentation is a dangling callback (impl deleted with GUI) | dead hook | S | S |
| F6 | Git has two "run write + summarize" helpers | duplicate | S | S |
| F7 | Four overlapping document-reload entry points | redundant API | S/M | S |
| F8 | Two patch-selection mechanisms over the same diff text | duplicate | M | M |
| F9 | `Anchor` and `View` both track positions across edits | two mechanisms | none | – |
| F10 | Two public paths to selected terminal text | redundant API | S | S |
| F11 | Label bounding + input size caps re-implemented per crate | duplicate | M | S |
| F12 | `Change` forwards three `Status` predicates | redundant API | S | S |
| F13 | Four git action enums; branch ops split across two of them | split taxonomy | M | M |
| F14 | Modules/APIs alive only for the deleted GUI | dead in-tree | – | – |
| F15 | Cell attribute constants without accessors | incomplete API | S | S |
| F16 | Public API with zero callers repo-wide | dead code | S | S |

---

## F1. The config crate ships a full command vocabulary nothing can execute

**Evidence**
- `crates/fiveed-config/data/commands.tsv:1-252` — 252 commands; `build.rs:41-50`
  turns each row into a `Command` variant plus a `COMMANDS` entry.
- `crates/fiveed-config/src/lib.rs:25-30` — `Entry { id, name, interactive, description }`.
  `interactive` and `description` exist for a lister / key-hint row.
- `crates/fiveed-config/src/lib.rs:339-347` — `Bindings::load` maps binding names
  to `Command` ids and pushes an *error* for any unknown name.
- GUI-only commands, e.g. `commands.tsv:77` `increase_face_size`,
  `:111` `mouse_wheel_scroll`, `:30` `click_set_cursor`, `:148` `open_panel_hsplit`,
  `:72` `hide_filebar`, `:223` `theme_lister`, `:227` `toggle_fps_meter`,
  `:228` `toggle_fullscreen`, `:229` `toggle_highlight_enclosing_scopes`,
  `:231` `toggle_line_numbers`, `:243` `word_complete_drop_down`,
  `:2` `agent_copy_screen`. A keyword sweep of the table
  (`face_size|fps_meter|fullscreen|theme_lister|mouse_wheel|click_set|panel_hsplit|filebar|scrollbar|highlight_enclosing|paren_matching|word_complete|virtual_whitespace|show_whitespace|toggle_line_wrap|toggle_line_numbers|highlight_line_at_cursor|notepad_like|clipboard_collection|copy_screen|clear_all_themes|load_theme|toggle_mouse|suppress_mouse|allow_mouse`) matches 38 rows.

**What overlaps.** The command table is the *vocabulary* of the deleted GUI's
command set (it is a port of the reference editor's `command` enum). No crate in
the surviving six executes any `Command`; the mapping is only consumed by the
deleted `fiveed-ui`/`fiveed-app`. `Entry.description`/`interactive` and the
`description` field of `commands.tsv` have no consumer at all once the command
lister and the key-hint row are gone.

**Recommendation.** Keep the table (a TUI needs bindings and a command lister),
but in Wave D split it: drop the ~38 GUI-only rows, or keep them and mark them
`gui_only` so the TUI lister can hide them. Do not delete rows without also
editing `ship_files/bindings.5ed` — `Bindings::load` reports an error per unknown
name (`lib.rs:343-347`), so a pruned table plus an unpruned bindings file turns
into a load-error storm at startup.

**Risk / effort.** M effort, M risk (shipped bindings file must move in lockstep;
golden tests under `crates/fiveed-config/tests/` read the table).

**Reuse.** Table + `Bindings::load/resolve` are TUI-reusable. `interactive`,
`description`, and the GUI command rows are tied to the deleted GUI.

---

## F2. Three copies of the Flatpak host-escape policy

**Evidence**
- `crates/fiveed-project/src/jobs.rs:139-141` `pub fn host_mode`, re-exported at
  `crates/fiveed-project/src/lib.rs:8`.
- `crates/fiveed-terminal/src/lib.rs:159-161` `fn host_mode` (private copy).
- `crates/fiveed-git/src/process.rs:212-214` `pub(crate) fn host_mode`.
- The env probing is triplicated too: `jobs.rs:99-103`, `terminal/src/lib.rs:116-120`,
  `process.rs:736-740` (each reads `FIVEED_HOST_COMMANDS`, `FLATPAK_ID`, `/.flatpak-info`).
- The wrapper argv is written three times: `jobs.rs:72-88` (`--directory=`),
  `terminal/src/lib.rs:121-127` (`setsid`), `process.rs:222-229` (`--env=`).

**What overlaps.** One policy — "inside Flatpak, escape to the host only with an
explicit opt-in" — implemented three times in three crates, with three test
suites asserting it (`jobs.rs` tests, `terminal/src/lib.rs:598-617`,
`process.rs:1038-1048`). `process.rs:210-211` even says "Matching the project and
terminal agents keeps a sandboxed Flatpak build from silently escaping" — the
duplication is deliberate but unenforced. Note the git copy also carries the
`flatpak_env` argument-quoting helper (`process.rs:201-207`) that the other two
lack.

**Recommendation.** Keep one implementation, in `fiveed-config` (the only crate
all three already depend on, directly or transitively) or a tiny shared module,
exposing `host_mode(flag, flatpak_id, flatpak_info)` plus the `flatpak-spawn`
prefix builder. Three call sites, three test files collapse to one.

**Risk / effort.** S effort, S risk: behaviour is identical today; only the
`--directory=` / `setsid` / `--env=` details stay per-caller.

**Reuse.** Fully TUI-reusable (the TUI still runs build jobs, agents and git).

---

## F3. Core has a second, parallel edit mechanism (`Operation::Returns`)

**Evidence**
- Normal path: `crates/fiveed-core/src/lib.rs:528-560` `apply` moves the gap,
  then adjusts anchors (`:545-556`) and views (`:557-559`); `edit_in_group`
  (`:642-674`) records `Operation::Text`.
- Second path: `crates/fiveed-core/src/endings.rs:85-121` `set_returns` rebuilds
  the entire storage and gap (`:118-120`) and hand-rolls its own view
  translation (`:107-110`) and its own anchor translation (`:111-117`) — the same
  job `apply` does — then `endings.rs:81` records `Operation::Returns`.
- The variant exists only for this: `lib.rs:70-73`, undo/redo arm `lib.rs:699-705`.
- Entry point: `endings.rs:65-83` `normalize_endings`. Its only caller in the
  repo is the deleted GUI (`fiveed-ui/src/files.rs`).

**What overlaps.** Two mechanisms change buffer text and fix up positions:
the gap-based `edit`/`apply` path and the whole-buffer `set_returns` path. The
second duplicates the position fix-up logic, bypasses `Starts` incremental
maintenance (rebuilds the line index from scratch), and adds a second undo
variant that `changes_from`/`chain_from` refuse (`lib.rs:621-623` returns `Err`
for non-text steps, so any mirror/worker replay across a line-ending change
fails and must be resynchronised with a full copy).

**Recommendation.** Keep one mechanism. Two options, pick in Wave D:
(a) express `normalize_endings` as a batch of `Edit`s over the CR/LF offsets
(rare, user-triggered, so the extra transactions are affordable) and delete
`Operation::Returns`, `set_returns` and the `Returns` undo arm; or
(b) keep the fast path but factor the view/anchor translation out of `apply`
into one helper both paths call. (a) removes ~40 lines and one undo variant;
(b) keeps the O(1)-edit performance for large CRLF files.

**Risk / effort.** M effort, M risk. Exactness tests exist
(`crates/fiveed-core/tests/edit.rs:248-300`, and the `detect_endings` gap tests
`:402-438`), and `set_returns` is the only path that can translate positions
through a whole-file rewrite — do not change it without those tests green.

**Reuse.** Line-ending policy is TUI-reusable (`set_eol_mode_*` commands still
make sense); the *second mechanism* is the overlap to remove, not the feature.

---

## F4. Two revert implementations with different semantics

**Evidence**
- `crates/fiveed-git/src/lib.rs:354` `Action::Revert(String)`; executed at
  `lib.rs:589-591`: `git revert --no-edit <hash>` — no merge handling.
- `crates/fiveed-git/src/history.rs:56` `Edit::Revert(String)`; executed at
  `history.rs:410-419`: reads `rev-list --parents -n1` and adds `-m 1` for a
  merge commit.

**What overlaps.** Both revert a commit. The `Action` variant is the older
panel-level path; `Edit::Revert` is the newer history-editing path and is the
only one that works on merges. `Action::Revert` also reaches into the history
module for its hash validation (`lib.rs:590` calls `history::hash`), which is
the tell that the two belong together.

**Recommendation.** Drop `Action::Revert` and route its callers to
`Action::History(history::Edit::Revert(..))`. Keep one.

**Risk / effort.** S effort, S risk (behaviour strictly improves: merges stop
failing).

**Reuse.** TUI-reusable either way.

---

## F5. Syntax indentation is a dangling callback — its implementation was deleted

**Evidence**
- `crates/fiveed-syntax/src/index.rs:312-321` `Snapshot.indents: Option<(usize, usize)>`,
  `:331-332` `pub type Indenter = fn(&[u8], &[Token], usize, usize) -> Vec<usize>`,
  `:365` `type Finished = (Snapshot, Option<Index>, Option<Vec<usize>>)`,
  `:389` `Worker::spawn(indenter)`, `:501-503` the per-job indent computation.
- No crate among the surviving six defines an `Indenter`. The only
  implementation was `fiveed-ui/src/code.rs:209` `indent_columns` /
  `:290` `indents_of`, i.e. deleted with the GUI.

**What overlaps.** The worker does two jobs (index parse + indentation
columns) behind one job type, and the second job now has no implementation:
every surviving caller would have to pass a function that does not exist, and
the `Option<Vec<usize>>` third element of `Finished` is always `None`.

**Recommendation.** Keep the hook — indentation belongs in the TUI — but decide
explicitly: either port `indent_columns` into `fiveed-syntax` (it only needs
`bytes`, `tokens`, `width`, `tab`, all already parameters), or drop
`Snapshot.indents`/`Indenter`/the third tuple element until the TUI wave. Do not
leave a callback with no implementation behind as "API".

**Risk / effort.** S effort, S risk. Tests in `index.rs:620-707` exercise the
callback with local stubs, so they keep passing either way.

**Reuse.** The worker and `Index` are TUI-reusable; the indentation *feature* is
tied to the deleted GUI's `code.rs`.

---

## F6. Git has two "run a write and summarize it for the log" helpers

**Evidence**
- `crates/fiveed-git/src/lib.rs:609-620` `Repository::write` — runs
  `runner.run(.., write=true)`, returns `"git {cmd}  {first stdout line}"`.
- `crates/fiveed-git/src/history.rs:274-292` `fn run` — runs
  `runner.run_with(.., env)` and rebuilds the same `"git {cmd}  {line}"` summary,
  except it prefers `result.error` lines and chains stdout+stderr.
- The runner already supports both (`crates/fiveed-git/src/process.rs:677-695`:
  `run` is `run_with(.., &[])`).

**What overlaps.** Same job (execute a mutating git command, produce one log
line), two copies with slightly different summary text. `history.rs` needs the
env parameter, which is the only reason it did not call `write`.

**Recommendation.** Add `Repository::write_with(args, input, env)` (or give
`write` an `env` argument) and delete `history::run`. One summary format.

**Risk / effort.** S effort, S risk. The summary string is only displayed; no
test asserts on the `"git ...  ..."` prefix except through `history` tests that
compare exit behaviour, not text.

**Reuse.** TUI-reusable.

---

## F7. Four overlapping document-reload entry points in `fiveed-core`

**Evidence** — all in `crates/fiveed-core/src/file.rs` unless noted:
- `:65-72` `read_disk(path) -> DiskRead` (off-thread read).
- `:173-184` `Document::reload(force, views)` (synchronous: re-stats, re-reads,
  calls `Buffer::reload`).
- `:186-191` `Document::needs_reload()` (the same dirty+stamp test `reload`
  repeats at `:177`).
- `:195-203` `Document::apply_read(read, views)` (applies a `DiskRead`, repeats
  the dirty+stamp test a third time at `:197`).
- `crates/fiveed-core/src/lib.rs:728-753` `Buffer::reload` (the actual diff).

**What overlaps.** "Should this document reload, and how" is answered in three
places with the same three conditions (`path`, `is_dirty`, `stamp != disk`), and
there are two complete reload flows (sync and async). A caller that does
`needs_reload()` then `reload()` stats the file twice.

**Recommendation.** Keep one policy function and express both flows through it:
implement `Document::reload` as `apply_read(read_disk(path)?)` (plus the `force`
flag), so the dirty/stamp decision lives once. Keep `needs_reload` for the UI's
poll loop, but have it call the same predicate.

**Risk / effort.** S/M effort, S risk. Tests: `crates/fiveed-core/tests/safety.rs:296-311`
(`needs_reload`, `apply_read`), `crates/fiveed-core/tests/session.rs`.

**Reuse.** TUI-reusable (a TUI still wants an off-thread reload).

---

## F8. Two patch-selection mechanisms over the same diff text

**Evidence**
- `crates/fiveed-git/src/lib.rs:638-649` `Preview::hunks(staged)` — scans
  `split_inclusive('\n')` for lines starting `"@@ "`, returning offsets.
- `crates/fiveed-git/src/lib.rs:650-659` `Preview::hunk(staged, index)` — builds
  `Action::Patch` from the header plus one hunk.
- `crates/fiveed-git/src/lines.rs:8-68` `Preview::lines(staged, range)` — builds
  `Action::Patch` from a *line* range, re-scanning the same `"@@ "` boundaries
  and additionally rejecting `deleted file`/`new file`/mode changes.
- Both are exercised from the deleted panel (`fiveed-ui/src/git.rs`) and by
  `crates/fiveed-git/tests/repo.rs:74,78` (hunk) and `:119` (lines).

**What overlaps.** Two parsers of the same unified-diff text producing the same
`Action::Patch`, with different granularity (hunk vs line). `hunk` is a special
case of `lines` (the hunk's line range).

**Recommendation.** Keep `lines` as the single implementation and express
`hunk(i)` as `lines(range_of_hunk_i)`; or delete `hunk` if the TUI only needs
line-level staging. One parser, one place where the `@@`/`\ No newline` rules
live.

**Risk / effort.** M effort, M risk — partial staging is the most subtle code in
the crate (index-side projection at `lines.rs:49-56`); `tests/repo.rs` covers
both paths so a merge is verifiable, but the header/`old mode` rejections in
`lines.rs:25-38` would start applying to whole-hunk staging too.

**Reuse.** TUI-reusable.

---

## F9. `Anchor` and `View` are two position-tracking mechanisms

**Evidence**
- `crates/fiveed-core/src/lib.rs:10-33` `View { cursor, mark }` — caller-held,
  adjusted on every `apply` (`:557-559`) and on `set_returns`
  (`endings.rs:107-110`).
- `crates/fiveed-core/src/lib.rs:85-91` `Anchor` — a weak `Rc<Cell<usize>>`
  registered in the buffer (`:154`, `:315-322`) and adjusted inside `apply`
  (`:545-556`).
- Anchor's only consumer was the deleted GUI's jump lists
  (`fiveed-ui/src/navigation.rs:57,284`); its doc comment (`:83-84`) says as
  much ("discarding a jump list releases its anchors").

**What overlaps.** Both answer "where did this byte offset go after an edit?".
Two mechanisms, two adjustment loops in `apply`, two lifetimes. They are not
redundant (views are owned by the UI, anchors outlive the UI object), but a TUI
that stores cursors in one place needs only one of them, and the presence of
both invites each new caller to pick the wrong one.

**Recommendation.** Keep both for now (the weak-Rc trick is genuinely useful for
jump lists), but document the split in the module header: *views are for the
cursor/mark of an open pane, anchors for positions that outlive a pane*. If the
TUI keeps jump lists inside the pane struct, `Anchor` can be dropped later.

**Risk / effort.** No change now. Dropping `Anchor` later: M effort, M risk.
(Documentation-only change today: S effort, S risk.)

**Reuse.** `View` definitely TUI-reusable; `Anchor` only if the TUI has
detached jump lists.

---

## F10. Two public paths to selected terminal text

**Evidence**
- `crates/fiveed-terminal/src/lib.rs:259-288` — `select_start`, `select_extend`,
  `select_finish`, `select_clear`, `selecting`, `selection()` (returns
  `(Pos, Pos)`), `selected_text()` (returns `String`).
- `crates/fiveed-terminal/src/emulator.rs:179-231` `pub fn select_text(a, b)`
  — the same extraction, exposed publicly on `Emulator`, called only by
  `Selection::text` (`select.rs:115`).

**What overlaps.** `Emulator::select_text` is public API for a job that is only
reachable through `Terminal::selected_text`. A TUI author could reasonably call
either and get different state (one has the `Selection` anchor/alt-screen
bookkeeping, one does not).

**Recommendation.** Make `Emulator::select_text` `pub(crate)` (or `pub(super)`)
and keep `Terminal`'s selection methods as the single public entry. `selection()`
+ `selected_text()` can both stay — they answer different questions (paint the
highlight vs. copy).

**Risk / effort.** S effort, S risk (`select.rs` tests call it in-crate;
`terminal/tests/cases.rs` should be checked for direct use).

**Reuse.** TUI-reusable.

---

## F11. Label bounding and input size caps re-implemented per crate

**Evidence**
- Untrusted-text bounding: `crates/fiveed-git/src/lib.rs:40-61`
  (`clean`/`label`/`truncate`, 4096-byte cap + `…`);
  `crates/fiveed-terminal/src/lib.rs:33-47` `bounded_agent_name` (1024-byte cap,
  its own char-boundary walk); `crates/fiveed-config/src/lib.rs:23`
  `MAX_WORD_BYTES = 1024`; `crates/fiveed-project/src/lib.rs:257`
  `MAX_COMMAND_NAME_LEN = 256`.
- Input size caps, one per crate, all "largest thing we will read":
  `crates/fiveed-core/src/file.rs:11` `MAX_FILE_BYTES = 256 MiB`;
  `crates/fiveed-config/src/lib.rs:7` `MAX_CONFIG_BYTES = 4 MiB`;
  `crates/fiveed-project/src/lib.rs:253` `MAX_PROJECT_BYTES = 4 MiB`;
  `crates/fiveed-terminal/src/watch.rs:15` `MAX_FILE_SIZE = 2 MiB`;
  `crates/fiveed-git/src/process.rs:716-720` per-command output limits.
- Also: `crates/fiveed-project/src/lib.rs:152-169` (`members`/`field`/`string`/
  `enabled` config-list accessors) are re-implemented inline as a closure in
  `crates/fiveed-terminal/src/lib.rs:68-73` for the `agents` table.

**What overlaps.** "Sanitise and bound a label before it reaches the screen" is
one job done four ways; "cap how much untrusted input we read" is one policy
expressed five times. This is adjacent to Wave B2 (dedup) — flagged here because
the *behaviour* also diverges (different caps, different escape rules: git
escapes `\n`/`\t` then replaces controls; terminal truncates at a boundary;
project rejects outright).

**Recommendation.** One `label(s, max)` helper and one place that names the
caps (e.g. `fiveed-config` or a small `fiveed-shared`). Merge the config-list
accessors into `fiveed-config` as public helpers (`Value::field`, `Value::flag`,
`Value::members`) so project and terminal stop each writing their own.

**Risk / effort.** M effort, S risk (mechanical; each cap has a test asserting
it).

**Reuse.** TUI-reusable.

---

## F12. `Change` forwards three `Status` predicates

**Evidence** — `crates/fiveed-git/src/lib.rs:130-160` (`Status::staged`,
`fully_staged`, `conflicted`, `index`, `worktree`) versus
`crates/fiveed-git/src/lib.rs:169-180` (`Change::staged`, `fully_staged`,
`conflicted` — each a one-line forward to `self.status`).

**What overlaps.** Two public APIs for the same three predicates, one on the
enum and one on the wrapper. Callers in-crate use both spellings
(`lib.rs:530,539` on `Change`; `lib.rs:143` on `Status`).

**Recommendation.** Drop the `Change` forwarders and write `c.status.staged()`
at the three call sites, or keep the forwarders and drop nothing — but pick one.
S effort, S risk.

**Reuse.** TUI-reusable.

---

## F13. Four git action enums; branch management split across two

**Evidence**
- `crates/fiveed-git/src/lib.rs:340-363` `Action` — `Switch`, `CreateBranch`,
  `Rename`, `Delete`, `Fetch`, `Pull`, `Push`, `Commit`, `Amend`, `Stash`,
  `Toggle`, `All`, `Patch`, `Revert`, plus the three nested families.
- `crates/fiveed-git/src/refs.rs:18-45` `RefAction` — `ForceDelete`,
  `CheckoutRemote`, `DeleteRemote`, `CheckoutTag`, `DeleteTag`, `Merge`,
  `Rebase`, `PushNew`, `ForcePush`, `AddWorktree`, `RemoveWorktree`,
  `UpdateSubmodule`.
- `crates/fiveed-git/src/history.rs:47-61` `Edit`, `crates/fiveed-git/src/ops.rs:36-45` `OpAction`.
- Dispatch: `execute` (`lib.rs:525-528`) delegates the last three families and
  matches `Action` inline for the rest.

**What overlaps.** Branch operations are split arbitrarily: local delete is
`Action::Delete` (`lib.rs:585`) while forced delete is `RefAction::ForceDelete`
(`refs.rs:344`); switching is `Action::Switch` (`lib.rs:574`) while switching to
a remote branch is `RefAction::CheckoutRemote` (`refs.rs:355`); push is
`Action::Push` while "push new" and "force push" are `RefAction`. `Action` is
effectively the deleted panel's key/menu vocabulary, whereas the other three are
command-shaped enums with their own `run()`. `Action::Revert` overlaps
`Edit::Revert` (see F4).

**Recommendation.** Low urgency, but for the TUI wave: move the branch/remote
verbs out of `Action` into `RefAction` so there is one enum per domain, each with
`run()`, and `Action` keeps only file/commit/stash operations. No behaviour
change; `Action` variants are constructed by the deleted panel only, so nothing
in the surviving crates breaks.

**Risk / effort.** M effort, M risk (touches every `Action` match arm and the
tests under `crates/fiveed-git/tests/refs.rs`, `repo.rs`).

**Reuse.** TUI-reusable; `Action`'s shape is tied to the deleted panel's menus.

---

## F14. Modules and APIs alive only for the deleted GUI

Zero call sites in the surviving six crates; call sites only in the deleted
GUI. None of these is *wrong*, but each is 100 % dead in-tree today, and the
TUI wave must consciously adopt or drop it.

| Item | Lines | Evidence | GUI consumer | TUI verdict |
| --- | --- | --- | --- | --- |
| `fiveed-project::diagnostics` (`Diagnostic::parse`, `Severity`) | 85 | `crates/fiveed-project/src/diagnostics.rs:1-85`, re-exported `lib.rs:6` | `fiveed-ui/src/build.rs`, `draw/build_panel.rs`, `navigation.rs` | keep — compiler-output navigation is exactly what a TUI build panel needs |
| `fiveed-project::reprint` + `Project::reprint/rewritten` | 217 + 22 | `reprint.rs:1-136`, `lib.rs:427-448` | `fiveed-ui/src/build.rs:180,204` (`project_reprint`) | keep, but it is a project-file *writer*: only useful once the TUI exposes `project_reprint` |
| `fiveed-terminal::DirWatch` | 309 | `watch.rs:56-199`, re-exported `lib.rs:31` | `fiveed-ui/src/agents.rs` (`agent_open_touched_files`) | keep — the TUI agent pane will want it |
| `fiveed-config::Paths` | 43 | `lib.rs:447-489` | `fiveed-app/src/main.rs:653,690`, `fiveed-ui/src/themes.rs` | keep for config/bindings discovery; the doc line at `:447-448` ("also supply fonts and themes") is GUI-only |
| `Config::color` (theme palettes) | 13 | `lib.rs:137-149` | `fiveed-ui/src/palette.rs` | drop or keep unused — themes are a GUI concept; a TUI needs a colour *scheme*, not cycling palettes |
| `Config::parse_with_limit`, `Config::value_count` | 12 | `lib.rs:68-70`, `:99-101` | `fiveed-ui/src/themes.rs` (aggregate theme budget) | keep the budget API only if themes return; otherwise dead |
| `Bindings::key_for`, `Bindings::chords`, `Bindings::count` | 50 | `lib.rs:394-444` | `fiveed-ui/src/hints.rs`, `menus.rs`, `build.rs` | keep `key_for`/`chords` (a TUI wants key hints and a menu); `count()` has no consumer even in the GUI |
| `Project::names/binding/approved/approve` | 12 | `project/src/lib.rs:412-423` | `fiveed-ui/src/build.rs:220,254` | keep — the approval gate is a security feature, not a GUI one |
| `Preview::hunks/hunk` | 22 | `git/src/lib.rs:638-659` | `fiveed-ui/src/git.rs` | see F8 — fold into `lines` |

Also worth noting as "presentation policy baked into a data crate", not dead:
`fiveed-git`'s `ListKind::title()` and `TABS` (`lib.rs:195-250`, panel boxes),
`Row.label` pre-rendered strings (`lib.rs:269-275`), the `--graph` lanes folded
into labels (`history.rs:130-132,161`), and `fiveed-project`'s `Build { footer,
save, follow }` (`jobs.rs:18-27`) with the `*compilation*` / `*dump*` buffer
names (`jobs.rs:45`, `project/src/lib.rs:380`). All of these are TUI-reusable
(a TUI has panels and footer bars too) but they are the places where the deleted
GUI's layout decisions live inside the core.

---

## F15. Cell attribute constants without accessors

**Evidence** — `crates/fiveed-terminal/src/cell.rs:3-12` defines `BOLD`, `DIM`,
`ITALIC`, `UNDERLINE`, `BLINK`, `INVERSE`, `HIDDEN`, `STRIKE`, `WIDE_TAIL`,
`WRAPPED`; `:53-64` exposes accessors for `inverse`, `underline`, `strike`,
`wide_tail` only. `HIDDEN` is checked inside `character()` (`:67`) but has no
accessor, and `BOLD`/`DIM`/`ITALIC`/`BLINK` are not read anywhere outside
`parser.rs` setting them. The deleted GUI read the raw `attr` field and the four
accessors (`fiveed-ui/src/agents.rs:588-612`).

**What overlaps.** Two ways to ask "is this cell bold?": read the public `attr`
field (`cell.rs:44`) or expect an accessor that does not exist. A TUI renderer
needs all of them; half are missing.

**Recommendation.** Add `bold()`, `dim()`, `italic()`, `blink()`, `hidden()`
accessors and make `attr` `pub(crate)` (the parser/screen are in-crate), so the
renderer contract is one style. S effort, S risk.

**Reuse.** TUI-reusable (the renderer is the TUI's job).

---

## F16. Public API with zero callers repo-wide

- `crates/fiveed-syntax/src/lib.rs:75-77` `Lexer::saw_end` — documented as "the
  C++ chunk API emits EOF immediately if the last token needed lookahead". No
  caller in any crate, including the deleted GUI. Dead.
- `crates/fiveed-config/src/lib.rs:439-444` `Bindings::count` — no caller in any
  crate.
- `crates/fiveed-core/src/lib.rs:391-394` `Buffer::copy_to` — one caller, the
  deleted `fiveed-ui/src/worker_bridge.rs:416`. Keep (it is the cheap way to
  snapshot a buffer for a worker) or drop with `bytes()` as the only accessor.

**Recommendation.** Drop `saw_end` and `Bindings::count` in Wave D; keep
`copy_to` (TUI worker snapshot) and note it.

---

## Reuse map for a future TUI vs tied to the deleted GUI

**Reusable as-is (the TUI's foundation)**
- `fiveed-core`: gap buffer, `View`, `edit`/`edit_in_group`, undo/redo,
  `changes_from` (worker mirror), `Document` open/save/rename/delete with stamp
  safety, `Endings` detection, KMP `find`, `Stamps`.
- `fiveed-config`: `Config` parser + O(1) index, reference resolution,
  `Bindings::load`/`resolve`, `Paths` discovery (minus the font/theme comment),
  the `Command` enum as a binding vocabulary.
- `fiveed-project`: `untrusted_reason`/`trusted` (ACL/symlink trust), `Project`
  load + glob scan + approval gate, `Build`/`Job` process-group lifecycle,
  `Diagnostic::parse`.
- `fiveed-syntax`: `Lexer`, `Token`, `Kind`/`Category`, `Index::parse_into`,
  `enclosing`, `at`, `Worker` with mirror + recycling.
- `fiveed-terminal`: pty `Agent`/`Terminal`, `Emulator` (screen, scrollback,
  reflow), `Selection`, `encode_key`/`encode_mouse`, `DirWatch`.
- `fiveed-git`: everything — `Repository`, `Snapshot`, `Preview`, `Task`
  cancellation, `RefAction`/`Edit`/`OpAction`, `run_bounded`.

**Tied to the deleted GUI (dead in-tree, adopt or drop deliberately)**
- The ~38 GUI-only rows of `commands.tsv` and the `interactive`/`description`
  metadata (`Entry`, F1).
- `Paths`' font/theme role and `Config::color`'s cycling theme palettes (F14).
- `Bindings::key_for`/`chords` (key-hint row, dropdown menus) — reusable only
  if the TUI draws hints.
- `fiveed-syntax` `Snapshot.indents` / `Indenter` — implementation lived in
  `fiveed-ui/src/code.rs` (F5).
- `fiveed-core` `Operation::Returns` / `normalize_endings` — wired to the GUI's
  `set_eol_mode_*` commands and save path (F3); the feature is reusable, the
  duplicate mechanism is not.
- `fiveed-project` `Build::{footer, save, follow}` and the `*compilation*` /
  `*dump*` names (panel layout policy).
- `fiveed-git` `TABS` / `ListKind::title` / pre-rendered `Row.label` with graph
  lanes (panel layout policy).
- `fiveed-terminal` `Cell` raw `attr` reading by the renderer (F15).

## Method notes and non-findings

- I did not run `cargo build`/`clippy` (read-only wave); "dead" means "no
  call site in the tree", verified by grep over `crates/`, not by compiler
  warnings. Wave D should confirm with `cargo clippy --workspace --all-targets`
  after the prune, which will flag a superset of these.
- Checked and found **not** overlapping (single implementation, single job):
  `Buffer::find` vs `project::find` (different crates, different inputs —
  project's is a `windows()` scan of file names, not text search);
  `fiveed-project::acl_allows_write` vs `fiveed-core::permissions`
  (check ACL vs copy ACL — different jobs); `git::clean` vs `git::label`
  (different stages of one pipeline, fine); `terminal::Terminal::poll_read` and
  `git::run_exec`'s poll loops (same shape, different owners — a shared poll
  helper is a B1/B2 idea, not an overlap).
- B2 (dedup) will likely cover F2, F11 and the config-list accessors; this
  report lists them because they are also *feature* overlaps (one policy, many
  implementations).
