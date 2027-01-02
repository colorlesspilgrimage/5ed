# Blood port execution plan

Status: complete — M0–M7 landed; the Rust crates were retired at M7
(`crates/`, `Cargo.toml`, `rust-toolchain.toml` deleted; golden fixtures and
`commands.tsv` moved under `blood/`). Follows `docs/plans/blood/architecture.md` (C1),
`docs/plans/blood/feasibility.md` (C2) and the decision cards settled
2027-01-01.

## Decisions (locked)

| Question | Decision |
| --- | --- |
| Rust TUI before Blood? | No. Go straight to Blood; the Rust crates stay as reference/fallback until parity (M7). |
| Text model | Hybrid: bytes in storage (byte-oriented gap buffer, non-UTF-8 files stay editable), UTF-8 view/editing layer on top (`fiveed.core.text`). |
| First milestone | M0 — buffer and file, headless (`fiveed.core.buffer`, `.endings`, `.file`, `.text`), `blood test` on the re-expressed core corpus. |
| Code location | `blood/` workspace in this repo beside the Rust crates until cutover. |
| `std.sys` gaps (process-group kill, ACL xattr trust) | Decide at M4/M5; narrow FFI allowed in `fiveed.proc` / `fiveed.project` if needed. No FFI in M0–M3. |
| Rust optimization leftovers | Rust crates frozen as the reference spec — no more Rust perf work. |
| Benchmarks | Skip; no new Rust timing harness. |
| Port testing | Re-express each crate's Rust tests as Blood tests phase by phase — they are the spec. |
| F9 (View vs Anchor) | One position mechanism in the Blood design: `AnchorId` slot table in the buffer; `View` is plain cursor offsets, no second tracker. |
| Toolchain | Pin Blood `0.0.30` in `blood/workspace.blood`; `blood update` bumps are deliberate, not automatic. |
| M2 highlighter | Port the Rust `Lexer`/`Kind` faithfully (no `pkg/syntax` dependency; golden corpus stays the spec). Confirmed by the user (2027-01-01). |
| M4 git reads | Split as architecture §2.4 recommends: reads on `pkg/git` + `pkg/diff` where parity holds (probe in `docs/plans/blood/m4-git-contract.md`: status, ignore, diff, log, refs, merge-base exact), porcelain fallback on `std.sys.Process` for reflog and non-UTF-8/split-index/sparse/reftable cases; all writes on `std.sys.Process`. Confirmed by the user (2027-01-01). **As implemented in M4:** only status goes through `pkg/git` (with porcelain fallback whenever the index has A/D/R/C because `pkg/git` does not pair renames); diff/log/refs/history reads use the bounded porcelain runner, as in Rust. **Follow-up done:** diff previews, linear log walk, commit reads, refs and op detection now go through `pkg/git` + `pkg/diff` with fail-closed porcelain fallback for reflog, graph/merge logs, renames, split/sparse/reftable, non-UTF-8 paths and guarded config (`docs/plans/blood/m4-git-contract.md` "M4 follow-up"). |
| M4 process-group kill | Narrow FFI in `fiveed.proc` (`killpg`, `setpgid` via `ffi: Ffi { symbols: [...] }`), mirroring Rust `fiveed-proc`; `std.sys.Process.kill` cannot signal a group. Confirmed by the user (2027-01-01). |
| M5 project trust check | Narrow FFI in `fiveed.project` — `ffi: Ffi { symbols: ["geteuid", "getxattr", "lstat", "stat"] }` via a `TrustSys` extern service (std.sys.Stat has no uid; std.os.Libc has no getxattr/geteuid; has_extended_acl checks only the default ACL, not `system.posix_acl_access`). Any failure in the check fails closed (untrusted / refusal message). Architecture §2.5 fallback (refuse to load without the check) is the fallback if this FFI ever stops being acceptable. Confirmed by the user (2027-01-01). |
| M6 app shell manifest | `fiveed.app` declares `ffi: Ffi {}` (needed to `provide { std.os.Libc }`), `Dep { name: "tui", caps: [.Env], allow_ffi: true }` plus `allow_ffi: true` on `terminal`, `fiveed.git`, `fiveed.project`, `fiveed.agentterm`, and `ui.tokens` direct (for `Theme.Dark`). **No workspace `Grant` is needed** for locked-package deps (`tui`/`terminal` are locked packages, not workspace members) — architecture §2.7's `Grant { via: ["tui","terminal"], … }` is not required. Binary: `blood build fiveed.app.main -o <out>`. `main` provides `std.sys.Env = std.sys.Env.Snapshot` (Host's `SystemEnv` is not `Shareable`, so `fork` workers cannot use it). |
| M7 cutover | Delete `crates/`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `deny.toml`, `src/`; move the fixtures Blood tests read to `blood/fixtures/{syntax,app,config}/` and `commands.tsv` to `blood/pkg/fiveed.config/data/`; CI is `.github/workflows/blood.yml` (+ `nightly.yml` for `--tag slow`) installing Blood 0.0.30 from the pinned GitHub release tarball (`sha256 634709a5…`, no pipe-to-shell) with jobs check/test, build, and scripts/docs/workflow tests. `scripts/gen-docs.sh` reads the moved `commands.tsv`. |

