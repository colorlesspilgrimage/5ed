> **Historical record (point-in-time).** This resolution record was written before the TUI pivot removed the graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`). See [README](../../README.md) and [docs](../README.md) for the current tree.

# Audit resolution status (2026-12-24)

All findings from the four audit reports were implemented or explicitly scoped
as follow-up work. The workspace gates pass after merging:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- `python3 tests/test_bench.py`, `tests/test_scripts.py`, `tests/test_workflows.py`
- `scripts/check-docs.sh` and `scripts/test-check-docs.sh`

## Code quality (`code-quality.md`)

| ID | Status | Resolution |
| --- | --- | --- |
| H1 | Fixed | `FEATURES.md` rewritten for Rust; docs check validates active root docs and requires banners on historical root docs. |
| M1 | Fixed | `scripts/bench.sh` uses `5ed-rs`/Rust corpus with `--check-corpus`; CI test added. |
| M2 | Fixed | EGL config selection returns an error instead of panicking; selection seam tested. |
| M3 | Fixed | Syntax worker uses reliable pending forgets, purges queued jobs, and removes processed keys; tested. |
| M4 | Fixed (git path) | Typed `GitError`/`is_cancelled` replaces string matching. Config/render parse errors remain `String` where no caller needs variants. |
| M5 | Fixed | State-dependent unwrap/expect sites in UI, project, syntax, render, platform, terminal, and git paths use graceful fallbacks/`debug_assert` and tests. |
| M6 | Partially fixed | Incremental splits landed: `ui/start/` submodules, `ui/git/prompt.rs`, `draw/build_panel.rs` seams. Remaining `menus` and `git` state/draw splits are documented follow-up work. |
| M7 | Fixed | CLI parsing extracted and tested; render/platform helper tests added; nightly ignored-test workflow added. Coverage reporting was optional and not added. |
| M8 | Fixed | Root plans carry historical banners, line-count note rebaselined, docs tooling no longer reads the C++ managed-IDs header. |
| L1 | Fixed | `Config::assignments` is private with read accessors. |
| L2 | Fixed | Test-only wrappers gated with `#[cfg(test)]`; wide-argument allows removed or narrowed with context structs. |
| L3 | Fixed | Reader/worker-bridge queues bounded with shutdown/join; syntax worker joins on drop. |
| L4 | Fixed | `/build-rust/` added to `.gitignore`. |

## Deduplication (`dedup.md`)

| # | Status | Resolution |
| --- | --- | --- |
| 1 | Fixed | Shared choice/filter helpers in `query.rs`, `buffers.rs`, `completion.rs`, `navigation.rs`. |
| 2 | Fixed | `clean_limited`/`clean_lines` unified behind `bounded_clean`. |
| 3 | Fixed | Shared bounded git runner in `fiveed-git::process` used by start-screen git log. |
| 4 | Deferred | Cross-crate process-group abstraction would touch hardened shutdown paths; low-risk internal sharing landed in `fiveed-git` only. |
| 5 | Partially fixed | Shared mood-pill/spill sizing in `chrome.rs`/`deck.rs`/`draw/build_panel.rs`; `round_corner` kept pending screenshot verification. |
| 6 | Fixed | Core undo/redo and save preflight helpers factored. |
| 7 | Partially fixed | `scroll_up`/`scroll_down` share `scroll_rows`; mode dispatch kept separate because save/restore and query semantics differ subtly. |
| 8 | Fixed | Shared prompt/confirm helper for git panels; per-list key semantics stay explicit. |
| 9 | Fixed | Dead code/test-only wrappers cleaned up in `build.rs` and `menus.rs`. |

## Security — input/parser/UI (`security-input.md`)

| ID | Status | Resolution |
| --- | --- | --- |
| IN-01 | Fixed | Bounded wrap/row slicing, visible-prefix scans, and off-screen prefix skipping. |
| IN-02 | Fixed | Streaming KMP replace-all with fallible reserve and 100k replacement cap. |
| IN-03 | Fixed | Scope chain and UI scope collection capped; syntax `enclosing` bounded; palette cycle bounded. |
| IN-04 | Fixed | Config/theme parser value/list/node budgets and theme aggregate caps. |
| IN-05 | Fixed | Identifier/query caps, linear streaming KMP search, fallible prefix tables. |
| IN-06 | Fixed | Terminal reflow streams through a bounded rolling window and recycles rows. |
| IN-07 | Fixed | Bounded token/scope/indent work and lexer token budgets. |
| IN-08 | Fixed | Config word/agent/project/lister labels capped; full names kept for opening. |
| IN-09 | Fixed | Theme log text sanitized and capped for stderr. |
| IN-10 | Fixed | Core reads/reloads capped at 256 MiB. |

## Security — process/packaging/CI (`security-process.md`)

| ID | Status | Resolution |
| --- | --- | --- |
| P-01 | Fixed | Default Flatpak build no longer grants host filesystem or host-command access; host mode requires explicit `FIVEED_HOST_COMMANDS=1` in project/terminal/git; docs and CI assertions updated. |
| P-02 | Fixed | Group/other write bits always rejected; POSIX ACL write entries inspected for files and parent dirs. |
| P-03 | Fixed | rustup bootstrap pinned with SHA-256 verification; workflow lint test added. |
| P-04 | Fixed | Benchmark results use `mktemp`/symlink refusal and atomic replace; tests added. |
| P-05 | Fixed | Screenshot scripts use safe workdir creation and ownership/marker checks; tests added. |
| P-06 | Fixed | Start git helper uses process-group termination, bounded drain, reaping, and no detached reader. |
| P-07 | Fixed | Recents written atomically with `0600` temp file, fsync/rename, mode preservation, and error handling. |
| P-08 | Fixed | Privileged Flatpak job restricted away from untrusted fork PRs and permission assertions added. |
| P-09 | Fixed | Renderer GL objects created under RAII cleanup guard on error paths; tested. |
