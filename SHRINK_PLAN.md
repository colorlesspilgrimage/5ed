> **Historical record (point-in-time).** This shrink plan is retained for context and is not current build, usage or maintenance guidance. See [README](README.md) and [docs](docs/README.md).

# Shrink plan

Goal: cut the codebase at least in half. Keep every feature.

## Metric

- Product code: tracked `.cpp`, `.h`, `.c` files under `src/`, without `*/tests/*` and the old lexer test harness. Tests do not count, so adding tests is free.
- Two numbers, both must halve: physical lines and code lines (not blank, not comment).
- Counting both stops formatting tricks. No joining lines, no brace-style changes, no packing statements.
- Baseline (`85607b4`): 181 files, 70,495 physical lines, 60,516 code lines.
- Target: at most 35,247 physical and 30,258 code lines.
- `scripts/count-lines.sh` prints the numbers. Every phase records them below.

## What "keep every feature" means

- All 257 commands stay, with the same names and behaviour. `bindings.5ed`, `config.5ed`, themes and `project.5ed` load as before.
- C++ syntax highlighting, code index, jumps, listers, search, build and compile-error jumping, layout, scrolling and undo behave as before.
- Developer tools that only produce checked-in files (`regen-lexer`, the keycode generator) are not features. They can go when what they produce stays correct.
- If a cut would change behaviour a user can see, it stops and goes to the owner first.

## Safety net (phase 0, before any cut)

- Golden command list (done): `src/custom/tests/golden/commands.txt` freezes the 257 commands (name, kind, description), sorted. `check-commands` fails when one is gone, its kind or description changed, or the count drops. A new command passes.
- Golden bindings, config, themes, project (done): ctest `golden` (`scripts/test-golden.sh`, program `test_golden`). It loads the shipped files headless with the real loaders: `dynamic_binding_load_from_file` and `setup_essential_mapping`, the built-in mapping, `load_config_and_apply`, `load_theme_file_into_live_set`, the `load_project` steps.
- It dumps the raw parse, every variable and getter value, every binding (map, key, modifiers, command, and the command the real lookup returns), the triggers per command, and every color of every theme. The dumps must equal `src/custom/tests/golden/*.txt`.
- It fails on a parse error, an unknown command, key or modifier in `bindings.5ed`, or a binding count that differs from the file.
- It then changes six inputs in a scratch copy (a theme color, a removed binding, an unknown command, a config value, a parse error, a project field) and checks that each one fails.
- After a wanted change: `FIVEED_GOLDEN_UPDATE=1 scripts/test-golden.sh . <build-dir>`, then review the diff.
- Found while freezing: `default_theme_name = "5ed"` matches no loaded theme (they are named `theme-5ed` and so on), so startup kept the built-in colors. Fixed after phase 5: a theme name now also matches `theme-<name>`, so the shipped `"5ed"` loads `theme-5ed` (its preproc color and scope tints differ slightly from the built-in colors).
- Golden lexer (done): `test_lexer_golden` (ctest `lexer-golden`) checks digests of the old generated lexer's tokens (kind, sub-kind, flags, range) on a frozen corpus, `src/base/tests/lexer_data/` (do not edit these copies), and on seeded fuzz inputs, `src/base/tests/lexer_golden.txt`.
- Golden screens (done): `scripts/compare-screens.sh <old-build-dir> <new-build-dir> [out-dir]`. 15 scenes. The first five: C++ sample with highlighting, command lister (Alt+x), vertical split with `sample.h`, theme switch with `theme_lister`, build panel (Alt+m). The others: open and new dialogs, line wrap on and off, the jump commands, `undo_all_buffers` and `redo_all_buffers` (`FIVEED_SCENES` picks scenes). Pixel-exact compare (`compare -metric AE`), PASS or FAIL per scene, screenshots and diffs in the out dir (default `/tmp/5ed-screens`).
- It needs `sway`, `grim`, ImageMagick and `wl_keys` (`--target build-tests`). Not in ctest or CI: pixels depend on Mesa and FreeType. Run it on one machine: baseline build of `master`, then the candidate.
- Each run copies the build to one fixed folder, with fixed work, XDG and HOME folders, so paths on screen match. A final Shift press makes 5ed draw after the lexer thread is done.
- Checked: the same build twice gives 0 different pixels in every scene, also across runs. A default keyword color changed by 1 fails the 3 scenes that show the default theme.
- The existing suite stays: the ctest tests (`ctest -N` lists them), Debug, Release and ASan/UBSan, plus the GUI smoke test.
- Every phase passes all of this before it merges.

