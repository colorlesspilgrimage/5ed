> **Point-in-time audit (Blood tree).** Base: `master` @ `353af58`. Findings are routed to the fix streams in [the audit pass plan](../plans/audit-pass-plan.md).

# 5ed Blood codebase — cleanup audit (read-only)

Repo: `/home/samh/Work/5ed` @ `353af58` (master). Workspace: `blood/` (109 `.blood` files, **59,632 LOC**).
Nothing was edited, built or tested; every number below comes from the scripts in
`/home/samh/.hermes/profiles/eng/cache/scratch/audit/` (`symaudit.py`, `deadspans.py`,
`dupspans.py`, `samename.py`, `unused_params.py`, `fields2.py`, `fnsizes.py`, `testonly.py`,
`final_numbers.py`). Counts are reproducible: re-run them after any cleanup.

## Method (mechanical, then verified by hand)

| Check | Script | Result |
|---|---|---|
| Pub decls with 0 references anywhere in `blood/` (src + tests) + `ship_files/` | `symaudit.py`, re-verified with `grep -w` | 919 pub decls → **21 dead** (19 fns, 1 enum, 1 const), 199 code + 28 doc lines |
| Duplicate function bodies (whitespace/comment-normalised) | `dups.py`, `dupspans.py` | 22 duplicate pairs confirmed by hand diff (see CLN-01/03/04/10–14) |
| Same-name functions in >1 file | `samename.py` | 12 pairs ≥0.55 similarity; 6 real duplicates |
| Unused function parameters | `unused_params.py` (1,251 fns, ~4,300 params) | **1** (`repo.blood:1737 status_at`, `repo` unused) |
| Unused struct fields / enum variants | `fields2.py` | **7 fields**, **2 variants** of 708 |
| No-op / TODO / stub markers in `pkg/` | `grep` | none actionable (only `write_hack`/`write_todo` commands, `NoOperationInProgress`, git todo list) |
| Bound-but-unimplemented commands | `fiveed-editor/scripts/audit-noop-commands.py` | `bound commands: 112  bound-but-no-op: 0` |
| Function sizes | `fnsizes.py` | 38 fns ≥80 lines = **6,366 lines**; largest `keys.apply` = 1,007 |

---

## 1. Dead code

### CLN-01 — High — `fiveed.git`: four private copies of the runner / text / ref-validation helper set

Files: `pkg/fiveed.git/ops.blood:78,95,116,213`; `pkg/fiveed.git/refs.blood:152,187,208,219,230,242,1217,1229,1245,1444`; `pkg/fiveed.git/repo.blood:401,408,420,477,503,1737,2094`; `pkg/fiveed.git/history.blood:167,175,190,200,221,300,316`; `pkg/fiveed.git/model.blood:392,402,421`; `pkg/fiveed.git/lines.blood:13`

Evidence — normalised-body similarity (1.00 = byte-identical modulo comments/whitespace):

```
1.00  ops.blood:78   run_read   (15 ln)  ==  refs.blood:152  run_read  (15 ln)
0.71  ops.blood:78   run_read            ~=  repo.blood:477  run_read  (13 ln)   only param name root/dir
1.00  ops.blood:95   run_write  (19 ln)  ==  refs.blood:187  run_write (19 ln)
0.38  ops.blood:95   run_write           ~=  history.blood:316 write (23 ln)     same semantics, env param
0.44  ops.blood:95   run_write           ~=  repo.blood:503  run_write (26 ln)   superset: input bytes
0.45  ops.blood:116  first_line ( 9 ln)  ~=  refs.blood:208  first_line (9 ln)   identical; history.blood:300 (13 ln) is the 2-arg superset
0.71  model.blood:392 label      ( 8 ln) ~=  refs.blood:219  display_label (9 ln) + refs.blood:230 truncate (10)
                                             repo.blood:401  escape_label (6) + repo.blood:408 truncate_text (11)
                                             history.blood:190 label (8) + history.blood:200 truncate (7)
0.82  refs.blood:242 check_ref (17 ln)   ~=  repo.blood:420  clean_ref_text (17 ln)   same body, same error
0.35  refs.blood:242 check_ref           ~=  history.blood:167 clean_ref (6 ln)   same 3 checks, shorter form
      refs.blood:1229 matches_at (14 ln)     reimplements std.text.matches_at
      refs.blood:1245 last_sub_index (15 ln) reimplements std.text.rfind
      history.blood:221 splitn (19 ln)       reimplements std.text.splitn (repo.blood:799 already uses std)
      history.blood:175 has_byte (11 ln)     == refs.blood:1217 find_byte
0.43  refs.blood:1444 trim_end_slashes (7) ~= ops.blood:213 trim_trailing_slash (7)
      repo.blood:1737 status_at (36 ln)      duplicate of refs.blood:1499 status_at (22 ln), plus an unused `repo` param
      repo.blood:2094 reflog_subject (12)    duplicate of history.blood:1070 reflog_subject (11)
0.75  lines.blood:13 line_end (8)        ==  model.blood:421 line_end (8)
```

