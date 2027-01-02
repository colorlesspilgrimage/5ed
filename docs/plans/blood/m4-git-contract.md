# M4.0 Git contract and pkg/git parity probe

Branch `feat/blood-git-contract`; worktree `5ed-wt-git-contract`.
The Rust crates under `crates/` remain the frozen reference; this note records the
M4.0 contract and the probe run before M4.1–M4.3 implement the bodies.

## pkg/git parity probe

Probe test: `blood/pkg/fiveed.git/tests/parity_probe_test.blood` (run with
`blood test -k "pkg/git" --show-output`). Fixture: `git init -b main`, `.gitignore`
with `ignored.txt`, commit `first` (`a.txt` one), branch `feature`, commit `second`
(`a.txt` two), staged new `staged.txt`, unstaged `a.txt` three, untracked
`untracked.txt`, ignored `ignored.txt`, tag `v1`.

| Read | pkg/git call | Result |
|---|---|---|
| status | `git.status.status(repo, Options.default())` | exact `git status --porcelain=v1` match (` M a.txt`, `A  staged.txt`, `?? untracked.txt`) |
| ignore | same with `Options { include_ignored: true }` | exact `!! ignored.txt` |
| diff staged | `git.diff.diff_tree_to_index` | exact `git diff --cached --name-status` (`A staged.txt`) |
| diff worktree | `git.diff.diff_index_to_worktree` | exact `git diff --name-status` (`M a.txt`) |
| history/log | `git.rev.Walk` over `rev_parse("HEAD")` | exact `git log --format=%s` (`second`, `first`) |
| refs/branches | `git.refs.head_branch`, `git.refs.list_refs("refs/heads/")` | exact `git for-each-ref` (`refs/heads/feature`, `refs/heads/main`); head `main` |
| merge-base | `git.rev.merge_base` | exact `git merge-base main feature` hash |

### Limits that bite (probed)

- split-index (`git update-index --split-index`): `git.index.Error.UnsupportedExtension`
  code `1818848875` (`0x6c696e6b` = `link`).
- sparse-directory index (`git sparse-checkout init --cone --sparse-index`):
  `git.index.Error.UnsupportedExtension` code `1935960434` (`0x73646972` = `sdir`).
- reftable (`git init --ref-format=reftable`): `git.Error.UnsupportedFormat` from the
  open/refs read path.
- non-UTF-8 paths: `git.status`/`git.diff` expose `str` paths through lossy UTF-8
  (`U+FFFD` aliasing); index bytes remain available through `git.index` but are not
  used by the status model.
- read-only non-goals: `pkg/git` never writes or spawns processes. Writes, and the
  reads it cannot express (porcelain log/refs details, `git status` options beyond the
  library, etc.) stay on `std.sys.Process` through `fiveed.git.process`.

## Read/write split

- `fiveed.git.model`: pure; `clean` real; `label`/`truncate`/`clean_ref` private stubs.
- `fiveed.git.repo`: `Repository.refresh`/`Snapshot.preview` read via `pkg/git` +
  `pkg/diff` where parity holds and fall back to the bounded `std.sys.Process` runner.
  `Repository.execute`/`Snapshot.execute` write via `std.sys.Process`. `refresh_graph`
  and the `Snapshot` task methods run on `std.tasks.Tasks` and report through
  `std.sync.Channel` + a cancel source.
- `fiveed.git.process`: shell-out runner (`run_bounded`, `Runner.run`, `Runner.run_with`);
  children are started in their own process group and group signalling uses
  `fiveed.proc.ProcSys` (`setpgid`/`killpg`).
- `fiveed.git.ops`: `ignore_line` pure; `OpAction.Ignore` writes `.gitignore` via
  `std.sys.Fs` (M4.2); other actions write via `std.sys.Process`.
- `fiveed.git.refs`: `Info.push_remote`/`split_remote` pure; ref reads use `pkg/git.refs`;
  `RefAction` runs writes via `std.sys.Process` (M4.2).
- `fiveed.git.history`: `undo_plan` pure; commit reads use `pkg/git` where parity holds
  with porcelain fallback; `Edit` writes via `std.sys.Process` (M4.3).
- `fiveed.git.lines`: pure; `Preview.lines` stub (M4.1).

## Packages

`blood/pkg/fiveed.git/package.blood`:

```blood
Package {
    name: "fiveed.git"
    version: "0.1.0"
    caps: [.Clock, .Env, .Fs, .Process]
    test_caps: [.Clock, .Env, .Fs, .Process, .Scheduler]
    deps: [
        Dep { name: "fiveed.core", caps: [] }
        Dep { name: "fiveed.proc", caps: [.Clock, .Env, .Fs, .Process] }
        Dep { name: "git", source: .Blood, caps: [.Env, .Fs], allow_ffi: true }
        Dep {
            name: "diff"
            source: .Blood
            caps: []
            allow_ffi: true
            allow_callbacks: [
                "blood_diff_abi_version", "blood_diff_lines", "blood_diff_patch",
                "blood_diff_unified", "blood_differ_free", "blood_differ_lines",
                "blood_differ_new", "blood_differ_unified", "blood_edit_find",
                "blood_edit_replace"
            ]
        }
    ]
}
```

`blood/pkg/fiveed.proc/package.blood`:

