# Hardening plan: performance, size, security

Three parallel workstreams on the Rust 5ed editor (`crates/`, binary
`5ed-rs`, shipped as `5ed`), all behaviour-preserving: every shipped feature,
command, setting, binding, theme and file format keeps working. Baseline is
`master` at `ec65a1f` (v2.0.1 plus the docs screenshot harness).

## Goals and metrics

1. **Performance: 20x.** Measured with the repo's own frozen workload suite
   (`scripts/bench.sh` / `bench-median.py`, headless Sway). The suite currently
   reads the retired C++ tree for its large-file corpus (`src/custom/...`);
   the corpus is switched to the Rust tree so the suite runs again, keeping
   every scene and workload size fixed. Report measured factors per metric
   honestly (a vsync-bound `draw` metric cannot drop 20x; CPU work can).
   Primary targets: `step_*` totals and p50 for `type`, `undo`, `scroll`,
   `search`, `reload`, `lister`, `git_panel`, `agent_output`; `startup`
   first-frame/settled; `open_large` load; peak RSS where possible. Micro
   benchmarks for hot functions live in tests where an end-to-end scene cannot
   isolate them.
2. **Size: -20%.** Metric: product Rust lines under `crates/`: all `.rs` files
   excluding `*/tests/*`, `tests.rs`, and inline `#[cfg(test)]` modules.
   Baseline: **26,215 lines** (fiveed-ui 15,950; terminal 2,662; git 2,165;
   app 1,151; syntax 981; core 833; render 770; project 747; config 517;
   platform 439). Target: **20,972 lines or fewer** (cut 5,243). Tests do not
   count toward the size, so adding tests is free. No formatting tricks (no
   joining lines or packing statements); no feature or behaviour removal.
3. **Security: thorough test and fix.** Threat model: untrusted files,
   repositories, configs, themes, terminal output and agent/build output the
   editor reads or renders. Cover parsers (config/themes/bindings/project/
   terminal escape streams/syntax), file loading (binary, huge, weird
   encodings, no trailing newline, NUL bytes), git panel (hostile refs,
   branch names, file names, messages, injection via paths or `-` arguments),
   command/process launching (argument handling, environment, quoting),
   path handling, panics/DoS on malformed input, and the `unsafe` blocks in
   render/platform. Write regression tests for every finding and fix it.
   Record findings in `SECURITY_AUDIT.md` (severity, impact, fix, test).

## Workstreams (wave 1, parallel, each in its own worktree)

| Stream | Branch | Worktree | Primary scope |
| --- | --- | --- | --- |
| perf | `perf/swarm` | `/home/samh/Work/5ed-wt-perf` | `crates/fiveed-render`, `crates/fiveed-app`, `crates/fiveed-syntax`, `crates/fiveed-terminal`, hot paths in `crates/fiveed-ui`, `scripts/bench*.sh` corpus fix |
| shrink | `shrink/swarm` | `/home/samh/Work/5ed-wt-shrink` | dead code, duplication and consolidation across all crates; `scripts/count-rust-lines.sh` |
| security | `security/swarm` | `/home/samh/Work/5ed-wt-sec` | fuzz/regression tests + focused fixes across all crates; `SECURITY_AUDIT.md`, `crates/fiveed-terminal` parser/emulator, `crates/fiveed-config`, `crates/fiveed-project`, `crates/fiveed-git`, `crates/fiveed-ui` input/parse paths |

Children run in parallel; they may touch overlapping files (the final merger
combines intents, keeping both sides). Each child commits on its own branch
when its own gates pass, never switches branches, never touches the main tree
or a sibling worktree, and does not push.

## Gates (every stream, and the merger)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 tests/test_bench.py
cargo test --workspace --locked
scripts/check-docs.sh "$PWD" && scripts/test-check-docs.sh "$PWD"
```

Plus, for the merger after merging all three: `cargo build --release --locked`,
`scripts/smoke-rust.sh` under headless Sway (or a targeted harness check if
the full smoke is too slow), render comparison via `scripts/compare-screens.sh`
for visual regressions, and the performance bench re-run (median of runs) with
before/after numbers recorded. Known-flaky tests: `fiveed-core/tests/safety.rs`
reload test and `fiveed-terminal` watch test; rerun standalone if they fail.

## Delivery waves

| Wave | Contents | Exit gate |
| --- | --- | --- |
| 0 | This plan committed and pushed; baseline product-line count; worktrees cut | plan on `origin/master` |
| 1 | perf, shrink, security in parallel worktrees | each stream green and committed |
| 2 | Merger merges the three branches into `master`, resolves conflicts, runs all gates + release build + screens/bench spot checks, updates this doc's results and `SECURITY_AUDIT.md` status, pushes | `origin/master` matches local, CI green |

## Honest reporting

Every stream reports measured results (before/after numbers from real runs),
not claims. If a goal (20x, -20%) is not fully met, the stream reports the
achieved number, what remains, and why. Behaviour is frozen: if an
optimization or shrink would change user-visible behaviour, drop it.