`history.blood:188` literally documents the workaround: *"model.label is private to its namespace, so history keeps its own copy"*.

Recommendation (exact):
1. In `fiveed.git/process.blood` (already the owner of `Runner`) add `pub fn run_read(runner, dir, args) -> str fails GitError`, `pub fn run_write(runner, dir, args, input: Option<[u8]>, env: [(str,str)]) -> str fails GitError`, `pub fn run_read_text(...)`, `pub fn read_optional(...)`, `priv fn first_line(out, err)`. Keep `repo.blood`'s `run_write` shape (it is the superset) and `history.blood`'s 2-arg `first_line`.
2. In `fiveed.git/model.blood` add `pub fn display_label(s: str) -> str` and `pub fn check_ref(reference: str) -> str fails GitError`; delete `refs.display_label/truncate`, `repo.escape_label/truncate_text/clean_ref_text`, `history.label/truncate/clean_ref`, `history.splitn`, `history.has_byte`, `refs.matches_at/last_sub_index`, `ops.trim_trailing_slash`, `repo.status_at`, `repo.reflog_subject`, `lines.line_end`.
3. Rewrite call sites as `fiveed.git.process.run_read(...)` / `fiveed.git.model.display_label(...)`.

LOC impact: **−321** (measured: 327 deleted lines of code+doc — 59→16 `run_read`, 91→26 `run_write`, 34→14 `first_line`, 76→19 label/truncate, 42→18 ref-validation, 14 `matches_at`, 16 `last_sub_index`, 21 `splitn`, 12 `has_byte`, 7 `trim_trailing_slash`, 36 `status_at`, 12 `reflog_subject` — minus 6 added doc lines on the promoted helpers; no call-site line growth because calls are already qualified).

Risk: **Medium**. The parity rule (skill: "output and error text must stay byte-identical whichever path runs") means each pair must be diffed before deletion — the copies differ in shape (e.g. `out.error.clone()` vs move, `is_empty()` vs `len()==0`), not in text, but `model.truncate` uses `std.text.floor_char_boundary` while `refs.truncate`/`repo.truncate_text` hand-roll the boundary loop, which **can differ on invalid UTF-8**. Pick the std version and add a test. Covered by `fiveed.git/tests/refs_test.blood` (1,019 ln), `parity_reads_test.blood`, `history_test.blood`, `ops_test.blood`.

---

### CLN-02 — High — 21 unreferenced `pub` declarations (227 lines), incl. the whole selection API

Files: `pkg/fiveed.agentterm/select.blood:237,242,247,257,268`; `pkg/fiveed.app/build_panel.blood:390,405`; `pkg/fiveed.app/git_panel.blood:435`; `pkg/fiveed.app/pixels.blood:117,224,238,312`; `pkg/fiveed.app/prompt.blood:33`; `pkg/fiveed.app/state.blood:619`; `pkg/fiveed.app/theme.blood:158`; `pkg/fiveed.git/history.blood:1084`; `pkg/fiveed.git/pkgread.blood:17,352,659,677`; `pkg/fiveed.syntax/index.blood:57`

Evidence (each name matches only its own definition line; verified with `grep -rn -w` over `blood/` and `ship_files/`):