## Layout

```text
blood/
├── workspace.blood          workspace, toolchain pin
├── AGENTS.md                "blood guide / blood check / blood test" note
└── pkg/
    └── fiveed.core/
        ├── package.blood    name fiveed.core, caps [] (file uses .Fs)
        ├── buffer.blood     gap buffer, split line index, undo/redo, anchors, search
        ├── endings.blood    line-ending detect/normalize
        ├── file.blood       Document lifecycle, stamp, atomic save (needs std.sys.Fs)
        ├── text.blood       UTF-8 view layer over byte storage
        └── tests/
            ├── buffer_test.blood
            ├── endings_test.blood
            ├── file_test.blood
            └── text_test.blood
```

Later milestones add `blood/pkg/fiveed.config`, `fiveed.syntax`, `fiveed.git`,
`fiveed.project`, `fiveed.agentterm`, `fiveed.app` per the architecture doc.
Rust crates under `crates/` are not edited (frozen spec); their tests stay
green in CI as the reference.

### Hybrid text model in practice

- `fiveed.core.buffer` is byte-oriented, like the Rust `Buffer`: byte offsets
  everywhere, no `str` requirement, `std.bytes.Bytes`/`Vec<u8>` storage.
- `fiveed.core.text` is the UTF-8 view layer that used to live in the deleted
  `fiveed-ui` crate (`ident.rs`, `code.rs`, `wrap.rs` at git rev `2a3bf89`):
  char-boundary next/prev, word/identifier classification, display width
  (`std.text.str_width`), line-wrap helpers. The TUI and editor commands call
  through this layer; the buffer never assumes UTF-8.
- `pkg/ui/doc` is not used for storage. It may be used for text inputs in the
  shell later.

### Single position mechanism (F9)

`Buffer` owns a slot table (`[Option<u64>]`) and hands out `AnchorId(u32)`.
`anchor()`, `release()`, `apply()` updates live slots. `View { cursor, mark }`
is two plain byte offsets passed into `edit`; it is not a tracked object.
Do not port the Rust `Rc<Cell<usize>> + Weak` anchor or a second tracker.

## Test corpus for M0

Rust tests to re-express (the spec):

- `crates/fiveed-core/src/lib.rs` (5 inline tests: line index, search, etc.)
- `crates/fiveed-core/src/file.rs` (1 inline test)
- `crates/fiveed-core/tests/edit.rs` (15)
- `crates/fiveed-core/tests/fuzz.rs` (2, property-style → `std.Tape`)
- `crates/fiveed-core/tests/safety.rs` (13, including the 256 MiB cap and
  reload/truncation cases)
