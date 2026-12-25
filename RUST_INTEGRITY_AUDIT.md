> **Historical record (point-in-time).** This audit is retained for context and is not current build, usage or security guidance. See [README](README.md), [docs](docs/README.md) and [SECURITY_AUDIT.md](SECURITY_AUDIT.md) for current orientation.

# Rust cutover integrity audit

Reviewed v2.0.0 (7298737) and master (28b5f46) for intentional slowdowns, obfuscation and misleading benchmark results. The Rust application and benchmark scripts match between those revisions. The C++ source tree matches the migration baseline (dfd2c38).

**No evidence of deliberate sabotage surfaced in the reviewed paths.** The changes below address observable behavior. Commit history helps explain how it arose but cannot establish intent.

## Findings

- **Repeated indentation work.** The indentation logic from 46c66f7 measured each nested opener from the start of its line. A line with many openers required quadratic scanning. Typed reindentation added in 67876e5 also used a full tokenization when the index was stale. Fix e98f49e advances columns once and streams tokens through the last affected line. An edit near the end of a file can still require scanning most of it.
- **Edits outside a selection.** The typing path used the old selection end after replacing the selection. Replacing a long identifier with a semicolon could change whitespace on the next line. The regression test in e98f49e reproduces this on the original code.
- **Missing performance measurements.** Commit 7d83d5a explicitly documented excluding idle timeouts. The comparison script could also omit a metric missing from the second input. Fix b5e4b54 rejects timeouts, unmatched measurements, changed units and workload sizes. The runner checks editor exit status, frame records and requested Git availability. Historical medians with excluded measurements cannot establish parity.

## Scope and limits

Checked benchmark-specific paths, waits, build settings, dependency sources, and first-party source and scripts for hidden formatting controls and opaque encoded payloads. This was a targeted review. It did not audit every dependency or establish the provenance of compiled release artifacts.

Run `python3 tests/test_bench.py` for validator regressions and `cargo test --workspace --locked` for editor regressions. Matching result files alone cannot prove the same commands succeeded in both editors. Confirm that both editors perform the intended operations before using fresh paired runs for cutover. The audit does not establish performance parity.

## Local verification

All 198 default Rust tests passed. The two ignored stress tests passed separately. The 300,000-operation editor test was stopped in debug mode and completed in 144.49 seconds in release mode. Its observed resident high-water mark reached at least 2.35 GiB and residency later fell below 800 MiB. This deserves profiling under a repeatable workload and does not establish a leak. Clippy, formatting, benchmark validator tests and the startup and idle harness checks passed.