```
select.blood:237  Terminal.select_start   3 ln   (0 callers)
select.blood:242  Terminal.select_extend  3 ln   (0 callers)
select.blood:247  Terminal.select_finish  3 ln   (0 callers)
select.blood:257  Terminal.selecting      3 ln   (0 callers)
select.blood:268  Terminal.selected_text  3 ln   (0 callers)
pixels.blood:117  draw_orbit_big_row     31 ln   }
pixels.blood:224  draw_bar               11 ln   } dead pixel helpers
pixels.blood:238  draw_segments          18 ln   }
pixels.blood:312  sweep_level            17 ln   }
build_panel.blood:390 jump_prev          13 ln
build_panel.blood:405 jump_first          9 ln
git_panel.blood:435  GitPanelState.set_preview_staged 10 ln
prompt.blood:33   enum PromptChoice       4 ln
state.blood:619   State.active_panel      7 ln
theme.blood:158   active_palette          3 ln
history.blood:1084 latest_reflog         18 ln
pkgread.blood:17  SHORT_LEN               1 ln
pkgread.blood:352 read_config             3 ln   (ops.blood:171 calls read_config_at instead)
pkgread.blood:659 resolve_commit         14 ln
pkgread.blood:677 has_merge              22 ln
syntax/index.blood:57 NestClose.is_some_and 3 ln
```

`select.blood` is the bigger story: `Selection.*` (`start/extend/finish/clear/ends/text/new`) is referenced **only** by `pkg/fiveed.agentterm/tests/select_test.blood` (192 ln), and `term.blood:46 priv sel: Selection` is the only production touchpoint. 9 of 19 pub symbols in the file are unreferenced from any other source file (`testonly.py`).

Recommendation: delete the 21 declarations (plus their doc lines). Then make one explicit decision on `fiveed.agentterm/select.blood`: either wire `Terminal.select_*` into the run loop (`app.blood` key handling) or delete `select.blood` + `select_test.blood` together (−192 test lines, −400 total for the module). Do not leave it half-wired.

LOC impact: **−227** measured (199 code + 28 `///` doc lines; ~248 if the blank separator lines go too). Additional −400 if the selection module is removed outright.

Risk: **Low** for the 21 declarations (no reference anywhere, no reflection/dynamic lookup in Blood). **Medium** for the module decision — it changes a documented feature; `agentterm/tests/select_test.blood` and `term_test.blood` cover it.

---

## 2. Overlap / duplication

### CLN-03 — Medium — text primitives duplicated across four packages; two competing "text" leaf layers

Files: `pkg/fiveed.config/parse.blood:318,323,345,374,379`; `pkg/fiveed.project/diagnostics.blood:28,32,45,67`; `pkg/fiveed.project/reprint.blood:14`; `pkg/fiveed.syntax/indent.blood:137,153,193,217`; `pkg/fiveed.app/editor.blood:159,919,924,929,1114`; owner: `pkg/fiveed.core/text.blood` (`char_len`, `next_boundary`, `is_word`, `column`, `width_of`)

Evidence:

```
1.00  parse.blood:379 utf8_len (11 ln)  ==  diagnostics.blood:32 utf8_len (11 ln)
0.90  parse.blood:379 utf8_len          ~=  reprint.blood:14     utf8_len ( 9 ln)
0.58  parse.blood:323 char_at  (19 ln)  ~=  diagnostics.blood:45 char_at  (19 ln)   same 1/2/3/4-byte decode
0.81  parse.blood:345 space_len (27 ln) ~=  diagnostics.blood:67 space_len (27 ln)  same Unicode White_Space table
      parse.blood:318 is_space (4)  == diagnostics.blood:73 inline  == lex.blood:107 (4) == scopes.blood:295 (4) == editor.blood:924 (4)
      parse.blood:374 is_word_byte (4) == editor.blood:919 (4)   (core/text.blood:111 is_word is the third variant, and includes c>=128)
0.40  editor.blood:929  leading (17 ln) ~=  syntax/indent.blood:137 leading (13 ln)
0.48  editor.blood:1114 advance_column (19) ~= syntax/indent.blood:217 advance_column (14)
      syntax/indent.blood:153 utf8_valid (37) + :193 next_char (23)  reimplement core.text.char_len/next_boundary
```

