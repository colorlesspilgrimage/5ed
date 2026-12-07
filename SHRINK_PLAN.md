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
- C++ syntax highlighting, code index, jumps, listers, search, build and compile-error jumping, profile inspector, layout, scrolling and undo behave as before.
- Developer tools that only produce checked-in files (`regen-lexer`, the keycode generator) are not features. They can go when what they produce stays correct.
- If a cut would change behaviour a user can see, it stops and goes to the owner first.

## Safety net (phase 0, before any cut)

- Golden command list: the 257 names in a frozen file. A test fails if one goes missing.
- Golden bindings: every command in `ship_files/bindings.5ed` resolves. No unknown-command error.
- Golden config: load the default config, every theme and this repo's `project.5ed`, dump the values, compare with a frozen dump.
- Golden lexer: lex every source file in the tree with the current lexer and freeze the token stream (kind, sub-kind, flags, range).
- Golden screens: under Xvfb, screenshot fixed scenes (C++ file with highlighting, a lister open, a split with a build panel, a theme switch). Compare pixels with the pre-change binary.
- The existing suite stays: 15 ctest targets, Debug, Release and ASan/UBSan, plus the GUI smoke test.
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

- Today: `src/base/generated/lexer_cpp.*` (5.9K, a generated state machine), the generator `src/custom/lexer_generator/` (4.3K), its C++ spec `src/custom/languages/5ed_cpp_lexer_gen.cpp` (1.1K) and its old test harness (0.5K).
- Replace with one hand-written lexer that emits the same `Token` stream: same `Token_Base_Kind`, `Token_Cpp_Kind` sub-kinds, flags and ranges, and the same resumable-state behaviour.
- Proof: the golden token streams from phase 0, `test_lexer`, and a differential fuzz test that runs old and new lexers on random and mutated input until the old one is deleted.
- Expected new size: 1-1.5K lines.

### Phase 4: consolidation (survey first)

- After phases 1 to 3, rank the remaining files by lines and look for duplicates: several hash tables, string builders and list types; four string widths (`char`, `u8`, `u16`, `u32`) where one or two are used; helper wrappers in `5ed_helper.cpp` that repeat core API calls; layout and delta rules with near-identical variants.
- Each candidate gets: lines saved, risk, and the golden test that covers it.
- Cut in order of lines per risk. Re-check the metric after each cut.

### Phase 5: comments and declarations

- Remove upstream notes that no longer apply, banner lines, and forward declarations that nothing needs. Keep comments that explain why.

## Working rules

- One branch and one PR per phase (phase 4 may use more than one). CI green, then merge. Then the next phase starts from `master`.
- Phases 1 and 3 touch different files. They can run in parallel.
- Remove only what the compiler or linker proves dead, or what a golden or differential test proves equivalent.
- Every phase updates the progress table below and `ROADMAP.md`.

## Progress

| Phase | Physical | Code | Change | PR |
|---|---|---|---|---|
| Baseline | 70,495 | 60,516 | | |
| 1 and 2 | 59,341 | 50,047 | -11,154 physical (-15.8%), -10,469 code (-17.3%) | |