```blood
Package {
    name: "fiveed.proc"
    version: "0.1.0"
    caps: [.Clock, .Env, .Fs, .Process]
    test_caps: [.Clock, .Env, .Fs, .Process, .Scheduler]
    ffi: Ffi { symbols: ["killpg", "setpgid"] }
}
```

`blood/package.lock` was updated by `blood pkg lock` to add `git` and `diff` at the
pinned `v0.0.30` commit; no `crates/` file was touched.

## Notes for M4.1–M4.3

- `Task<T>` is linear (it owns `Option<Receiver<T>>` and `CancelSource`); callers must
  finish with `Task.close(move task)`. `Task.poll` takes `mut task` at the call site.
- `Task.empty()` is the compiling stub constructor; M4.1 replaces its body with the
  real channel worker. Public signatures stay as listed in the source files.
- `fiveed.proc` needs no workspace grant; `fiveed.git` declares
  `allow_ffi: true` on its direct `git` edge and lists the `diff` callbacks.
- `Preview.lines` uses inclusive `first..=last` line indices (two `u64` parameters)
  because Blood has no `RangeInclusive` value type.
- Do not edit `docs/plans/blood/upstream-gaps.md` from this stream; report new gaps
  in the M4.0 report.

## M4 follow-up: reads on `pkg/git` + `pkg/diff`

The parity probe's exact cases now go through the first-party libraries; every
guard is fail-closed (`Option.None` / `false`) so the bounded porcelain runner
still runs and output/error text stay identical on every input. Shared helpers
live in `fiveed.git.pkgread`; parity tests in
`pkg/fiveed.git/tests/parity_reads_test.blood` assert both the pkg path and the
fallbacks (isolated `HOME`/`GIT_CONFIG_*`).

Moved to `pkg/git` + `pkg/diff`:

- **Diff previews** (`repo.pkg_diff_change`): tree↔index (`diff_tree_to_index`),
  index↔worktree (`diff_index_to_worktree`), untracked-file previews, and commit
  file diffs, rendered with `git.diff.format_file_patch` (3 lines of context,
  `--no-ext-diff --no-textconv --no-color --no-renames` semantics).
- **Log walk** (`history.pkg_log`, `pkg_oneline`): linear non-graph commit list,
  parents, messages, `%D` decorations (reconstructed by `collect_decorations`
  from `list_refs`), short hashes, and the `--oneline` branch/remote/tag preview.
- **Commit reads** (`history.pkg_commit_files`, `pkg_commit_file_diff`,
  `pkg_commit_message`): `diff_tree_to_index`, blob diffs and raw commit message.
- **Refs** (`refs.pkg_read`): `head_branch`, `list_refs` for heads/remotes/tags,
  `%(upstream:short)` / `%(upstream:track,nobracket)` / `%(upstream:remotename)`
  / gone / ahead-behind via `git.rev` walks, relative dates (`relative_date`),
  annotated vs lightweight tag dates, and remote names from the effective config.
- **Op detection** (`ops.pkg_detect`): `MERGE_HEAD`/rebase/cherry-pick markers in
  the gitdir, and superproject detection derived from the `/modules/` gitdir
  rule (`pkg_superproject`).

Stayed on the bounded porcelain runner (`std.sys.Process`):

- **Writes** (stage/unstage/commit/rebase/branch/tag/remote/worktree/stash) —
  unchanged, `pkg/git` is read-only.
- **Reflog** (`git reflog`) — no `pkg/git` reflog reader.
- **Graph log and merge-history log** (`--graph`, any commit with >1 parent) —
  graph lanes and merge ordering are porcelain-only.
- **Rename pairing** — `pkg/git` has no `-M` pairing; staged renames and rename
  commits fall back (`commit_files_work` uses `diff-tree -M`).
- **Split index, sparse index, reftable, non-UTF-8 paths** — `pkg/git` refuses
  (`UnsupportedExtension 1818848875` / `1935960434`, `UnsupportedFormat`) or
  decodes lossily; tracked diffs and status fall back. Untracked-file previews
  and refs/log still use the pkg path because they do not read the index.
- **Guarded config**: `[diff]` keys, `core.autocrlf/eol/safecrlf/attributesFile`,
  `.gitattributes`, `core.abbrev != auto-7`, `i18n.logOutputEncoding`, `[color]`,
  `log.decorate`, `[include]/[includeIf]`, `[extensions]`, repo-local `filter.*`,
  shallow/grafts/replace refs, commit `encoding` headers, and `core.abbrev`
  collisions or absent-object abbreviation extension (the patch formatter
  hardcodes 7 digits).
- **Linked worktrees, bare repos, unusual gitdir layouts** — `pkg_detect` and
  superproject detection decline and `rev-parse --git-path
  --show-superproject-working-tree` runs.

New upstream gaps observed (for the M4 report, not edited here): no reflog
reader; no decoration ordering helper for `%D`; `git.diff.format_file_patch`
hardcodes the 7-hex abbreviation and has no mode-only/rename formatter;
`diff_index_to_worktree` does not distinguish absent worktree blobs for
abbreviation purposes; `git.refs.Ref` exposes no upstream-track/symref/date
fields; no effective-config (system+global+local) reader; no gitdir-derived
op-state or superproject helper.
