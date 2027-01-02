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

---

# Pass 2 — leftover items and test review

Base: `master` @ `d08e425`. Integration branch: `audit/pass2`.

## Decisions (locked)

| item | decision |
| --- | --- |
| SEC-03 gfx worker writes fd 1 concurrently with the runtime writer | Worker stops writing: frames go to a channel, the render thread drains it in `draw` and writes with `std.sys.Stdio` (single-threaded with the runtime's own write). Also drops the tree's last `std.os.Libc` call (IDM-08). |
| SEC-09 upstream `Decoder` `max_string_bytes` 128 | Nothing to do in this repo — the app never constructs a Decoder (the `pkg/tui` runtime does) and the graphics reply is 20 bytes. Record as upstream gap. |
| SEC-13 exists-then-rename TOCTOU | Create the target with `CreateNew` (O_EXCL) as a lock before the rename; unlink on failure. |
| SEC-14 trust check / spawn TOCTOU | Re-run `untrusted_reason` immediately before `spawn_io`. |
| CLN-06 git-panel preview never loaded | Wire it: a preview job request + outcome that calls the diff read and feeds `set_preview` / `set_preview_staged`; restores the setters (deleted in pass 1 as dead). |
| CLN-07 seven inert `Toggle*` arms | Delete the arms, the write-only fields and the init lines; regenerate `docs/keys.md` and `commands.blood` (`gen_commands.py`). |
| CLN-08 `ThemeConfig` projection (18 of 27 keys unread) | Delete the projection struct; read the live flags from `s.config` (`Config.flag`/`Config.str`) directly. The keys stay parseable, so existing `config.5ed` files keep working. |
| IDM-07 clock sentinels (`0` = never) | `Option<u64>` fields; re-bless the app goldens that show the old default. |
| IDM-01 ~145 remaining two-arm Option matches | Convert all of them, file by file. |
| IDM-06 composite `needs` (135 of 147 sites in `fiveed.git`) | Add the composite layer in `fiveed.git`; leave `fiveed.app` alone (its `needs` lists differ per file). |
| `fiveed.agentterm/select.blood` + `Terminal.select_*` (test-only) | Delete the module, its test, and the dead `Terminal.select_*` methods. |
| CLN-15 `fiveed.git pkg_*` vs porcelain duplication | Keep — intentional parity, enforced by `parity_reads_test.blood`. |

## Waves

| wave | stream | scope | owns |
| --- | --- | --- | --- |
| 1 | app-a | CLN-07, CLN-08, IDM-07, IDM-01 | `fiveed.app/{keys,state,editor,draw,theme,prompt,scopes,motion,ambient,pixels,main}.blood` |
| 1 | app-b | SEC-03, IDM-08, CLN-06, IDM-01 | `fiveed.app/{gfx,app,session,git_panel,jobs,jumps,build_panel,listers,agent_panel}.blood` |
| 1 | core-git | SEC-13, SEC-14, IDM-06 (git), IDM-01 (git), select.blood delete | `fiveed.core`, `fiveed.project`, `fiveed.git`, `fiveed.agentterm`, `fiveed.proc`, `fiveed.syntax`, `fiveed.config`, `fiveed.gl`, `fiveed.gfx` |
| 2 | tests-app | test review | `fiveed.app/tests/**` |
| 2 | tests-git | test review | `fiveed.git`, `fiveed.proc`, `fiveed.agentterm` tests |
| 2 | tests-core | test review | `fiveed.core`, `fiveed.syntax`, `fiveed.project`, `fiveed.config`, `fiveed.gl`, `fiveed.gfx` tests |

## Test review rubric

A test stays only if it can fail when the code is wrong. Judge each test by
"what bug would this catch that nothing else in the suite catches?".

**Delete** — no bug-catching value:

- asserts an accessor returns the value just set, or a constructor round-trips
  (getter/setter, default-values, "new() fields are the arguments").
- restates the implementation's own arithmetic or condition with no
  independent expectation (the expected value is computed the same way the code
  computes it).
- smoke test whose whole claim is "it ran / returned Some / did not crash",
  where a stronger test already covers the same path.
- duplicate coverage: the same behaviour, same inputs, same assertion as
  another test in the package (keep the stronger or better-named one).
- tests of a constant's literal value, or of a formatting helper's exact
  spacing where no other code depends on it.
- test-only wrappers kept alive only by the test itself.

**Keep** — it catches something:

- regression tests for a specific bug or a security fix (sanitisation,
  injection, bounds, TOCTOU, mode preservation).
- edge and error paths: empty, one, max, overflow, malformed, missing, wrong
  type, hostile bytes.
- invariants and properties, fuzz, golden/parity fixtures, and anything that
  pins an external contract (git porcelain output, config grammar, keybinding
  table, generated commands, escape-stream bytes).
- tests whose expected value is a hard-coded literal independent of the code
  under test.
- the only test covering a non-trivial branch (check coverage of the function
  before deleting its last test).

**Do not** rewrite a weak test into a strong one unless it is the only
coverage of real behaviour — delete it instead, per the user's rule.

Every deletion is recorded in `docs/audit/test-review-<stream>.md` as a table:
test name, file, verdict (kept/deleted/strengthened), one-line reason. The
report is the audit trail; the diff is the proof.

## Gate (unchanged)

`blood check` ok, `blood test` all green, binary builds, docs/script gates
pass, PTY smoke probe (`scratch/smoke_audit3.py` pattern) green.

## Final status (pass 2)

Base `d08e425` → `audit/pass2`. 64 files, +3,335 / −4,967 (**net −1,632**).

Leftover wave: SEC-03 + IDM-08 (gfx worker hands whole-frame chunks to the
render thread over a channel; the draw closure writes them with `Stdio`, one
call per chunk; `gfx.blood` no longer needs `std.os.Libc`; new wire test),
SEC-13 (`CreateNew` lock before rename/save_new + test), SEC-14
(`untrusted_reason` re-run immediately before `spawn_io`), CLN-06 (git-panel
preview wired: `GitPreview` job, `Repository.preview`, selection path, test),
CLN-07 (7 inert toggle commands deleted, `commands.blood` 222 → 215, docs
regenerated), CLN-08 (`ThemeConfig` projection deleted, `Config` read
directly), IDM-07 (`mode_ns/leader_ns/saved_ns/lister_ns/toast_ns` are
`Option<u64>`; no golden changed), IDM-06 (`pub layer GitSys`, 65 `needs`
lists collapsed), IDM-01 finished in app and git (no two-arm Option match
left in either), `fiveed.agentterm/select.blood` + `Terminal.select_*` +
their 11 tests deleted, `model.clean_ref` deleted once its last test went.

Test review (`docs/audit/test-review-{app,git,core}.md`): 41 tests deleted of
630 → **589** (app 258 → 246, git/proc/agentterm −14, core/syntax/project/
config/gl/gfx −15). Plus the 11 select tests and 3 new tests from the leftover
wave: 638 → 589 overall. Patterns: golden duplicates, smoke tests whose claim
is `painted > 0` / `returned Some`, accessor and constructor round-trips,
constant-literal tests, flag set/read round-trips, tests whose name promises a
behaviour they never assert, and tests of a private helper already covered
through its public caller.

SEC-09 stays an upstream gap (the app never constructs a `Decoder`; recorded
in `docs/plans/blood/upstream-gaps.md`). Verified after the pass: `blood check`
ok, 589/589, binary `5ed 0.1.0`, docs/script gates pass, PTY smoke green, and
the shader edge still lights up in kitty (burst capture shows the rail glow).


