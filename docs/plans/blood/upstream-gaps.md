# Blood upstream gaps found during the 5ed port

Running ledger of things the Rust→Blood port needed that Blood (0.0.30) does
not provide, where other major languages/ecosystems do. Candidate upstream
contributions for `anomalyco/blood` (std, pkg, tooling or docs).

Format: what we needed · what other languages have · where the port hit it ·
suggested upstream shape. Append new findings as milestones land.

## std.sys / OS surface

| Gap | Elsewhere | Hit in | Suggested upstream shape |
| --- | --- | --- | --- |
| No process-group signalling: `std.sys.Process.kill` rejects group-signalling pids | Rust `nix`/`libc` `killpg`, Go `SysProcAttr.Setpgid`, POSIX `kill(-pgid)` | `fiveed.git`, `fiveed.project` builds, `fiveed.agentterm` (kill children + grandchildren on close/timeout) | `Process.group: GroupId` + `Group.signal(Signal)` / `Process.spawn_in_group`; or `kill_group(pid, sig)` in `std.sys` |
| No xattr / POSIX ACL stat | Rust `xattr` crate / `libc::getxattr`, Go `golang.org/x/sys/unix`, Python `os.getxattr` | `fiveed.project` trust check (ACL-based trust decisions) | `Fs.get_xattr(path, name) -> Option<Bytes>` / `Fs.list_xattrs` (or a dedicated ACL helper) |
| No chmod/chown, so atomic save cannot preserve owner/mode | Rust `std::fs::set_permissions` + `libc::fchown`, Go `os.Chmod`/`os.Chown`, POSIX `fchmod`/`fchown` | `fiveed.core.file` atomic save (Rust kept mode/ACL on the temp file; Blood port falls back to defaults) | `Fs.chmod(path, mode)`, `Fs.chown(path, uid, gid)`, or `Fs.set_permissions(Fd, mode)` on an open handle |
| No `renameat2(RENAME_NOREPLACE)` | Rust `nix::fcntl::renameat2`, Go `unix.Renameat2`, Linux syscall | `fiveed.core.file` `Document.rename` (exists-check + rename has a TOCTOU window) | `Fs.rename_noreplace(old, new)` in `std.sys.Fs` |
| No non-UTF-8 environment access (`Env.var` returns `str` only) | Rust `env::var_os` (`OsString`), Go `os.LookupEnv` (bytes are UTF-8 by convention), Python `os.environb` | `fiveed.config.paths` (non-UTF-8 env values silently ignored) | `Env.var_os(name) -> Option<OsString>`-style raw bytes variant |
| `IoError.Malformed` exposes only the byte offset; no OS error number on `IoKind` | Rust `io::Error` carries `raw_os_error()`, Go `*os.PathError`/`syscall.Errno`, POSIX `errno` | `fiveed.config.paths` and `fiveed.core.file` error messages lost `(os error N)` detail | Keep `errno`/`raw` on `std.sys.IoError` (or an `Os { code, message }` variant) |
| No random temp-name seed in `std.sys.Fs` (had to use `Fs.temp_seed` + counter + retry) | Rust `tempfile` (`O_TMPFILE`/random), Go `os.CreateTemp`, POSIX `mkstemp` | `fiveed.core.file` atomic save temp names | `Fs.create_temp(dir, prefix) -> (Fd, path)` (atomic, random, `O_EXCL`) |

## Test fakes (`std.sys.MemFs`)

| Gap | Elsewhere | Hit in | Suggested upstream shape |
| --- | --- | --- | --- |
| No FIFO/special-file creation in `MemFs` | Rust tests use `mkfifo`, Go `syscall.Mkfifo` | `fiveed.core.file` test for refusing FIFOs (had to test dir/symlink refusals instead) | A `MemFs` entry kind for FIFO/device that `open` refuses the same way as the real `Fs` |
| No file modes in `MemFs` (mode/umask tests impossible) | Rust `std::os::unix::fs::PermissionsExt` in tempdir tests | `fiveed.core.file` `saves_keep_mode...` / `unwritable_targets` tests not ported | `MemFs.set_mode`/mode field on entries, and a matching `Fs.mode` |
| No cheap large-file synthesis (a >256 MiB test would zero-fill memory) | Rust `File::set_len` sparse files, Go `Truncate` | `fiveed.core.file` MAX_FILE_BYTES refusal-before-read boundary test | `MemFs` sparse file (`set_len`) so size caps can be tested without allocating |