- `crates/fiveed-core/tests/session.rs` (3, the `#[ignore]` heavy one runs in
  nightly — port it too, marked heavy if Blood has that notion)
- deleted `fiveed-ui/src/ident.rs` tests (git show `2a3bf89:...`) for the
  text layer.

Use `std.sys.MemFs` for file tests, `std.Tape` for fuzz/property cases,
`std.tasks.Tasks.Deterministic` where workers appear later. Golden/fuzz
corpora from `crates/*/tests` are the reference for later milestones.

## M0 waves

| Wave | Stream | Scope | Owned files |
| --- | --- | --- | --- |
| M0.0 | `blood-core-contract` | Blocking. Create the `blood/` workspace, `fiveed.core` package, module files with public type/function signatures and compiling stubs (`blood check` clean, `blood test` runs an empty placeholder), `AGENTS.md`, toolchain pin. | `blood/**` |
| M0.1 | `blood-buffer` | `fiveed.core.buffer` + `tests/buffer_test.blood` (buffer, line index, undo/redo, edit groups, anchors, search, reload diff, cap) | `blood/pkg/fiveed.core/buffer.blood`, `blood/pkg/fiveed.core/tests/buffer_test.blood` |
| M0.2 | `blood-file` | `fiveed.core.endings` + `fiveed.core.file` + `tests/endings_test.blood`, `tests/file_test.blood` | `blood/pkg/fiveed.core/endings.blood`, `file.blood`, those two test files |
| M0.3 | `blood-text` | `fiveed.core.text` + `tests/text_test.blood` (char boundaries, word/ident classification, width, wrap helpers from deleted `fiveed-ui` at `2a3bf89`) | `blood/pkg/fiveed.core/text.blood`, `blood/pkg/fiveed.core/tests/text_test.blood` |

M0.1–M0.3 are cut from the M0.0 merge and run in parallel against the frozen
contract; they may add private helpers inside their own files but must not
change signatures another stream compiles against — report needed contract
changes to the parent/merger instead. The merger wires them and runs the
combined gate.

### Gates

- `blood check` and `blood test` in `blood/` (workspace root) — must be green;
  report exact commands and output.
- Rust gates unchanged (Rust crates are not touched in M0):
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked
  -- -D warnings`, `cargo test --workspace --locked`, `scripts/check-docs.sh`,
  `scripts/test-check-docs.sh`, `python3 tests/test_scripts.py`,
  `python3 tests/test_workflows.py`.
- M0 exit criteria: buffer round-trip vs a reference model, line index exact
  after 1,000 edits near the top, reload-diff anchors, 256 MiB cap, endings
  normalize no-op path, atomic save/reload under `MemFs`, text layer boundary
  cases — all as Blood tests.

## Remaining questions to answer during M0 (from architecture §7)

1. `blood test` on a package whose only cap is `.Fs`; `std.sys.MemFs` coverage
   for reload/save tests.
2. `std.sys.Stat` field names (mtime/ino without FFI).
3. Deterministic cancel for `scope`/`fork` workers (`Tasks.Deterministic`).
4. `tui.TestApp` vs the deleted terminal `cases.rs` harness (M3/M6).
5. `pkg/git` parity on a fixture repo (M4).
6. `fails { E }` with ~15 variants ergonomics (M4).
7. `blood build` with a 7-package workspace + one binary (M6).

## Later milestones (from architecture §6)

M1 config (parse, bindings, paths, `commands.tsv` generator) → M2 syntax
(lex, index, worker; decide `pkg/syntax` adoption) → M3 agentterm
(`pkg/pty` + `pkg/vt` + `pkg/watch`) → M4 git (`pkg/git` reads,
`std.sys.Process` writes; resolve group-kill) → M5 project (trust check FFI,
builds, diagnostics) → M6 app shell (`pkg/tui`, parity checklist, golden
frames) → M7 cutover and retire the Rust crates.
