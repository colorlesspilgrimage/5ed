# Audit pass — security hardening, cleanup, idiomatic Blood

Base: `master` @ `353af58` (after PR #162). Integration branch: `audit/swarm-pass`.

Three themes, one pass over the Blood workspace under `blood/` (10 packages,
~36k source LOC):

1. **Security hardening** — untrusted input (files, repos, configs, agent and
   build output, terminal replies) must not panic, hang, amplify memory, inject
   terminal control or escape sequences, or spawn a shell it should not.
2. **Code cleanup** — dead code, overlapping modules, duplication that can be
   abstracted; measured LOC reduction, not adjectives.
3. **Idiomatic Blood** — the port must use Blood's own tooling (std, effects,
   capabilities, `Bytes`, `Option`/`?`, `provide`/`needs`, linear handles)
   rather than a line-by-line Rust transliteration.

## Waves

| wave | stream | scope | owned files |
| --- | --- | --- | --- |
| 1 | security-audit | read-only audit, whole tree | report only: `docs/audit/blood-security.md` |
| 1 | cleanup-audit | read-only audit, whole tree | report only: `docs/audit/blood-cleanup.md` |
| 1 | idiom-audit | read-only audit, whole tree | report only: `docs/audit/blood-idiom.md` |
| 2 | fix-app | apply wave-1 findings in `fiveed.app` | `blood/pkg/fiveed.app/**` |
| 2 | fix-git | apply wave-1 findings in `fiveed.git`, `fiveed.proc`, `fiveed.agentterm` | those three packages |
| 2 | fix-core | apply wave-1 findings in `fiveed.core`, `fiveed.syntax`, `fiveed.project`, `fiveed.config`, `fiveed.gl`, `fiveed.gfx` | those six packages |

Wave 2 splits by package so the three streams never edit the same file; every
finding from all three wave-1 reports is routed to the stream that owns the
file it names. The merger resolves anything left over and owns the shared docs
(`docs/plans/blood/upstream-gaps.md`, this plan).

## Gate

```
export PATH="$HOME/.blood/bin:$PATH"
cd blood
BLOOD_NO_VERDICT_CACHE=1 blood check
BLOOD_NO_VERDICT_CACHE=1 blood test
blood build fiveed.app.main -o <out>
```

Plus the repo docs gates when docs change: `bash scripts/check-docs.sh "$PWD"`,
`bash scripts/test-check-docs.sh "$PWD"`, `python3 tests/test_scripts.py`,
`python3 tests/test_workflows.py`, `python3 blood/scripts/gen_commands.py --check`.

Baseline before the pass: `blood check` ok, `blood test` 624/624 passed, binary
builds and links only libm/libc.

## Rules

- Behaviour freeze: no user-visible behaviour change except where a finding
  says so (a security fix may refuse an input that used to be accepted; say so
  in the commit message and cover it with a test).
- Every fix lands with a test that fails before it and passes after.
- Dead-code removal must prove the symbol is unreferenced (`grep` the whole
  workspace, including `tests/` and `ship_files/`).
- Report measured numbers: `git diff --stat` net LOC per stream, and the
  `blood test` summary line.

## Final status

Wave 1 (audits, `ebfac1e`): `docs/audit/blood-security.md` (18 findings:
1 high, 6 medium, 11 low), `docs/audit/blood-cleanup.md` (15 findings,
21 dead pub decls, 22 duplicate pairs, 831 net LOC do-now), `docs/audit/blood-idiom.md`
(12 findings, ~2,900 lines affected, ~1,600 net LOC estimated, 3 new upstream gaps).

Wave 2 (fixes), merged into `audit/swarm-pass`:

| stream | files | insertions | deletions | net | new tests |
| --- | --- | --- | --- | --- | --- |
| `fix/audit-git` (git, proc, agentterm) | 14 | 610 | 1,293 | −683 | 0 (cases added to existing tests) |
| `fix/audit-core` (core, config, syntax, project, gl, gfx) | 24 | 789 | 1,225 | −436 | +4 |
| `fix/audit-app` (app) | 23 | 769 | 722 | +47 | +10 |

Whole pass vs `353af58`: 61 files, +2,168 / −3,240 (**net −1,072**), 67 commits.
Gate: `blood check` ok; `blood test` 638/638 (624 baseline + 14 new); binary
builds and reports `5ed 0.1.0`; docs and script gates pass; smoke-tested in a
PTY (startup, Space leader, `Space x` lister filter, `Space v V` split and the
lister `vsplit` command all work, clean `Space q` exit).

Security fixes landed: SEC-01 (reword prompt sanitised), SEC-02 (atomic save
keeps the file mode, new files 0600), SEC-04/05/07 (bounded search hits, build
output, git log), SEC-06 (bindings load linear), SEC-08 (strict whole-frame
graphics reply with image id 31337), SEC-10/11/18 (gfx buffers reused, size
clamp, write retry + EPIPE shutdown), SEC-12, SEC-15, SEC-16, SEC-17.

Deferred, with reasons:

- **SEC-03** — the gfx worker writes fd 1 concurrently with the TUI runtime's
  writer; fixing needs an architecture decision (route the bytes through the
  render loop, or a write lock the runtime does not expose).
- **SEC-09** — upstream `terminal.Decoder` `max_string_bytes` default (128)
  caps reply size; not fixable in this repo.
- **SEC-13 / SEC-14** — TOCTOU items (`renameat2` gap, spawn re-check); need a
  std op or a design pass.
- **CLN-06** — the git-panel preview setters were dead because no preview job
  exists at all; the "No diff to stage" product bug stays open.
- **CLN-07 / CLN-08** — inert `Toggle*` arms and unread `ThemeConfig` keys:
  product decision.
- **CLN-15** — structural: `fiveed.git pkg_*` (object-store) vs porcelain read
  paths is intentional parity duplication (`parity_reads_test.blood`).
- **IDM-01** — ~145 of 247 two-arm Option matches still unconverted
  (`fiveed.app`: ~110 sites in jumps/jobs/git_panel/app/agent_panel/session/keys;
  `fiveed.git`: ~35); purely mechanical, per-file, safe to resume.
- **IDM-06** — the composite-`needs` layer was applied only in
  `fiveed.project` (`ProjectSys`); the rest was skipped as checker-risky.
- **IDM-07** — clock sentinels need a golden re-bless.
- `fiveed.agentterm/select.blood` and `Terminal.select_*` — test-only; wire or
  delete is a product decision.

Upstream gaps added to `docs/plans/blood/upstream-gaps.md`: `std.text.trim` is
ASCII-only, no flavor-free `std.path.trim_dir`, `std.os.Libc` cascading from
first-party service ops into pure callers, and the updated save row (mode is
now preserved; owner/ACL still not).