## Phases (ordered by safety and size)

| Phase | Work | Estimated cut |
|---|---|---|
| 0 | Safety net above | +tests, no cut |
| 1 | Dead code, proved by the compiler and linker | 12-14K lines |
| 2 | Disabled and commented-out code (`#if 0`: 856 lines) | about 1K |
| 3 | Replace the generated C++ lexer and its generator with a hand-written lexer | about 10K |
| 4 | Consolidation: merge duplicate subsystems and helpers | 8-12K, to be surveyed |
| 5 | Comments and headers: stale upstream notes, banners, declarations left by phase 1 | 1-3K |

Phases 1 to 3 are mechanical and provable. They should reach about 35%. Phase 4 has to find the rest. Checkpoint after phase 3: re-measure, then rank phase 4 targets by lines per risk.

### Phase 1: dead code

- Evidence: `-Wunused-function` lists 205 unused `static` functions. `-ffunction-sections -Wl,--gc-sections,--print-gc-sections` lists 1,066 unreferenced functions, about 8.1K lines.
- The largest share is in `5ed_base_types.cpp`: 700 of the 1,066 functions, about 4.6K of its 7.1K lines.
- Next: `5ed_fancy.cpp`, `5ed_api_implementation.cpp`, `5ed_helper.cpp`, `5ed_token.cpp`, `5ed_stdio_file.h`, `5ed_table.cpp`.
- Repeat until nothing changes: removing a function can make its callees dead.
- Then remove types, macros, globals and declarations that only dead code used. Find them by deleting a candidate and checking that the build still passes.
- The unused-function warning becomes an error. `-Wno-unused-function` goes from `CMakeLists.txt` (item 8).
- Note: the C++ lexer and command functions are reached through tables. The linker sees them as used. Nothing reachable is removed by this phase.

### Phase 2: disabled code

- 23 `#if 0` blocks, 856 lines. Commented-out code blocks. Delete them.

### Phase 3: lexer

- Before phase 3: `src/base/generated/lexer_cpp.*` (5.9K, a generated state machine), the generator `src/custom/lexer_generator/` (4.3K), its C++ spec `src/custom/languages/5ed_cpp_lexer_gen.cpp` (1.1K) and its old test harness (0.5K). All four are gone.
- Replaced by one hand-written lexer, `src/base/5ed_lexer_cpp.cpp`, that emits the same `Token` stream: same `Token_Base_Kind`, `Token_Cpp_Kind` sub-kinds, flags and ranges, and the same resumable-state behaviour.
- Proof: the golden token streams from phase 0, `test_lexer`, and a differential fuzz test that runs old and new lexers on random and mutated input until the old one is deleted.
- New size: about 0.8K lines.

### Phase 4: consolidation (surveyed)

