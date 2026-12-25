> **Historical record (point-in-time).** This hardening plan is retained for context and is not current build, usage or maintenance guidance. See [README](README.md) and [docs](docs/README.md). The 20,972-line target below is historical and not an active gate; run `scripts/count-rust-lines.sh` for the current count (29,605 product lines at the 2026-12-24 audit).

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

## Results (two waves, merged to `master`)

### Commits

- Wave 1: perf `575ba94`, shrink `d516f79` `cd75db6` `20d325f`, security
  `aeda18a`; merge `0a4c2d7`.
- Wave 2: perf `f589349` `20565ae`, shrink `c6715c6` `dd016d7`, security
  `482167d`; merges `21ab02e` `403623e` on `master`.

### Performance — measured, not 20x

Wave 2 medians (3 runs, same host, old = `0a4c2d7`, new = merged wave 2;
wall-clock timings are noisy, small deltas are noise):

| Metric | old | new | factor |
| --- | ---: | ---: | ---: |
| agent_output time_to_print (20 MB) | 1618 ms | 614 ms | 2.64x |
| agent_output output_frames / draw_total | 22 / 106.5 ms | 11 / 53.6 ms | 2.0x |
| undo step_total / frames | 61.9 ms / 81 | 28.3 ms / 42 | 2.19x / 1.93x |
| type step_p95 / total | 1.253 / 115.2 ms | 0.917 / 100.5 ms | 1.37x / 1.15x |
| scroll step_p50 / total | 0.573 / 41.3 ms | 0.530 / 37.4 ms | 1.08x / 1.10x |
| search step_p50 / total | 0.586 / 11.8 ms | 0.496 / 10.3 ms | 1.18x / 1.15x |
| lister step_p50 / total | 0.808 / 9.9 ms | 0.746 / 9.0 ms | 1.08x / 1.10x |
| git_panel open / browse step_p50 | 0.509 / 0.348 ms | 0.421 / 0.286 ms | 1.21x / 1.22x |
| code_tree settled / RSS | 2946 ms / 178 MB | 2527 ms / 156 MB | 1.17x / 1.14x |
| open_large peak RSS | 265 MB | 212 MB | 1.25x lower |
| startup first_frame / settled | 136 / 220 ms | 143 / 221 ms | ~1.0 |
| draw_p50 (all scenes) | 3.8–6.8 ms | 4.2–6.8 ms | noise |

Cumulative against the earlier fresh baseline on this host (before wave 1):
scroll step_p50 0.879 → 0.530 ms (1.66x), scroll step_total 59.3 → 37.4 ms
(1.59x), reload step_p50 1.912 → 1.414 ms (1.35x), type step_total 115.2 →
100.5 ms (1.15x), undo step_total 61.9 → 28.3 ms (2.19x), agent_output
time_to_print 1618 → 614 ms (2.64x). Against the recorded reference medians in
`tests/reference/cutover/rust-median.tsv`: agent_output 3638 → 614 ms (5.9x),
undo total 103.8 → 28.3 ms (3.7x), startup 555/666 → 137/220 ms (3.9x/3.0x),
draw_p50 ~20 → ~4–6 ms (3–4x), type total 177.6 → 100.5 ms (1.8x).

Why 20x is not reached: `step_*` frames are dominated by vsync-bound software
GL (llvmpipe) draw and by sway/`wl_keys` round-trips; in-process CPU per event
is tens of microseconds. `draw` is dominated by present/finish, startup by GL
context plus shader JIT, and `agent_output` by the harness's fixed
`wl_keys`/shell overhead (~600 ms) plus the raw pty drain floor (~230 ms
measured), so 614 ms is at the harness floor. The frozen bench's idle settle
can hang when the equalizer shader animates on a focused window; wave-2
benchmarks used an external wrapper setting `style_shader_fps = 0` for both
old and new builds (benches/scenes were not changed; interactive defaults are
unchanged).

### Size — -20% not reachable without feature loss

Final `scripts/count-rust-lines.sh` total: **26,991** product lines (fiveed-ui
15,983; terminal 2,812; git 2,217; app 1,188; syntax 1,168; render 941; core
902; project 792; config 547; platform 441), against the wave-0 baseline of
26,215. The two shrink streams removed 726 lines of pre-existing code; perf
and security hardening added roughly 1,500 lines of real logic, leaving the
tree 776 lines above baseline and 6,019 above the 20,972 target. Both shrink
passes found no dead code or duplicated blocks left to delete: the remaining
bulk is dense behaviour (terminal parser/emulator/reflow, git operations,
drawing/layout, tests excluded), and even deleting every comment and blank
line (2,103) would still leave 24,888. Reaching -20% requires removing or
merging shipped features, which the plan forbids.

### Security — 26 findings fixed

`SECURITY_AUDIT.md` records SEC-01..SEC-26 across two waves (13 each): terminal
grid/CSI/REP bounds and UTF-8 control rejection; OSC title/control-char
sanitization; wrap and scan caps; project load-path budgets; start-screen git
timeouts and byte caps; UI label sanitization across build/git/lister/labels;
renderer glyph/surface clamps and GL symbol lookup; git `showSignature`
repo-config execution, force-refspec and strict-hash fixes; terminal
selection/watch bounds; config/project file size caps; theme/palette limits;
IME control filtering. 42 new test functions plus extensions to existing
tests cover the findings, including seeded parser fuzzers. Residual risks and
unchecked areas (offline dependency advisories, FreeType/GL drivers, git hooks
for explicit actions, path-check-to-spawn TOCTOU) are listed in the audit.

### Verification on the merged tree

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked --
-D warnings`, `python3 tests/test_bench.py`, `cargo test --workspace --locked`
and both docs checks pass; `cargo build --release --locked` succeeds.
`scripts/compare-screens.sh` against wave-1 renders (same scratch path name):
eight of nine states are pixel-identical; 05-git differs only in the rendered
scratch directory path (`perf2/compare-work` vs `final-work/compare-work`),
not in editor output.