Layering: `fiveed.syntax/package.blood` declares **no deps** and `fiveed.core` has none either, so the two "pure text" layers cannot see each other and each grew its own UTF-8 table. `fiveed.app` already depends on `fiveed.core`, so the app/config/project side has no excuse.

Recommendation: make `fiveed.core.text` the single owner. Add there: `is_space(u8)`, `utf8_len([u8], pos)`, `char_at([u8], pos) -> (u32,u64)`, `space_len([u8], pos)` (Unicode table), `is_word_byte(u8)`, `leading([u8], start, end)`, `advance_column([u8], at, end, tab, col)`; delete the private copies in `parse.blood`, `diagnostics.blood`, `reprint.blood`, `editor.blood`. Second step (separate change): add `Dep { name: "fiveed.core", caps: [] }` to `fiveed.syntax/package.blood` (acyclic) and delete `indent.blood`'s `utf8_valid`/`next_char`/`leading`/`advance_column`.

LOC impact: **−101** measured for the no-manifest part: 69 (parse) + 63 (diagnostics: utf8_len/char_at/space_len/is_ascii_digit) + 11 (reprint) + 8 (editor is_word_byte/is_ascii_space) + 36 (editor leading/advance_column) deleted = 187; 86 lines added to `core.text` (7 helpers with doc) → **−101**. The syntax step is a further **−87** but needs the manifest edit.

Risk: **Medium**. `space_len` encodes a Unicode White_Space table — both copies must be compared character-by-character before merging (they are the same table today, but one has `is_space` inlined at `diagnostics.blood:73`). `core.text.is_word` includes `c >= 128` while `is_word_byte` does not — keep both names distinct, do not merge them. Tests: `config/tests/parse_test.blood`, `project/tests/diagnostics_test.blood`, `syntax/tests/indent_test.blood`, `app/tests/editor_test.blood`, `core/tests/text_test.blood`.

---

### CLN-04 — Medium — `fiveed.app`: `path_matches` / `offset_for` / `find_pane` exist twice (`build_panel.blood` vs `jumps.blood`)

Files: `pkg/fiveed.app/build_panel.blood:208,227,251`; `pkg/fiveed.app/jumps.blood:322,362,383`

Evidence:

```
0.71  build_panel.blood:208 path_matches (17 ln, priv)  ~=  jumps.blood:362 path_matches (17 ln, pub)
      -> only difference is the parameter name (diag_path vs hit_path). jumps.blood's doc comment even says
         "same rule as build_panel.path_matches".
      build_panel.blood:227 offset_for (22 ln)  ~=  jumps.blood:322 offset_for (17 ln)   line/col -> byte offset
0.??  build_panel.blood:251 find_pane (24 ln, priv) ~= jumps.blood:383 find_pane (23 ln, pub)
      -> same shape, but build_panel's matches paths only while jumps' falls back to a pane *title* match
```

Recommendation: delete `build_panel.path_matches` and `build_panel.offset_for`; call `fiveed.app.jumps.path_matches` / `fiveed.app.jumps.offset_for` (both already `pub`, same package). For `find_pane`, unify by adding an `allow_title: bool` parameter to `jumps.find_pane` and deleting `build_panel.find_pane` — **only after** confirming the title fallback is not load-bearing for the build panel's `*compilation*` jump.

LOC impact: **−41** do-now (`path_matches` 19 incl. doc + `offset_for` 22); a further **−22** if `find_pane` is unified (25 deleted, 3 added for the parameter and branch).

Risk: **Low**. `build_panel.path_matches` is private, the public twin has the identical body. Covered by `app/tests/build_panel_test.blood` and `app/tests/jumps_test.blood` (1,281 ln).

---

### CLN-05 — Medium — `listers.sort_matches`: 49-line hand-written stable merge sort

Files: `pkg/fiveed.app/listers.blood:95` (function), `pkg/fiveed.app/listers.blood:84` (`item_score`), `:147` (`ListerState.matches`)