- The survey (after phase 3) found that duplication is small: about 2.6K redundant lines in the whole tree. Behaviour-preserving work alone reaches about -43% on code lines. 50% needs feature cuts.
- Owner decision: do the behaviour-preserving work (4a to 4c), then remove the features in 4d.
- 4a, mechanical (one PR, base and config area): operator prototypes with no definition and the vector types only they use; the keycode generator tool; one hash-table template for the 4 copied `Table_*` variants; the hook switch statements become an array; `date_time_format` becomes a fixed formatter; the `char` string width goes; theme and bindings loaders move to the Variables tree; forward declarations that ordering makes unneeded; the icon becomes an image file turned into a header at build time.
- 4b, mechanical (one PR, API and custom area): API boilerplate (`Models*` cast, ID lookups), the 8 `view_*` layout adapters, DLL leftovers (`App_Functions`); merge near-duplicate functions (open/new dialogs, undo/redo all buffers, scope/paren parsing, jump commands, cursor lean, keycode init, layout and overload families); short command families through one macro; single-caller helpers inlined where it reads as well.
- Kept on purpose: `string_looks_like_drive_letter` in the open dialogs (dropping it changes behaviour for names like `c:/`).
- 4c, structural (one PR each, after 4a and 4b): one translation unit for base, core, custom and platform (drops prototype headers; reverses ROADMAP item 3; done as 4c-1); custom works on core objects directly (API collapse); explicit per-buffer attachments instead of managed scopes; GL prototypes instead of the loader; the built-in mapping comes from an embedded `bindings.5ed` only if the golden `bindings-builtin` dump stays equal.
- 4d, features removed by owner decision: profiler (`profile_inspect`, core profile, `ProfileScope`), log graph (`show_the_log_graph`), project script generation (`setup_new_project`, `setup_build_sh`), the 6 miblo number and timestamp commands, the 5 example commands, the custom X11 error box (errors go to stderr), the XSETTINGS DPI probe. The golden command list is updated for exactly these.
- 4d-B, done (stage 2, agent B), the four feature groups below. No default key binding named any of these commands, so `ship_files/bindings.5ed`, the built-in mapping and the golden `bindings*.txt` files did not change. A user `bindings.5ed` that names a removed command shows the "Invalid command" error for that line (the loader skips the line).
  - Log graph: `show_the_log_graph`, `src/custom/5ed_log_parser.cpp` and `.h` (nothing else used the log parser; the core log and `LogEventF` stay), the globals `f_light_gray`, `f_gray` and `f_dark_gray`.
  - Project script generation: `setup_new_project`, `setup_build_sh`, `prj_setup_scripts`, `prj_generate_sh`, `prj_generate_project`, `prj_create_new_file` (the `O_EXCL|O_NOFOLLOW` guard), `prj_text_is_safe`, `prj_typed_fields_are_safe`, `prj_file_is_setup`, `prj_print_file_blocked`, `Prj_Setup_Status` and `Prj_Setup_Script_Flags`. Kept: `load_project`, `project_reprint`, `prj_stringize_*`, `prj_shell_quote` (also used by the config loader) and `prj_escape_string`. The config keys `default_flags_sh` and `default_compiler_sh` were later removed from `ship_files/config.5ed`: nothing read them. The stale `.regen` command left `project.5ed` (golden `project.txt`: 21 lines deleted and `commands[0] = compound 3` became `compound 2`).
  - miblo: `miblo_increment_basic`, `miblo_decrement_basic`, `miblo_increment_time_stamp`, `miblo_decrement_time_stamp`, `miblo_increment_time_stamp_minute`, `miblo_decrement_time_stamp_minute`, `5ed_miblo_numbers.cpp`, `boundary_base10`, `boundary_base10_colon`, `character_predicate_base10`.
  - Examples: `double_backspace`, `play_with_a_counter`, `display_key_codes`, `display_text_input`, `string_repeat`, `5ed_examples.cpp`, `event_is_dead_key`.
  - Tests: `check-security` lost its two setup checks (`setup-no-symlink-follow`, `setup-quote-typed-text`) and the harness that compiled the generators; it keeps `no-fixed-tmp-names` and `no-user-library-load`. `project-file` lost the generated-project parse and the hostile-project round trip; it keeps the version(1) parse, the limits, the escape round trip and gets a `prj_shell_quote` check. `gui-smoke` step 2 runs `duplicate_line` from the command lister and saves.
- New characterization tests come with each cut, as listed in the survey (hash-table random operations, date sweep, escape sequences, invalid-ID API defaults, hook defaults, extra compare-screens scenes for the open dialog, line wrap and the jump list).

### Phase 5: comments and declarations

- Done. Removed: the file header blocks (a file name, an upstream authorship banner and a date) replaced by one description line per file, the `// TOP` and `// BOTTOM` markers, the `////` banner lines and separators, runs of blank lines, an empty `#if`/`#else`/`#endif` in `5ed_command_map.h`, repeated `NOTE(allen)` and `TODO(allen)` prefixes, `--- start ---` and `--- end ---` markers, and long rants condensed to the one fact they carry (the translation system and `buffer_seek_character_class` TODOs). Kept: comments that say why, the lexer quirks, the config grammar, still-true TODOs and NOTEs, the credits for the Linux layer (Andrew Chronister, Alex Baines) and the FreeType code (insofaras), and the copyright lines in `LICENSE`. The MIT license needs only the notice in `LICENSE`, not a banner in each file. Forward declarations that nothing needs were already removed in 4a and 4c.

