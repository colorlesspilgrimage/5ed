# Blood upstream gaps found during the 5ed port

Running ledger of things the Rust→Blood port needed that Blood (0.0.30) does
not provide, where other major languages/ecosystems do. Candidate upstream
contributions for `anomalyco/blood` (std, pkg, tooling or docs).

Format: what we needed · what other languages have · where the port hit it ·
suggested upstream shape. Append new findings as milestones land.

## Triage gate (apply before proposing anything upstream)

Every row must pass three questions before it is treated as a contribution
candidate; record the answers next to the row (`Triage: …`):

1. **Core language/std feature, or library?** Reasonable in `std.sys`/`std` or
   better as a `pkg/*` library?
2. **Already being worked on?** Search `anomalyco/blood` open and closed
   issues and PRs (and the `pkg/` manifests) for duplicates or existing work.
3. **Aligned with Blood's contributing guidelines?** As of 2027-01-01
   (`CONTRIBUTING.md` on `dev`):
   - **Outside pull requests are not accepted** (they may be closed
     automatically). Do **not** open PRs; open an issue using the matching
     issue template instead (one issue per distinct problem).
   - **Issue content = problem, version, minimal repro, expected vs actual.**
     **No patches, diffs, or implementation prescriptions** — the maintainers
     write clean-room fixes from scratch. So the "Suggested upstream shape"
     column is for *our* planning only and must not be pasted into an issue.
   - Search open and closed issues first; duplicates and unscoped feature
     requests get closed; non-members are limited to 5 new issues/hour and
     10/day; no automated bulk filing; security issues go through GitHub
     Security Advisories, not public issues.