## Language / stdlib

| Gap | Elsewhere | Hit in | Suggested upstream shape |
| --- | --- | --- | --- |
| No `Range` type (had to use `(lo, hi)` tuples everywhere) | Rust `Range<usize>`, Go slices `a:b`, Python `slice` | every buffer/selection API in `fiveed.core` and `fiveed.syntax` | `std.range.Range { start, end }` + slicing sugar |
| No `Cow` (copy-on-write borrowed-or-owned) — slice API had to split into `view_of` + `copy_to` | Rust `std::borrow::Cow`, Go `[]byte` views, Python memoryview | `fiveed.core.buffer.slice`, `fiveed.git` label/text cleaning | `std.bytes.Cow` / a `ViewOrOwned` type |
| No weak references or `Drop` — anchors became a slot table with explicit `release`, cancellation explicit | Rust `Rc<Weak>` + `Drop`, C++ `weak_ptr` + RAII, Go finalizers (runtime), Java `WeakReference` | `fiveed.core.buffer` anchors, `fiveed.git` task cancellation | Documented slot-table pattern in `blood guide`, or an optional weak handle type |
| No mutable process globals/statics — ids and counters must be passed in or kept in struct fields | Rust `AtomicU64`/`OnceLock`, Go package vars, Java statics | `Document.open(id, ...)` caller-owned ids; `Buffer.next_group()` per-buffer counter; `EditGroup` not process-global | `std.sync` atomic/static-cell example in the guide, or a `Global<T>` once-cell |
| No type aliases (only refined types) — function-pointer type `fn([u8], [Token], u64, u64) -> Vec<u64>` repeated verbatim | Rust `type Indenter = fn(...)`, Go `type X = ...`, C `typedef` | `fiveed.syntax.index` `Indenter` | Allow `pub type Indenter = fn(...) -> ...;` aliases |
| No enum→integer cast / discriminant introspection — had to hand-write `Kind.index` + `KINDS` table | Rust `as u8` + `Enum::ALL`, C enums, Go `iota` + slice | `fiveed.syntax.kind` 177-variant `Kind` | `@derive(Ordinal)` (index/from_index) or `Kind as u8` |
| Structs cannot hold a borrowed view (`Parser.src` cloned the source) | Rust `struct Parser<'a> { src: &'a [u8] }`, C pointers | `fiveed.config.parse` copies the config source once | Allow a lifetime-free borrowed field (or document the clone as the idiom) |
| No iterator protocol/trait — `Lexer.next` returns `Option`, `Index.enclosing` returns a bounded `Vec` | Rust `Iterator`, Python generators, Go `iter.Seq`, C# `IEnumerable` | `fiveed.syntax.lex`, `fiveed.config.parse.iter` returns a slice | An `Iter`/`for` protocol for user types (or document slices as the idiom) |
| No `Default`-style constructor convention — needed `Index.new()` | Rust `Default`, Go zero values, Python `__init__` defaults | `fiveed.syntax.index`, `fiveed.core` types | `@derive(Default)` for structs of defaultable fields |
| A struct holding a function pointer is not `Shareable`, so a worker that stores its callback cannot be captured in `fork` — `Worker.run` had to take the indenter again as an argument | Rust `Send` closures, Go func values | `fiveed.syntax.index` `Worker` (fn pointer field blocked `fork { Worker.run(w) }`) | Make `fn(...)` types `Shareable`, or allow `fork` to capture shared read-only handles that hold fn pointers |
| Linear value cannot be captured in `fork` — `Worker` had to stay non-linear and rely on inference | Rust `Send`/`Move` closures, Go captures anything | `fiveed.syntax.index` `Worker` handle used across `scope`/`fork` | Better diagnostics, or allow linear captures with ownership transfer into the task |
| No codegen/build hook — command table generated by a committed script + checked-in `.blood` file; nothing enforces freshness | Rust `build.rs`, Go `go:generate`, Bazel/Cargo codegen | `fiveed.config.commands` from `commands.tsv` (`blood/scripts/gen_commands.py --check` run by hand) | `blood generate` / a manifest `build` step that runs a generator and fails `blood check` when stale |
| `std.text.str_width` is display-width (CJK 2 cells, combining 0); editor code that wants codepoint/byte columns needs its own helper | Rust `unicode-width` vs `chars().count()`; Go `runewidth` vs `utf8.RuneCount` | `fiveed.core.text` width/column/wrap (differs from the Rust 1-cell-per-char reference) | Document the width model in `blood guide`, and offer `str_codepoints`/`str_bytes` alongside `str_width` |