## Working rules

- One branch and one PR per phase (phase 4 may use more than one). CI green, then merge. Then the next phase starts from `master`.
- Phases 1 and 3 touch different files. They can run in parallel.
- Remove only what the compiler or linker proves dead, or what a golden or differential test proves equivalent.
- Every phase updates the progress table below and `ROADMAP.md`.

## Progress

| Phase | Physical | Code | Change | PR |
|---|---|---|---|---|
| Baseline | 70,495 | 60,516 | | |
| 1 and 2 | 59,341 | 50,047 | -11,154 physical (-15.8%), -10,469 code (-17.3%) | #11 |
| 3 (lexer), on top of 1 and 2 | 49,119 | 40,694 | -30.3% physical, -32.8% code since baseline (lexer alone: -10,235 / -9,364) | #12 |
| 4a, on top of 3 | 47,120 | 38,848 | -1,999 / -1,846 (icon data alone: -433 / -411, so -1,566 / -1,435 without it); -33.2% physical, -35.8% code since baseline. Theme and bindings loaders stay on the Config tree (the Variables tree drops error positions and changes duplicate and type handling) | |
| 4a and 4b together | 45,492 | 37,357 | 4b alone saved -1,628 / -1,491; -35.5% physical, -38.3% code since baseline | |
| 4c-1, one translation unit, on top of 4a and 4b | 44,361 | 36,293 | -1,131 / -1,064 (the prototype headers, the base prototypes, the base headers they left empty, `5ed_profile_static_disable.cpp` (no file included it) and include lists); -37.1% physical, -40.0% code since baseline. Release build (`-j4`, IPO): 6.1 s before, 7.1 s after; `-j1`: 7.9 s before, 7.1 s after. Same code: per-function assembly (`-O0`) of the old four units and the new one is identical except 15 functions that differ only in exception cleanup layout, line numbers in assert strings and one `const` read folded to its value | |
| 4c-2, API layer, on top of 4c-1 | 44,198 | 36,156 | -163 / -137 (a small part of the 1,000 / 900 estimated: the layer was already thin after 4b). 22 API functions and four single-caller helpers over them are gone: custom now calls the core function or reads the `Models` field at the one to three call sites (`buffer_exists` and `view_exists` became `api_file(app, id) != 0` and `api_view(app, id) != 0`). Left on purpose: the 120 API functions that resolve an ID and return a default for an invalid one (each custom caller would repeat that check and the `api` golden test could no longer freeze it), the managed scope and object functions (their own 4c item), and the helpers that stage 2 removes with their features. 37.3% physical, 40.3% code since baseline |
| 4d-C, X11 error box and XSETTINGS DPI probe, on top of 4c-2 | 43,908 | 35,943 | -290 / -213 (`linux_error_box.cpp` 187 lines; `linux_get_xsettings_dpi` 103 lines). `system_error_box` became a 4-line `system_fatal_error` that prints `Fatal Error: <text>` to stderr (the old function printed that line first too) and calls `exit(1)`, the old exit status. The DPI is always the old no-XSETTINGS fallback (screen pixels over millimetres, 96 when the server reports 0 mm); automatic HiDPI scaling from desktop settings is gone. `gui-smoke` checks the stderr line and status 1 with a copy of the binary that has no fonts folder. 37.7% physical, 40.6% code since baseline |
| 4d-A, profiler removed, on top of 4c-2 | 42,607 | 34,837 | -1,591 / -1,319; -39.6% physical, -42.4% code since baseline. Gone: the commands `profile_clear`, `profile_disable`, `profile_enable` and `profile_inspect` (253 commands remain, the golden list lost exactly those four lines); the files `custom/5ed_profile_inspect.cpp` and `.h`, `core/5ed_profile.cpp`, `base/5ed_profile.h` and `5ed_profile_macros.h`; the 44 `ProfileScope` and `ProfileBlock` sites and the `ProfileTL*` sites in core; `Models::profile_list`; the API function `get_core_profile_list` (one line gone from `api_golden.txt`); the profile fields and types of `Thread_Context`, and the `prof_allocator` argument of `thread_ctx_init`. No binding, setting or hook existed for the profiler (`bindings.5ed` and the built-in mapping name none of the four commands), so none is removed. A user `bindings.5ed` that names one of the four commands now gets the "Invalid command" error from the bindings loader. Helpers that only the inspector used and that the compiler then reported unused are gone: `draw_tool_tip`, `push_fancy_string_fixed`, `push_fancy_string_trunc`, `push_fancy_line(Arena*, Fancy_Block*, FColor)`, `get_fancy_string_width`, `fcolor_change_alpha`, the six-argument `push_fancy_stringf`, the `String_Const_u8` and `Name_Line_Column_Location` overloads of `jump_to_location`, the `Name_Line_Column_Location` overload of `get_jump_buffer`, `range_size(Range_u64)` and `rect_split_left_right_lerp`. `default_input_handler_init` lost its arena argument and its scratch block (they only named the profiler thread). The `lexer_data/*.txt` snapshots keep their profiler text on purpose (frozen lexer inputs). The golden screens of the 15 compare-screens scenes are pixel equal to the pre-shrink baseline | |
| 4d-B, features removed (log graph, project script generation, miblo commands, example commands), on top of 4c-2 | 42,127 | 34,446 | -2,071 / -1,710 (log graph and log parser -1,251 / -1,059; the 6 miblo commands -272 / -222; the 5 example commands -218 / -142; project script generation -330 / -287). 40.2% physical, 43.1% code since baseline. Commands 257 to 243 (14 removed, listed under 4d-B below) | |
| 4d, all of stage 2 together (A, B and C; per-agent rows above were measured separately on 4c-2) | 40,216 | 32,886 | -42.9% physical, -45.7% code since baseline. 239 commands remain (257 minus 4 profiler and 14 from 4d-B). Merging A and B left `ui_fallback_command_dispatch` (two overloads) unused, so both are removed too | |
| 5, comments and leftovers, on top of 4d | 38,277 | 32,883 | -1,939 physical, -3 code (the three lines of an empty `#if MAP_METADATA_ONLY`/`#else`/`#endif` in `5ed_command_map.h`; every other code line is unchanged); -45.7% physical, -45.7% code since baseline. Per-function assembly (`-O0`, one translation unit) before and after is identical for 1,929 of 1,929 functions except 13 that differ only in a line number: 4 log calls (`LogEventF` passes `__LINE__`) and 9 allocation sites (`push_array` and friends pass `string_u8_litexpr(__FILE__ ":" line ":")`, whose length changed because a line number lost a digit, for example 100 to 99). No golden file changed | |
| Later fixes: lexer chunk breaks, count-0 scope crash, theme name | 38,288 | 32,895 | +11 / +12. The lexer no longer carries literal flags across `lex_full_input_cpp_breaks` calls (a test now fails when chunked lexing differs from one call: 301 corpus inputs did before; the fuzz digests were regenerated, file and edge digests did not change). `get_managed_scope_with_multiple_dependencies` returns the global scope for no scopes or only the global scope (it crashed). `default_theme_name = "5ed"` now finds `theme-5ed`. |
| 5ed 1.1.0 (`6f67ae2`): features added since the row above | 53,681 | 48,159 | +15,393 / +15,264 of new features (Wayland-only platform, terminal and agent panes, Git panel, spawn layer, command deck). The 50% target applied to the 1.0 feature set; it is not re-based on the new code |
| Cleanup after the command deck, on top of 1.1.0 | 53,431 | 47,940 | -250 / -219. Dead code the linker or a whole-tree search proved unused (`linux_semaphore_wrapper.h`, nine base helpers and macros, `Range_u64`, `Global_Setting_ID`, `LINUX_FN_DEBUG`, the write-only Linux memory tracker and `system_memory_annotation`), and three duplicated input-loop blocks merged (lister navigation keys, the word-complete menu restart, `run_command_or_enqueue_ui`). New app test `query_inputs` covers the merged loops. `-Wall -Wextra` is clean; duplication of 8 or more lines is down to a handful of short loops |