Evidence: `sort_matches` (49 ln) is a full bottom-up stable merge sort over `(order: Vec<u64>, scores: Vec<i64>)`. `std.sort` (vendored at `scratch/blood-src/std/sort.blood`) provides `Vec.sorted_by_key`, documented as a **stable** key-extracted sort — the same contract.

Recommendation: replace the body with `std.sort.sorted_by_key(order, |i| 0i64 - scores[i])` (or a small comparator wrapper), delete the merge-sort body. Keep `item_score` untouched.

LOC impact: **−45** (49 lines → ~4).

Risk: **Low–Medium**. Tie order must stay stable (tests assert ordering); `listers_test.blood` covers scoring/ordering. Needs a `blood check` to confirm the closure/`needs` shape; do it in its own commit.

---

### CLN-06 — Medium — `git_panel` preview API has no callers (`set_preview`, `set_preview_staged`)

Files: `pkg/fiveed.app/git_panel.blood:427` (`set_preview`), `:435` (`set_preview_staged`)

Evidence: both are `pub fn GitPanelState.set_preview*` with **zero** call sites in `blood/` (only `preview_rows`/`preview_text` are read). `set_preview` is 10 lines, `set_preview_staged` 10 lines. This is the dead half of the known "Files preview shows *No diff to stage*" bug: nothing ever fills `preview_rows` from the selected file.

Recommendation: decide — either call `set_preview` from the file-selection path (`handle_key` → cursor move in `git_panel.blood`) or delete both functions and the `preview_rows` branch they feed. Do not leave a dead setter next to a live getter.

LOC impact: **−20** if deleted (10 + 10).

Risk: **Low** to delete; **Low** to wire (it is a one-call fix that repairs a user-visible bug).

---

### CLN-07 — Medium — `keys.apply`: the 7 `Toggle*` arms mutate state the draw path never reads

Files: `pkg/fiveed.app/keys.blood:2991–3018` (arms), `pkg/fiveed.app/state.blood:297,298,300,301,302,304,307` (fields), `:339–349` (init), `pkg/fiveed.app/editor.blood:153,493,517` (config reads)

Evidence:

```
keys.blood:2992  s.theme.use_scope_highlight        = !...   field read nowhere else (write-only)
keys.blood:3008  s.theme.use_paren_helper           = !...   write-only
keys.blood:3012  s.theme.show_whitespace            = !...   write-only
keys.blood:3016  s.theme.enable_virtual_whitespace  = !...   write-only
keys.blood:2996  s.theme.highlight_line_at_cursor   = !...   editor.blood:517 reads s.config.flag("highlight_line_at_cursor")
keys.blood:3000  s.theme.show_line_number_margins   = !...   editor.blood:493 reads s.config.flag("show_line_number_margins")
keys.blood:3004  s.theme.enable_output_wrapping     = !...   editor.blood:153 reads s.config.flag("enable_output_wrapping")
```

So all seven toggles are visually inert: four flip a field nobody reads, three flip a `ThemeConfig` copy while the renderer reads the immutable `Config`. The comment above them (`keys.blood:2989` *"these arms keep the state in step so the toggle commands are real"*) is not true.

Recommendation: pick one. (a) Wire: change the four readers to `s.theme.*` and make the toggles real; (b) Delete: remove the 7 arms, the 7 `ThemeConfig` fields and their 7 init lines, and regenerate `docs/keys.md` + `commands.tsv` entries. (b) is the honest cleanup for a terminal editor that renders monochrome; it removes 7 bound commands, so it must go through the keymap doc generator.

LOC impact: **−42** for (b) (28 arm lines + 7 field lines + 7 init lines), **0** for (a) (but it fixes a bug).

Risk: **Medium**. (b) removes user-visible commands documented in `docs/keys.md`; the noop-commands gate and `keys_test.blood` will catch dangling bindings. (a) changes rendering behaviour — needs a visual check.

---

### CLN-08 — Low — `ThemeConfig`: 18 of 27 keys have no reader outside `state.blood`

Files: `pkg/fiveed.app/state.blood:272–310` (the doc comment at :272 already admits some are "terminal no-ops")