## Tooling / workflow

| Gap | Elsewhere | Hit in | Suggested upstream shape |
| --- | --- | --- | --- |
| `blood` commands only work from the workspace root (`no Blood workspace or package found` elsewhere) | Cargo `--manifest-path`, Go modules anywhere under the root | running `blood check` from a repo root above `blood/` | `--workspace PATH` flag, or walk up to find `workspace.blood` |
| Test results are cached and the summary hides fresh counts unless `BLOOD_NO_VERDICT_CACHE=1` | Go `go test -count=1`, Cargo `--offline`/fingerprint clarity | every M0–M2 gate run in this port | `blood test --no-cache` flag and a summary line that says `cached` per test |
| No first-party CI action / install snippet for GitHub Actions | Rust `dtolnay/rust-toolchain`, Go `actions/setup-go` | 5ed CI has no Blood job yet (gates run locally) | A pinned setup action (toolchain download + cache) and a docs snippet |
| `blood guide` has no `sys` topic listing every `std.sys` capability gap and platform caveat in one place | Rust std docs per-platform notes | discovering the process-group/xattr/chmod/renameat2 gaps took probing | A `blood guide sys` matrix (capability × OS support) |
| Agent-instruction file (`AGENTS.md`) write guard blocks subagents creating package docs | n/a | M0.0 had to leave `blood/AGENTS.md` for the parent session | Fine as a safety rule; document it in the skill (already noted) |
| A package must declare `test_caps: [.Fs]` in `package.blood` before a test can `provide { std.sys.SystemFs }` to read checked-in fixtures; without it `blood check` refuses the test | Cargo test deps / `include_str!` macros; Go `//go:embed` | `fiveed.syntax` golden/fuzz tests reading `src/base/tests/lexer_golden.txt` and `lexer_data/*` (also hit by `fiveed.config` fixture reads) | Document `test_caps` in `blood guide testing`, or offer a fixture-include primitive (`@embed("path")`) so tests need no OS capability |
| Per-test VM budget (64 MB) and forked-fiber tests run ~10× slower, so large Rust stress fixtures (300k-repeat strings) cannot be ported at Rust sizes | Rust `cargo test` runs at native speed with no per-test heap cap; Go `-race` only slows | `fiveed.syntax.index` worker/retire tests and `indent` stress tests had to shrink data 10× | Make the test VM budget configurable (`blood test --memory`) and document the fork-slowdown multiplier |
| No monotonic clock available to a test without a capability, so Rust wall-clock bounds assertions were dropped | Rust `Instant::now()`, Go `time.Now()`, Python `time.monotonic()` | `fiveed.syntax.index` worker tests (Rust asserted time bounds) | `std.test.clock()`/monotonic probe in the test harness |
| No way to query a linear handle's state for black-box tests (Rust tests read private `mirror_count()`/`dead_len()`) | Rust `#[cfg(test)]` accessors, Go same-package tests | `fiveed.syntax.index` worker recycle/dead-set test re-expressed as behaviour checks (queue refuses a 3rd submit) | Package-private test hooks, or document the black-box pattern |
| A dependent package's `caps` ceiling must cover every capability its dependency declares: `pkg/watch` declares `[.Clock, .Env, .Fs]`, forcing `fiveed.agentterm` to add `.Clock` even though it only needs Fs/Env/Process | Rust features are per-crate opt-in and additive; Go deps don't force capabilities | `fiveed.agentterm` `package.blood` (caps `[.Clock, .Env, .Fs, .Process]`) | Per-function capability requirements on `pkg/watch` (only `next_batch` needs `.Clock`) or allow a dependent to narrow a dependency's caps at the dep site |
| First-party packages (`pty`, `terminal`, `watch`, transitive `walk`) require `allow_ffi: true` on the direct dep and a root-only `Grant { via: ["watch","walk"], ... allow_ffi: true }`, so even M0–M3 "no FFI" packages must accept FFI transitively | Rust/Go stdlib hides syscalls behind safe APIs; Cargo features are transitive with no extra permission | `fiveed.agentterm` manifest + `blood/workspace.blood` grant (only the root workspace may hold it) | Let package manifests declare `allow_ffi` once for the workspace (or ship pure `std.sys`-based builds of pty/watch) and make grants composable from a package manifest |
| `pkg/watch` has no `MAX_DIRS`/`MAX_SCAN_ENTRIES`/depth knob and its `ignore` is gitignore syntax only (no dotfile or `~` filter), so the caller re-implements the 4096-dir cap, 1024-pending cap and the text-file filter | Rust `notify` has debounce/config knobs; Go `fsnotify` + caller filters; `inotifywait --exclude` | `fiveed.agentterm` `DirWatch` (must enforce caps and filters itself, report `truncated`) | `watch.Config` fields `max_dirs`, `max_entries`, `skip_dotfiles`, `max_depth` |
| Deadline convention differs across first-party APIs: `terminal.Screen.wait_deadline(0)` means wait forever while `watch.Watch.next_batch(wait_ms=0)` means non-blocking | Rust `Duration::ZERO`/`Option<Duration>` semantics are unambiguous; Go `context.Deadline` | `fiveed.agentterm` `poll_read(0)` documented as non-blocking, conflicting with `terminal` | Pick one convention (`0` = forever vs `0` = no wait) and document it in `blood guide std` for every wait API |
| `std.time.Duration` has no public `ns` accessor, so a stored monotonic-ns `u64` cannot be compared to a `Duration` const except through `std.time.nanos(delta)` | Rust `Duration::as_nanos()`, Go `time.Duration` is an int64 ns | `fiveed.agentterm` `DOUBLE_CLICK` const compared against `u64` ns | `Duration.nanos(d) -> u64` / `Duration.as_nanos` accessor |
| `pkg/vt` selection addresses absolute rows (`AbsPoint`), with no `line_id`/`line_by_id`, so Rust's line-id selection identity maps to absolute rows | Rust `fiveed-terminal` `Pos`/`selection_span` uses stable line ids across scrollback reflow | `fiveed.agentterm` `selection_span`/`Selection` (line-id stability tests belong to vt) | Expose stable line ids from `pkg/vt` (`row_id` already exists — expose `line_by_id` and selection by id) |
| `pkg/watch` has no dir/depth/entry budgets and no `truncated` flag, and `attach` recursion cannot be capped; `watch.Event` carries no is-directory flag (callers must `lstat` each path); `Watch.attach` returns `Option<u32>` with no errno cause | Rust `notify` config; Go `fsnotify` + caller `os.Stat`; Linux inotify events carry `IN_ISDIR` | `fiveed.agentterm` `DirWatch` (pre-scans and drops events outside its admitted dir set; lstat per event; reports `EACCES` on attach failure) | Add budgets + `truncated` to `watch.Config`, an `is_dir` field on `Event`, and an error cause on `attach` |
| `std.sys.Fs` has no "read first N bytes of a regular file without following symlinks" helper — `read_regular_bounded_nofollow` refuses files larger than `max_bytes` instead of returning a head window | Rust `File::take(n)` + `O_NOFOLLOW`, Go `os.OpenFile(..., O_NOFOLLOW)` + `io.LimitReader`, POSIX `pread` | `fiveed.agentterm` `DirWatch` text filter (manual open + `stat_fd` + `read_at` + close to check NUL in first 8 KiB of files up to 2 MiB) | `Fs.read_head_nofollow(path, max_bytes) -> (bytes, stat)` that returns the head window and full stat regardless of file size |
| `pkg/vt` exposes no per-row `[vt.Cell]` accessor on the screen (word selection had to go through `PageList.locate` + `page.cells`), and its word class differs from the Rust editor's (`_-./~` are word chars in Rust), forcing `.Char` selection over expanded bounds | Rust `fiveed-terminal` `screen.rs` row-cell API; Go/Python terminal libs expose row slices | `fiveed.agentterm` `select.blood` `word_range`/`selected_text` | `vt.Screen.row_cells(abs_row) -> [Cell]` and a configurable word-class predicate on selection |
| `std.sync.Channel` is chunk-bounded (`Channel<Vec<u8>>` with capacity N holds N chunks, not N bytes), so a byte-bounded input queue cannot be expressed and 1024 tiny writes fail before the byte limit | Rust `VecDeque<u8>` with a byte budget; Go channel + mutex ring buffer; POSIX pipe buffer | `fiveed.agentterm` `Terminal` input queue (`QUEUE_CHUNKS = 1024` + `carry`/`queued` workaround) | Byte-budgeted channel/queue in `std.sync` (capacity in bytes, partial-write aware) |
| `std.sys.IoError` has no custom/"other" message constructor — Rust `io::Error::other("Terminal has exited")` became `BrokenPipe`/`WouldBlock` | Rust `io::Error::other`, Go `errors.New`, POSIX `EIO` | `fiveed.agentterm` `Terminal.input`/`paste` errors | An `IoError { kind, message: str }` custom variant or `IoError.other(kind, message)` |
| `std.sys.Fs.resolve` accepts paths whose trailing components do not exist, while Rust `canonicalize()` requires the whole path to exist | Rust `fs::canonicalize`, Go `filepath.EvalSymlinks` | `fiveed.agentterm` `Agent.spawn` cwd resolution (missing cwd surfaces later at `Pty.spawn`) | A strict-resolve variant (`Fs.canonicalize`) that fails on missing components |
| A package must add `ffi: Ffi {}` to `package.blood` before a test can `provide { std.os.Libc }` (the `needs { std.os.Libc }` in the frozen contract was refused with `cannot provide 'std.os.Libc': package does not declare capability '.Ffi'`) | Cargo test deps; no separate "ffi" manifest gate for std APIs | `fiveed.agentterm` `package.blood` (added in both M3 streams) | Document `ffi: Ffi {}` in `blood guide testing` / `blood guide std`, or treat `std.os.Libc` as a normal capability |
| `pkg/git` lacks split-index (`link` extension), sparse-directory (`sdir`), and reftable support — all fail closed with `UnsupportedExtension`/`UnsupportedFormat`; paths are lossy `str` (non-UTF-8 index paths alias through U+FFFD); no reflog API; read-only by design | libgit2 / git CLI handle all index formats, reftable, raw byte paths and reflog; Go `go-git` reads reflog | `fiveed.git` M4.0 parity probe (`docs/plans/blood/m4-git-contract.md`): reads use `pkg/git` where exact, `std.sys.Process` fallback for reflog and the unsupported formats | Support split-index/sparse/reftable in `pkg/git` (or fail with a "fallback to CLI" error the caller can branch on), byte-path API, and a reflog reader |
| No `RangeInclusive` value type (and no `Range` at all) — APIs take two `u64` bounds (`Preview.lines(staged, first, last)`) | Rust `RangeInclusive<usize>`, Go `for i := first; i <= last; i++`, Python `range(a, b+1)` | `fiveed.git.lines` (`lines(staged, range)`) and every buffer/slice API | `std.range` with `Range`/`RangeInclusive` values and slice/loop sugar |

