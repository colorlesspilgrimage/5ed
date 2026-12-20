# 5ed Full-Repo Remediation Plan

Source: `thermo-review-5ed-full.md` (thermo-nuclear-code-quality-review over the whole repo at `f4510af`).
Goal: bring the repository to the review's Approval Bar without changing user-visible behavior and without
weakening the low-level rigor the review called healthy.

## 0. Ground rules

- **Behavior freeze.** Every workstream keeps behavior identical: all tests, lexer/terminal goldens,
  docs checks, and the three Command Deck render checks must pass unchanged. Refactors do not mix with
  behavior changes.
- **Respect the "do not change" list** from the review (§ "Explicit do not change acknowledgements"):
  `fiveed-core` buffer/undo/anchors/file I/O, `fiveed-git` runner hygiene/task model, `fiveed-project`
  trust checks/jobs, `fiveed-terminal` PTY/limits, `fiveed-syntax` lexer boundaries, `fiveed-render`/
  `fiveed-platform` unsafe boundaries, `fiveed-config` parser/bindings semantics, `fiveed-app` event loop.
- **Every workstream names the finding IDs it closes** and must state which IDs are not closed (if partial).
- **Isolation & merge protocol (user convention).** Each workstream runs as a subagent in its own git
  worktree `/opt/data/repos/5ed-wt-<ws>` on branch `fix/<ws>` cut from current `origin/master`; it never
  touches the main tree and never pushes. It commits on its branch. After each wave, a **final merger
  subagent** merges all branches into `master` (resolving conflicts), validates the merged tree
  (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo test --workspace --locked`, `cargo build --release --locked`, plus the relevant extras listed
  below), pushes, watches Rust + Packages CI to green, and removes the worktrees/branches.
- **Environment.** `source /opt/data/sysroot-bootstrap/env.sh` before any cargo command (freetype
  pkg-config); release builds are heavy — generous timeouts. Render shots: `shot.sh`, `shot2.sh`,
  `shot3.sh` (adapt the EXE path to the worktree's `target/release/5ed-rs` for pre-merge render checks).
- **Plan document lives here** (`docs/design/plans/full-repo-remediation-plan.md`) and is committed with the
  first wave; keep it updated if a workstream's scope changes.

## 1. Target pass conditions (from the review verdict)

1. Explicit input-focus / query model; delete the ordered mode-probe ladder in `Editor::dispatch` (A1, A2, C1).
2. `Prompt`/query becomes a typed enum that owns its state and its choices; delete replace/open/multi/clipboard
   satellites and per-site `cmd` matches (A2, B2).
3. One typed command-spec/capability table (or centralized exhaustive helpers); remove `unreachable!()`
   partitions (B1, C2).
4. Stable `FileId` handles (or one central renumbering owner) + typed git list/item model (D1, D2);
   command source inside the Rust crate (D3); typed git hints/footers (D4).
5. Split `fiveed-ui/src/lib.rs` (<500-line modules), `fiveed-terminal/src/emulator.rs` (<700-line concern
   modules), `tests.rs` into domain test modules (E1–E3).
6. Fold duplicated canonical helpers into single owners: message log, chrome predicate, keycap formatter,
   style precedence, theme palette defaults, geometry constants (B3, F1, G1).

---

## 2. Workstreams and waves

Waves are sequential (wave N+1 starts from master after wave N is merged, validated and pushed).
Within a wave, streams run in parallel. File-ownership is listed to keep parallel streams disjoint; where
two streams in a wave necessarily share a file, that is called out (final merger resolves).

### Wave 1 — isolated refactors (no `fiveed-ui` production code except test split)

| Stream | Findings | Scope | Primary files | Acceptance |
|---|---|---|---|---|
| **W1-A `terminal-split`** | E2 | Split `fiveed-terminal/src/emulator.rs` (1,906 lines) into `cell.rs`, `screen.rs`, `parser.rs`, `input.rs`, keep `Emulator` as facade; move the dump/test helpers to a test-support module. Target `emulator.rs` < 700 lines. | `crates/fiveed-terminal/src/*` | Golden terminal dumps + `ascii_runs_match_bytewise_output` unchanged and passing; all workspace tests pass; fmt/clippy clean. |
| **W1-B `syntax-kind-table`** | F2 | Make `Kind` variants and `KINDS` come from one macro/table; add an alignment test asserting discriminants match indices. Lexer output identical. | `crates/fiveed-syntax/src/kind.rs`, `crates/fiveed-syntax/src/lib.rs` | Golden lexer digests unchanged; alignment test added; all tests pass; fmt/clippy clean. |
| **W1-C `render-font-metrics`** | F4 | Cache `ascender` in `Font::resize`; drop `size_metrics().unwrap()` from `text_in`; optionally share one FreeType `Library`. | `crates/fiveed-render/src/lib.rs` | No unwrap in hot text path; render smoke (`shot.sh` from a release build or render tests) unchanged; all tests pass; fmt/clippy clean. |
| **W1-D `command-source-rust`** | D3 | Move the command table out of `src/custom/5ed_command_list.h` into a Rust-owned source inside `fiveed-config` (data file or macro/const array); simplify `fiveed-config/build.rs` generation (or drop it if no longer needed); update `scripts/check-docs.sh`, `scripts/gen-docs.sh`, `scripts/test-check-docs.sh` to the new source; keep generated `Command` enum identical (same variants/order) and docs output identical. | `crates/fiveed-config/*`, `scripts/{check-docs,gen-docs,test-check-docs}.sh`, `src/custom/5ed_command_list.h` | `scripts/check-docs.sh "$PWD"` + `scripts/test-check-docs.sh "$PWD"` pass; workspace tests pass; fmt/clippy clean; docs diff empty. |
| **W1-E `ui-tests-split`** | E3 | Mechanically split `fiveed-ui/src/tests.rs` (1,948 lines, 77 tests) into domain modules under `src/tests/` (`mod.rs` helpers; `editing.rs`, `replace.rs`, `buffers.rs`, `panes.rs`, `listers.rs`, `themes.rs`, `git.rs`, `macros.rs`, `files.rs`, existing `session.rs`). No test content/behavior change, no production change. | `crates/fiveed-ui/src/tests.rs`, new `crates/fiveed-ui/src/tests/*.rs` (+ `#[cfg(test)] mod` wiring) | Exactly the same 77 tests still run and pass; workspace tests pass; fmt/clippy clean. |

Wave 1 merge: all 5 branches are disjoint (config/scripts vs syntax vs render vs terminal vs ui tests) → merge in any order, no conflicts expected.

### Wave 2 — UI boundary foundations (parallel, mostly disjoint)

| Stream | Findings | Scope | Primary files | Acceptance |
|---|---|---|---|---|
| **W2-A `palette-chrome-metrics`** | B3, D5, G1, G2, F1 (chrome/keycap/style parts), D4 (keycap + help typing) | Resolve theme+settings once into a typed `Palette` + `ChromeStyle` enum with one `Editor::chrome_style()`; one style-precedence helper (`menu_style`/`style` unified); delete the 31 `unwrap_or(0x…)` defaults and the 4 chrome predicates; extract `metrics` constants (`TITLE_STRIP_H`, `STATUS_BAR_H`, paddings…) used by layout + draw; one canonical keycap formatter (from `menus::keycap_text`/`hints::keycap`/`git/menu.rs`) in a shared module; typed git help rows. | new `crates/fiveed-ui/src/{palette,chrome,metrics}.rs` (names at agent's discretion); `draw.rs`, `menus.rs`, `layout.rs`, `deck.rs`, `hints.rs`, `window_chrome.rs`, `git/draw.rs`, `git/menu.rs` | Three render shots (`04-lister`, `05-git`, `07-buildresult`) unchanged; all tests pass; no string theme lookups left in draw code; fmt/clippy clean. |
| **W2-B `file-id`** | D1, F1 (message-log owner) | Introduce a stable `FileId` (newtype over monotonic key / arena) used by panes, jumps, hits, build output and satellite state (`replace`, `clipboard::Multi`, `completion`, `follow`); replace the two hand-written renumbering blocks with one owner; name the magic slots (`scratch: FileId`, `messages: FileId`) and add `Editor::log_to_messages(...)` replacing the two ad-hoc appenders (`agents.rs`, `themes.rs`). | `crates/fiveed-ui/src/{buffers,themes,files}.rs`, `replace.rs`, `clipboard.rs`, `completion.rs`, `follow.rs`, `navigation.rs`, `build.rs`, `agents.rs`, `lib.rs` (state types + helpers) | All tests pass; no `usize` file handles left in those holders; two renumber passes removed; fmt/clippy clean; render shots unchanged. |
| **W2-C `git-typed-model`** | D2, F3, D4 (footer/help structure if not fully in W2-A) | Replace the 9 integer `STATUS…/TABS` constants + `[Vec<Row>; LISTS]` + `tab: usize` / `sub: [usize; 5]` with `ListKind` enum + typed indexing; store `in_progress: Option<Op>` in `Snapshot` and emit typed `Item::Operation(Op)` instead of string-prefix matching (`"IN PROGRESS"`); model `Change.status` as small enum/struct, not `[u8; 2]` byte comparisons; remove stale `#[allow(dead_code)] // SCAFFOLD` on `ui/git.rs:50`. | `crates/fiveed-git/src/{lib,ops}.rs`, `crates/fiveed-ui/src/git.rs`, `git/*.rs` (files/draw/menu) | Git tests + git panel render (`05-git`) unchanged; no integer list indices left; no label-prefix dispatch; fmt/clippy clean. |

Wave 2 conflicts: W2-A and W2-C both touch `git/draw.rs` (palette defaults vs `Item::Head` colour) — merge order W2-A → W2-C and let the merger re-apply the small git colour change on the Palette API. W2-B touches `lib.rs` types; W2-A avoids `lib.rs` where possible. Final merger resolves anything small.

### Wave 3 — UI core structural refactor (sequential sub-steps in ONE workstream, `ui-core`)

Wave 3 is deliberately one stream (ordered internal steps) because all steps converge on `lib.rs`,
`menus.rs`, `editing.rs`, `themes.rs` — splitting it across parallel worktrees would triple conflicts.

| Step | Findings | Scope | Acceptance |
|---|---|---|---|
| **W3-1 `command-spec`** | B1, C2 | One `CommandSpec`/`CommandKind` table (or `command.rs` module of exhaustive helpers) replacing the ~9 overlapping `matches!(cmd, …)` lists (notepad snap, agent allowlist, replace-prompt clear list, clipboard group + `needs_selection`, lister list, location families, motion/deletion modes, scope selection, prompt labels, manual-input list); typed intents for direction/seek/boundary; move `execute` arms into owning modules (`editing.rs`, `code.rs`, `files.rs`, `layout.rs`, `build.rs`, `navigation.rs`); remove `unreachable!()` partitions (`lib.rs:855`, `editing.rs:208/283`, `themes.rs:232`). | `crates/fiveed-ui/src/command.rs` (new), `lib.rs`, `menus.rs`, `navigation.rs`, `editing.rs`, `code.rs`, `macros.rs`, `clipboard.rs`, `themes.rs`, `open.rs` | All tests pass; `rg 'matches!\(.*cmd'` sites reduced to the table/typed dispatch; no `_ => unreachable!()` in command dispatch; render shots unchanged. |
| **W3-2 `query-enum`** | A2, B2, C1 | Replace `Prompt { cmd, input, selected, open }` + satellites (`replace`, `open.create`, `clipboard.multi` prompt state, `build.pending`, Y/N confirm) with a closed `Query` enum owning state, `activate`, `key`, and a single `choices(&Editor) -> Vec<Choice>` used by Up/Down count, lister rows and Enter resolution; delete the `ask` exception list and the five duplicate choice providers; fold the focus-dependent guards from `clipboard::needs_selection`, `macros.rs`, `layout.rs` into the owner. | `lib.rs` (prompt/ask/dispatch/answer), `menus.rs` (row construction reads `choices()`), `open.rs`, `replace.rs`, `clipboard.rs`, `build.rs` (approval), `macros.rs`, `navigation.rs`, `completion.rs`, `buffers.rs` | All tests pass (behavior identical: lister hints, query bar, git prompt, page/selection, Y/N confirms); no `Prompt.cmd` switches outside `Query`; render shots unchanged. |
| **W3-3 `focus-and-split`** | A1, E1, G3 | Replace the ordered dispatch probe ladder with an explicit `Focus`/InputMode owner (each mode returns handled/not); split `lib.rs` (1,441 lines) into `<500`-line modules (`editor.rs`, `input.rs`, `commands.rs`, `pointer.rs`, `worker_bridge.rs`, wiring in `lib.rs`) and split `draw.rs` (545-line `draw`) into `panes.rs`, `bars.rs`, `markers.rs`, `build_panel.rs` behind a short frame orchestrator; prefer tests driving `input`/`run`/`poll` instead of poking private fields. | `lib.rs`, new modules, `draw.rs` (+ new draw modules), `layout.rs`, `agents.rs`, `macros.rs`, `clipboard.rs` | `lib.rs` < 500 lines; no file over 1k lines in ui; input dispatch is one explicit owner; all tests pass; render shots unchanged; fmt/clippy clean. |

Wave 3 acceptance overall: full workspace fmt/clippy/test/release + three render shots + no new unwraps/panics on the hot paths touched; then a fresh full-repo thermo review to confirm APPROVED.

---

## 3. Deferred / needs a decision

- **F5** — design records consolidated under `docs/design/` (`command-deck/` mockups and plan, `taste/`
  canvases, `plans/` design and audit records). The vendored `.claude/skills/` design skill pack that
  was then kept at the repo root has since been removed. See `docs/design/README.md`.
- **G3** — optional test refactoring toward public input paths (already partly in W3-3); not a blocker.
- **Anything in the review's "do not change" list** — explicitly out of scope.

## 4. Done definition

- Waves 1–3 merged to master, each wave validated (fmt, clippy `-D warnings`, workspace tests, release
  build, docs checks where touched, three Command Deck render shots, Rust + Packages CI green).
- A fresh thermo-nuclear-code-quality-review over the full repo returns **APPROVED** against the Approval
  Bar (or the residual findings are documented and accepted by the user).
- Plan document updated with the final status per workstream (id → branch commit → closed).

## 5. Final status (completed)

- **Wave 1** (merged `68a12db`): W1-A terminal-split `1b2e517` · W1-B syntax-kinds `8380892` · W1-C render-font `f978e44` · W1-D command-source `6b17a3f` · W1-E ui-tests-split `e2a251a` — E2, F2, F4, D3, E3 closed.
- **Wave 2** (merged `505739e`): W2-A palette-chrome-metrics `cc1c3d7` · W2-B file-id `9061ede` · W2-C git-typed-model `5d64046` — B3, D5, G1, G2, F1, D4, D1, D2, F3 closed (one `git/draw.rs` import conflict resolved by the merger).
- **Wave 3** (merged `73a47f9`, fast-forward): W3-1 command-spec `dcad3fd` · W3-2 query-enum `3430d7a` · W3-3 focus-and-split `73a47f9` — B1, C1, C2, A1, A2, B2, E1, G3 closed. `lib.rs` 1,490 → 55 lines; `draw.rs` split; no Rust file over 1,000 lines.
- **Final full-repo thermo review at `73a47f9`: APPROVE** (report: `thermo-review-5ed-final.md`). All six pass conditions verified in the tree; CI green (Rust + Packages).
- Non-blocking residuals recorded R1–R7 in the final report — top item: handler arms still re-list spec-classified commands and `.expect()` the lookup (`editing.rs`, `code.rs`), the best remaining simplification; `command.rs` at 984 lines (split its tests before 1k); identifier predicate still triplicated. G3 remains deferred; F5 addressed (design records under `docs/design/`; the `.claude/skills/` pack kept at the root at the time has since been removed).