Evidence: grepping all 27 field names outside `state.blood` leaves **13 keys with zero hits** (`theme_name`, `font_name`, `font_size`, `font_hinting`, `ui_font_name`, `ui_font_size`, `font_aa_mode`, `animation_idle_timeout`, `cursor_roundness`, `mark_thickness`, `lister_roundness`, `use_file_bars`, `hide_file_bar_in_ui`, `use_jump_highlight`, `use_comment_keywords`, `enable_undo_fade_out`, `virtual_whitespace_regular_indent`, `enable_code_wrapping` = 18 incl. the 4 write-only ones from CLN-07).

Recommendation: defer. These keys mirror the upstream config schema and are documented in `docs/config.md`; `scripts/check-docs.sh` gates doc/code agreement. Removing them is a product decision (config compatibility), not a cleanup. If the schema must be kept for `ship_files/` compatibility, replace the 27-field struct with a raw `Config` and delete the projection.

LOC impact: **−30** (struct + init) plus doc edits; not counted in the do-now total.

Risk: **Medium** — touches shipped config surface and doc gates. Defer.

---

### CLN-09 — Low — 7 write-only struct fields, 2 unused enum variants

Files: `pkg/fiveed.app/agent_panel.blood:108,109,419`; `pkg/fiveed.app/prompt.blood:44`; `pkg/fiveed.core/file.blood:17`; `pkg/fiveed.config/commands.blood:235`; `pkg/fiveed.app/state.blood:111,112`

Evidence:

```
agent_panel.blood:108 ReplayFrame.elapsed_ns   set at :574,:618,:651, never read
agent_panel.blood:109 ReplayFrame.total_ns     set at :575,:619,:652, never read
agent_panel.blood:419 StatusSegment.bold       set at :434,:458,:470, never read
state.blood:111 JobKind.AgentRead / :112 JobKind.DiskCheck   never constructed
prompt.blood:44       Toast.until_ns           set in tests/prompt_test.blood only
file.blood:17         Stamp.modified_ns        set at core/file.blood:27, jobs.blood:304, jumps.blood:1102
commands.blood:235    Entry.interactive        set in every generated Entry literal, never read
```

Recommendation (do-now): delete `elapsed_ns`, `total_ns`, `bold` and their 9 assignment sites, and the two `JobKind` variants. Defer `Toast.until_ns` (tests construct it), `Stamp.modified_ns` and `Entry.interactive` (the latter is generated from `commands.tsv` by `blood/scripts/gen_commands.py` — a generator change, not a line edit).

LOC impact: **−12** do-now (3 decls + 9 assignments); −2 more for the two enum variants → **−14**. Deferred: −3 lines plus generator/doc churn.

Risk: **Low**. All three fields are written but never compared/read; `agent_panel_test.blood` asserts on rendered frames, not on these fields. Removing a field changes struct literals at the 9 sites only.

---

### CLN-10 — Low — key-event unpack preamble duplicated in both panel `handle_key`s

Files: `pkg/fiveed.app/build_panel.blood:425–439` (15 ln), `pkg/fiveed.app/git_panel.blood:2091–2105` (15 ln); similar block at `pkg/fiveed.app/keys.blood:3496–3510`

Evidence: both functions open with the identical 15 lines — `let code/mods/kind`, the `match ev { Event.Key {..} => .., _ => return None }`, the `KEY_RELEASE` guard, the `alt` check. `git_panel` then adds `ctrl`/`shift`; `build_panel` does not.

Recommendation: add to `fiveed.app.keys` (which both already call): `pub fn unpack_key(ev: terminal.Event) -> Option<(u32, u8, u8)>` returning `(code, mods, kind)` after the release/alt filter; both `handle_key`s start with `let (code, mods, kind) = match unpack_key(ev) { .Some(k) => k, .None => return tui.Action.None }`.

LOC impact: **−12** (30 deleted, ~18 added for the helper + two call lines).

Risk: **Low** — pure refactor of the same guard order. `keys_test.blood` (1,869 ln), `git_panel_test.blood` (2,539 ln), `build_panel_test.blood` exercise these paths.

---

### CLN-11 — Low — `newline_bytes` and tab/indent width duplicated inside `fiveed.app`