## Compiler quirks (not gaps, but worth reporting)

- Clang 23.1.5 prints a loop-vectorization miscompile warning at `-O2/-O3`
  (build still succeeds) — `pkg/tui`/`terminal` code in the spike.
- `terminal.Decoder` is stateful (one per stream) — documented, easy to trip on.
- Manifest `Dep`/`Grant` lines: `blood pkg add` prints them rather than
  auto-writing; direct `Dep`s are needed for types used from a transitive
  dependency, and a `Grant` naming a direct dependency is rejected.
- `std.sys.Host` may only be provided in a `main`/`test` body.

## Triage before proposing a contribution

A gap is only a contribution candidate once it passes three questions. Answer
them in the row (or a `Triage` note next to it):

1. **Core language feature or library?** Is this a reasonable core language /
   `std.sys` feature, or should it be a package/library (`pkg/*`) instead?
   (e.g. a `Range` type is core; a fuzzy matcher is a package.)
2. **Is upstream already working on it?** Check `github.com/anomalyco/blood`
   issues and PRs, and the existing `pkg/` READMEs/manifests, for existing or
   in-progress work before proposing anything.
3. **Does it align with Blood's contributing guidelines?** Read
   `CONTRIBUTING.md` in the upstream repo (and `AGENTS.md` / `skills/blood`)
   and check the proposal fits the project's scope, API style and process.

A gap that fails triage stays a local workaround note (keep the evidence),
not a contribution candidate. Record the answer next to the row so we don't
re-triage it later. Rows in the tables above were added before this gate and
are untriaged — run the three questions on a row before proposing it upstream.

## How to append

When a milestone uncovers a gap, add a row to the right table with the
evidence (file:line or command output), run the triage questions above, and
update `docs/plans/blood/port-plan.md` if the gap changes a milestone plan.
Keep this file in sync with the `blood-lang` skill's pitfalls.