Rows in the tables below were added before this gate (marked `untriaged` where
not yet checked). Verify the guidelines again before filing — the policy can
change during pre-alpha.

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
| `std.sys.Stat` exposes `mode` but no `uid` (and `CStat` fields are private; `std.sys.stat_of(0u16, 0i64)` is the only zero initializer), so the trust check needs raw `CStat` + `stat_uid`/`stat_mode` | Rust `MetadataExt::uid()`, Go `syscall.Stat_t.Uid`, POSIX `stat.st_uid` | `fiveed.project.project` trust check (`trusted_owner`) | `Stat.uid`/`Stat.gid` (and a public `CStat.new()`/`Default`); **Triage: core `std.sys` API** |
| `std.os.Libc` / `FdAtSys` have neither `getxattr` nor `geteuid`; `BorrowedFd.has_extended_acl` checks only `system.posix_acl_default`, not `system.posix_acl_access`; `std.os.Errno` fields are private (only `.message()`), with no named `ENODATA`/`EOPNOTSUPP` constants | Rust `libc::getxattr`/`geteuid`, Go `unix.Getxattr`, Python `os.getxattr`; `nix` exposes `Errno::ENODATA` | `fiveed.project.project` trust check — had to declare `ffi: Ffi { symbols: ["geteuid","getxattr","lstat","stat"] }` with a `TrustSys` extern service | `Fs.get_xattr`/`Fs.set_xattr` (or `BorrowedFd.get_xattr`), `Sys.euid()`, `has_extended_acl` covering `system.posix_acl_access`, named `Errno` constants; **Triage: core `std.sys`/`std.os` API** |
| Extern-service string parameters cannot be bare `str` — they require `std.ffi.CStr`, whose dynamic constructor (`CStr.from_str`) needs the `std.mem.Arena` service, so every FFI wrapper taking a path inherits an `Arena` need | Rust `CString::new` (no allocator service), Go `syscall.BytePtrFromString`, Zig `[:0]const u8` | `fiveed.project.project` (`Project.load`/`reprint`/`command`/`untrusted_reason` all need `std.mem.Arena`) | A scoped `std.ffi.cstr(s)` helper or a null-terminated string view built without a caller-supplied arena; **Triage: core `std.ffi` ergonomics** |
| `std.path` has no lexical `absolute` counterpart to Rust `std::path::absolute` — only symlink-resolving `resolve` | Rust `std::path::absolute`, Go `filepath.Abs` (lexical), Python `os.path.abspath` | `fiveed.project.project.discover` (uses `resolve`, so symlinked roots differ from Rust) | `std.path.absolute` (lexical normalization) beside `resolve`; **Triage: core `std.path` API** |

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
| A package's own `ffi: Ffi { symbols: [...] }` capability is stripped from its own tests when any workspace sibling has a `Dep` on it without `allow_ffi: true`: `provide { fiveed.proc.ProcSys }` fails with `cannot provide 'fiveed.proc.ProcSys': package does not declare capability '.Ffi'`, so one consumer edge breaks the provider's tests workspace-wide; and there is no per-package `blood test pkg/...` mode that bypasses the member graph | Cargo builds/tests each crate independently; Go `go test ./pkg` is per-package | `fiveed.proc` tests blocked until `allow_ffi: true` was added to `fiveed.git`'s `fiveed.proc` dep (three M4 streams hit it) | Make a package's own `.Ffi` independent of consumer edges, and add a per-package check/test scope (`blood test pkg/fiveed.proc`) |
| `blood guide testing` rejects `test "…" needs { … }`; tests get services only through `provide`, and `std.tasks.Tasks.Deterministic` must be provided explicitly alongside `std.sys.Host` | Rust `#[tokio::test]`/Cargo test deps; Go `t.Parallel` + globals | `fiveed.git` M4 tests (every repo/history/ops test provides `{ std.sys.Host, std.tasks.Tasks.Deterministic, fiveed.proc.ProcSys }`) | Allow `needs` on tests (like any other fn) or bundle deterministic tasks into `std.sys.Host` |
| `blood check` does not typecheck `test` bodies — a test with a type error passes `blood check` and is only `refused` by `blood test` (exit 2), so a green check can hide a broken suite | Rust `cargo check --tests` checks test code; Go `go vet`/`go test -run` compiles tests | M6.0 gate (a bad `app_test` passed check); every milestone gate must run `blood test` too | Typecheck test bodies under `blood check` (or report them as check errors) |
| `std.sys.Stdio` is a service, not a provider: a test that prints needs `provide { std.sys.Host }` plus `test_caps: [.Stdio]`, and there is no `Stdio.println` (only `eprintln`/`write_out`) | Rust `println!` in tests needs nothing; Go `fmt.Println` | M6.0 golden test (`eprintln` got-frame) | Make `Stdio` part of the `Host` provider and add `Stdio.println`/`print` |
| `pkg/tui` `kit.panel` / `kit.status_bar` render their title/text with `v.text` (trusted) rather than `v.text_untrusted`, with no sanitizing variant, so callers must sanitize every external string (file names, git output, build output) before passing it | Rust TUI `ratatui` has no escape hazard (no ANSI in cells); `pkg/tui` documents `text_untrusted` as the safe path | M6.0 draw contract (`safe_text` helper in `fiveed.app.state`); every panel title that can show a path | Make `kit.panel`/`kit.status_bar` use `text_untrusted`, or add `*_untrusted` variants |
| `tui.TestApp` has no `send(msg)` and `TestApp.press` returns an index into `rt.view.msgs` rather than the message value, so tests of non-widget messages must call the app's `on_msg` directly | Rust `ratatui` `TestBackend` + direct state asserts; Elm `Test.Html` sends msgs | M6.0 `app_test.blood`; all M6 key/draw tests | `TestApp.send(msg)` (dispatch into the runtime) and return the message from `press`/`click` |
| A method declared in namespace A on namespace B's type is not reachable by dot-call from namespace C (`s.commit_files(...)` → `no method .commit_files on fiveed.git.model.Snapshot`); callers must write `fiveed.git.history.Snapshot.commit_files(s, ...)` | Rust inherent impls are visible wherever the type is; Go methods are on the type | `fiveed.git.history.Snapshot.commit_*`, `fiveed.git.repo.Snapshot.preview/execute` called from tests and from `repo.blood` | Allow method resolution across namespaces for the defining type (or document the qualified form) |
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
| `pkg/git` lacks split-index (`link` extension), sparse-directory (`sdir`), and reftable support — all fail closed with `UnsupportedExtension`/`UnsupportedFormat`; paths are lossy `str` (non-UTF-8 index paths alias through U+FFFD); no reflog API; read-only by design; `git.status` does not pair renames/copies, so a staged rename shows as `D` + `A` (callers must fall back to `git status --porcelain`) | libgit2 / git CLI handle all index formats, reftable, raw byte paths, renames and reflog; Go `go-git` reads reflog | `fiveed.git` M4.0 parity probe (`docs/plans/blood/m4-git-contract.md`) and M4 integration: `pkg_status` falls back to porcelain whenever the index has `A`/`D`/`R`/`C`; diff/log/refs use porcelain | Support split-index/sparse/reftable in `pkg/git` (or fail with a "fallback to CLI" error the caller can branch on), byte-path API, rename pairing, and a reflog reader |
| No `RangeInclusive` value type (and no `Range` at all) — APIs take two `u64` bounds (`Preview.lines(staged, first, last)`) | Rust `RangeInclusive<usize>`, Go `for i := first; i <= last; i++`, Python `range(a, b+1)` | `fiveed.git.lines` (`lines(staged, range)`) and every buffer/slice API | `std.range` with `Range`/`RangeInclusive` values and slice/loop sugar |
| `std.sys.Command.env = Some(entries)` replaces the whole environment; the only inherited-env sources are `std.sys.Env.vars()` (needs `.Env`) or `std.sys.inherited_env()` (needs `.ProcSys`), so every helper that overlays one variable must also declare `.Env` and copy all vars | Rust `Command::env`/`envs` overlay on the parent environment; Go `exec.Cmd.Env` replaces (same footgun, but `os.Environ()` needs no capability) | `fiveed.git.process` (`Runner.run_with`), which cascaded `std.sys.Env` into ~30 `fiveed.git` definitions | An overlay mode (`Command.env_set(k, v)` / `env_overlay`) or an inherited-env accessor that needs no capability |
| `Env.vars()` drops non-UTF-8 entries and `Command.env` entries are `str`, so child environments and filter names are lossy | Rust `env::vars_os()`/`OsString`, Go `os.Environ` (bytes) | `fiveed.git.process` filter neutralisation and `Runner.run_with` | Byte-string env API (`(OsString, OsString)` pairs) |
| `std.bytes` has no `split_inclusive`/line-chunk iterator — `next_line` strips LF (and CR), unlike Rust `split_inclusive('\n')`, so hunk-header scanning hand-rolls `line_end` with `find_byte` | Rust `slice::split_inclusive`, Go `bytes.SplitAfter`, Python `str.splitlines(keepends=True)` | `fiveed.git.model` `Preview.hunks` and diff parsing | `std.bytes.split_inclusive(sep)` / `str.lines_keepends()` |
| No `str.is_control`/Unicode-category predicate — `clean` hand-rolls the U+0000–001F / U+007F–009F ranges | Rust `char::is_control`, Go `unicode.IsControl`, Python `str.isprintable` | `fiveed.git.model.clean` / `label` | `std.text.is_control(cp)` (or a general category predicate) |
| `Task`-style handles cannot keep a `?Discard` type bound when `close` must release a `std.sync.Channel`/`Receiver` (those require `Discard`), and there is no generic teardown primitive that consumes an arbitrary linear item | Rust `Drop` frees any `T`; Go GC | `fiveed.git.repo.Task.close` bound had to narrow to `T: std.Portable` (fn type params require Discard by default) | A `Channel.release`/teardown usable from a `?Discard` context, or a documented `T: ?Discard` close pattern |
| No process-wide cache/statics — `fiveed.git.process` re-queries `git config` on every read instead of caching filter drivers | Rust `OnceLock`/`Mutex` statics, Go package vars | `fiveed.git.process` filter neutralisation (Rust `filter_cache_revalidates_when_config_changes`) | Documented `std.sync.OnceCell`/global pattern, or a per-runner cache field as the idiom |
| `IoChild.wait_within(grace)` fails `TimedOut` if the command's own `timeout_ns` expires during the grace window, whereas a `try_wait` loop returns `None` at the grace deadline without failing | Rust `Child::try_wait` loop, Go `cmd.WaitDelay` | `fiveed.proc.Group.terminate` grace wait (had to document the difference) | A `wait_within` that reports `Option<Exit>` (or `TimedOut` only for its own deadline, not the command's) |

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