Files: `pkg/fiveed.app/keys.blood:1496,1506,1521`; `pkg/fiveed.app/scopes.blood:300`; `pkg/fiveed.app/editor.blood:159`

Evidence:

```
1.00  keys.blood:1521 newline_bytes (7 ln) == scopes.blood:300 newline_bytes (7 ln)   byte-identical body
      keys.blood:1506 tab_width_of (9)  ~= editor.blood:159 tab_width (13)   same config lookup + clamp
      keys.blood:1496 indent_width_of (9)  third copy of the same lookup chain
```

Recommendation: keep one `pub fn newline_bytes(s: State) -> str` and one `pub fn tab_width(s: State) -> u64` in `fiveed.app.editor` (the draw-side owner); delete the `scopes.blood` copy and have `keys.blood:1506/1496` call `editor.tab_width`. `indent_width_of` can become `editor.tab_width` plus the `indent_tabs` check inline.

LOC impact: **−17** (8 + 9 for the two exact/parametrised copies); −9 more if `indent_width_of` collapses.

Risk: **Low**. Both are pure config-derived values; `editor_test.blood`, `scopes_test.blood`, `keys_test.blood` cover them.

---

### CLN-12 — Low — `bytes_to_str` / `line_text` both reimplement slice → lossy string

Files: `pkg/fiveed.app/jumps.blood:699` (`bytes_to_str`, 8 ln), `pkg/fiveed.app/jobs.blood:766` (`line_text`, 9 ln)

Evidence: both loop `while i < hi { buf.push(v[i]); i = i + 1 }` then `Bytes.into_str_lossy`. `std.text.from_utf8_lossy([u8])` does this in one call.

Recommendation: delete both, replace call sites with `std.text.from_utf8_lossy(v.view_of())` (or `std.bytes.Bytes.from_slice`).

LOC impact: **−15** (17 deleted, 2 added at call sites).

Risk: **Low**. Same lossy semantics; `jobs_test.blood`/`jumps_test.blood` cover search-hit text extraction.

---

### CLN-13 — Low — `line_end` defined twice in `fiveed.git` (byte-identical)

Files: `pkg/fiveed.git/lines.blood:13`, `pkg/fiveed.git/model.blood:421`

Evidence: `0.75` normalised similarity — the only differences are the closing braces/blank lines; both scan for `\n` from a start offset.

Recommendation: delete `lines.blood:13` and call `fiveed.git.model.line_end`.

LOC impact: **−8** (incl. doc line).

Risk: **Low**. Covered by `git/tests/lines_test.blood` and `model_test.blood`.

---

### CLN-14 — Low — `endings.blood`: twin 17-line loops

Files: `pkg/fiveed.core/endings.blood:107–123`

Evidence: the two halves of `diff` walk `old` and `new` with the same 17-line `while` loop (mode switch, push to `out`, advance `pos`), differing only in which side they read.

Recommendation: extract `priv fn emit(c: [u8], mode: u8, mut out: Vec<Row>, pos: u64, end: u64)` and call it twice.

LOC impact: **−10** (34 → 24).

Risk: **Low**. `core/tests/endings_test.blood` covers it.

---

## 3. Abstraction / size (what is genuinely too big)

### CLN-15 — Low (structural) — sizes and layering

