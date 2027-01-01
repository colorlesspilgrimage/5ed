# TUI pivot swarm plan

Status: active. Integration branch: `feat/tui-pivot` (cut from `origin/master` at `2a3bf89`).

## Objective

1. **Nuke the graphical UI.** 5ed is pivoting to a terminal UI (TUI). Delete the
   GPU/Wayland editor and every GUI-only asset, leaving the reusable core
   crates intact for a later TUI wave.
2. **Audit the surviving core** for optimisation opportunities, duplication,
   and feature overlap; land the accepted fixes after the prune.
3. **Plan a rewrite in Blood** (Anomaly's agent-first language, early
   pre-alpha): architecture, crate-by-crate port map, feasibility spike.

## Settled decisions (user, this session)

- Delete `crates/fiveed-ui` (drawing **and** its editor-logic modules),
  `crates/fiveed-render`, `crates/fiveed-platform`, `crates/fiveed-app`,
  shipped themes/fonts/shaders, GUI packaging, Wayland smoke tests, bench
  harness, design docs and their CI jobs. Keep the core crates:
  `fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`,
  `fiveed-syntax`, `fiveed-terminal`. The TUI is a **later wave** — this
  swarm does not scaffold it.
- GUI-only packaging (deb/rpm/Flatpak), Wayland smoke tests, bench harness
  and `docs/design/` go, together with their CI jobs.
- Analysis group: **read-only reports now** on the surviving core crates;
  remediation fix PRs land **after** the UI prune.
- Blood group: **planning only** — architecture doc, crate-by-crate port map,
  small proof-of-concept spike. No product code in Blood.

## Wave table

| Wave | Stream | Scope | Owned files |
| --- | --- | --- | --- |
| A | `ui-prune` | Delete GUI crates + assets + packaging/bench/docs; trim CI and scripts; keep workspace green | `crates/fiveed-ui`, `crates/fiveed-render`, `crates/fiveed-platform`, `crates/fiveed-app`, `ship_files/fonts`, `ship_files/shaders`, `ship_files/themes`, `packaging/`, `docs/design/`, `docs/screenshots/`, `docs/themes.md`, `CMakeLists.txt`, `build/`, `scripts/` (except `gen-docs.sh`, `check-docs.sh`, `test-check-docs.sh`, `count-rust-lines.sh`, `ci-apt-update.sh`), `tests/` (test_*.py, keep `reference/` only if still referenced), `.github/workflows/`, `Cargo.toml`/`Cargo.lock`, `README.md`, remaining `docs/` pages that reference deleted features, `crates/fiveed-config` only if a golden/test references deleted files |
| B1 | `audit-optimization` | Read-only audit of core crates: hot paths, allocations, algorithmic wins, measured baselines | `docs/plans/analysis/optimization.md` only |
| B2 | `audit-dedup` | Read-only audit: duplicated logic across core crates, single-source-of-truth candidates | `docs/plans/analysis/dedup.md` only |
| B3 | `audit-overlap` | Read-only audit: feature overlap / dead or redundant functionality in core crates | `docs/plans/analysis/feature-overlap.md` only |
| C1 | `blood-architecture` | Blood rewrite architecture + crate-by-crate port map (uses Blood's own skill/docs) | `docs/plans/blood/architecture.md` only |
| C2 | `blood-feasibility` | Install Blood, write and run a small PoC spike; document std/pkg capabilities relevant to a TUI editor | `docs/plans/blood/feasibility.md`, `docs/plans/blood/spike/` only |
| D | remediation | Fix PRs from B1–B3 reports, cut from freshly merged master | per report |

Waves A, B and C run in parallel (disjoint owned files). Wave D starts only
after A merges and B reports are reviewed.

## Acceptance gates

- Wave A: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`;
  `cargo test --workspace --locked`; `scripts/check-docs.sh "$PWD"`;
  `scripts/test-check-docs.sh "$PWD"`; `python3 tests/test_scripts.py`;
  `python3 tests/test_workflows.py`; `grep -r 'fiveed-ui\|fiveed-render\|fiveed-app\|fiveed-platform' crates .github` returns nothing.
- Wave B: report committed, findings ranked with file:line and effort; no
  product-code edits; `git diff --name-status` shows only the report path.
- Wave C: docs committed; spike compiles and runs (or its failure is
  recorded with the exact error); no product-code edits.

## Baseline (measured before the swarm)

- Product Rust lines: `crates/fiveed-ui` 25,618; `fiveed-terminal` 3,536;
  `fiveed-git` 3,122; `fiveed-syntax` 1,659; `fiveed-app` 1,395;
  `fiveed-core` 1,392; `fiveed-project` 1,312; `fiveed-render` 1,245;
  `fiveed-config` 566; `fiveed-platform` 529.
- Default branch: `master`; CI: `rust.yml` (lint, test, scripts, smoke),
  `packages.yml`, `release.yml`, `nightly.yml`.