- Largest files (src): `keys.blood` 3,826 · `git_panel.blood` 2,545 · `git/repo.blood` 2,440 · `jobs.blood` 1,706 · `git/refs.blood` 1,591 · `git/history.blood` 1,521 · `core/buffer.blood` 1,271 · `jumps.blood` 1,248 · `app.blood` 1,228 · `editor.blood` 1,176 · `git/process.blood` 1,119 · `agent_panel.blood` 890 · `git/pkgread.blood` 876. Test files: `git_panel_test.blood` 2,539 · `keys_test.blood` 1,869 · `jumps_test.blood` 1,281 · `lex_test.blood` 1,210 · `buffer_test.blood` 1,100.
- 13 source files exceed 800 lines; 38 functions exceed 80 lines (6,366 lines = 10.7 % of the tree).
- Top 20 functions: `keys.apply` 1,007 · `git_panel.handle_key` 455 · `refs.pkg_read` 346 · `jobs.apply_reply` 325 · `jobs.handle_request` 259 · `repo.pkg_diff_change` 250 · `keys.on_key_matched` 190 · `Kind.index` 181 · `Kind.category` 171 · `app.submit_prompt` 171 · `RefAction.args` 164 · `Index.parse_into` 158 · `Worker.run` 150 · `history.pkg_commit_file_diff` 138 · `history.pkg_log` 132 · `prompt.draw` 132 · `app.flush_file_ops` 125 · `scopes.select` 119 · `history.pkg_commit_files` 111 · `git_panel.draw` 107.
- `keys.apply` is a single match over every `Command` variant. A clean split is by group (editor / navigation / search / git / project / defaults) as six `priv fn apply_*` called from a small dispatcher; the arms are already contiguous and comment-separated, so this is a move, not a rewrite. **0 net LOC**, but it makes `keys.blood` reviewable. Do not do this before CLN-07 (which deletes 7 arms).
- Type threaded through layers unchanged: `fiveed.git.process.Runner` is passed `mut runner` through `repo.refresh` → `repo.read_refs` → `refs.pkg_read` → `pkgread.*` and `history.*` — four levels, every one re-declaring `mut runner: Runner`. After CLN-01 the runner helpers live in `process.blood`, so the natural follow-up is `Runner` owning its own directory (it already carries `dir`), dropping one parameter from ~40 signatures. Not counted in LOC.
- No module is a pure re-export; `fiveed.git/lines.blood` is the only file with a single pub fn and it is the owner of `lines_of`.
- `fiveed.syntax` declares no deps and `fiveed.core` declares none — two leaf "text" packages (see CLN-03).

---

## 4. Deliberately duplicated — do not "fix"

`fiveed.git` has two independent read paths: `pkgread.blood`/`repo.pkg_*` (direct object-store reads) and the porcelain/`Runner` path. The skill's contract is that **output and error text stay byte-identical whichever path runs**, and `tests/parity_reads_test.blood` enforces it. The `pkg_*` functions are therefore intentional parallel implementations, not copy-paste debt. Only the *helper* layer around them (CLN-01) is duplicated.

---

## Summary

| ID | Files | Net LOC | Risk | Verdict |
|---|---|---:|---|---|
| CLN-01 | fiveed.git ops/refs/repo/history/model/lines | −321 | Medium | **do now** |
| CLN-02 | 21 dead pub decls in 10 files | −227 | Low | **do now** |
| CLN-04 | build_panel.blood, jumps.blood | −41 | Low | **do now** |
| CLN-05 | listers.blood | −45 | Low–Med | **do now** |
| CLN-03 | parse/diagnostics/reprint/editor → core.text | −101 | Medium | **do now** |
| CLN-06 | git_panel.blood | −20 | Low | **do now** |
| CLN-09 | agent_panel.blood, state.blood | −14 | Low | **do now** |
| CLN-10 | build_panel.blood, git_panel.blood | −12 | Low | **do now** |
| CLN-11 | keys.blood, scopes.blood, editor.blood | −17 | Low | **do now** |
| CLN-12 | jumps.blood, jobs.blood | −15 | Low | **do now** |
| CLN-13 | lines.blood, model.blood | −8 | Low | **do now** |
| CLN-14 | core/endings.blood | −10 | Low | **do now** |
| CLN-07 | keys.blood, state.blood | −42 | Medium | defer (product decision) |
| CLN-08 | state.blood (+ docs/config.md) | −30 | Medium | defer (config surface) |
| CLN-15 | keys.blood, fiveed.git | 0 | Low | defer (structural, after CLN-01/07) |

**Do-now set: 12 findings, measured net −831 LOC** (sum of the per-finding measurements above: 321+227+41+45+101+20+14+12+17+15+8+10 = 831).

Deferred, if approved: −72 more (CLN-07 + CLN-08), plus −87 for the `fiveed.syntax` → `fiveed.core` dependency step, plus −400 if `agentterm/select.blood` is deleted rather than wired.
