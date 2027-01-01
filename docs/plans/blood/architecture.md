# Blood rewrite: architecture and crate-by-crate port map

Wave C1 of `docs/plans/tui-pivot-swarm-plan.md`. Scope: the six surviving core
crates (`fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`,
`fiveed-syntax`, `fiveed-terminal`) and the TUI shell that will sit on them.
Planning only — no product code. Companion doc: `docs/plans/blood/feasibility.md`
(Wave C2) records what actually compiles under Blood.

## What Blood is, as verified

Blood is Anomaly's early pre-alpha, agent-first language: native + WebAssembly,
ownership checked at compile time with no GC and no lifetime parameters, typed
effects (`needs` / `fails`), services wired by `provide` / `layer`, structured
concurrency (`scope` / `fork` / `all` / `race` / `with_timeout`), `@derive`
metaprogramming, and a batteries-included first-party library in the same repo
(`std/`, `pkg/`). There is no back-compat before 1.0.

The single most important finding for this plan: **Blood already ships most of
the hard parts of a TUI editor as first-party packages.**

| Need | Blood package (verified) |
| --- | --- |
| Retained-frame TUI toolkit, widgets, focus, layout, virtual list, headless test driver | `pkg/tui` (`tui`, `tui.kit`, `tui.engine`) |
| Cell grid, diff frame encoder, input decoder (Kitty/CSI/mouse/paste), terminal host | `pkg/terminal` |
| VT500/xterm emulator with paged scrollback, selection, search, reflow | `pkg/vt` |
| PTY spawn / resize / signal / wait, ConPTY on Windows | `pkg/pty` |
| Recursive filesystem watch (inotify+epoll / FSEvents / ReadDirectoryChanges) | `pkg/watch` |
| Read-only local Git (index, packs, refs, rev walk, diff, status, .gitignore) | `pkg/git` |
| Unified diff, patch apply, 3-way merge, patch rendering | `pkg/diff` |
| Line-oriented syntax lexing for 13 languages | `pkg/syntax` (+ `pkg/grammar` for real parsing) |
| Fuzzy matching for a command palette / file picker | `pkg/fuzzy` |
| Config snapshots, provenance, typed decode, TOML/dotenv | `pkg/config`, `pkg/toml` |
| Regex search | `pkg/regex` |

`pkg/terminal` and `pkg/vt` are deliberately separate packages: `vt` has
`caps: []`, zero FFI, so untrusted PTY bytes are fed to a pure emulator, while
`terminal` is the client side that talks to the host. That split is worth
copying in our own package graph.

## 1. Target architecture

A Blood workspace (`workspace.blood`, `members: ["pkg/*"]`) with six library
packages and one binary package:

```text
fiveed.blood (workspace)
├── fiveed.core        buffer, edit transactions, undo, endings, document/disk   (no caps)
├── fiveed.config      config.5ed parser, bindings, paths, command table         (caps: .Env, .Fs)
├── fiveed.syntax      lexer runs, symbol index, nesting, indentation            (caps: [])
├── fiveed.git         repo state, status/log/diff, stage/commit/push/pull       (caps: .Fs, .Process)
├── fiveed.project     project.5ed, trust check, builds, jobs, diagnostics       (caps: .Fs, .Process, .Env)
├── fiveed.agentterm   agent panes: pty.Pty + vt.Terminal + terminal.Screen glue (caps: .Env, .Fs, .Process)
└── fiveed.app         the TUI shell (binary): tui.Runtime + Msg enum + update   (ffi: Ffi {})
```

Dependency order (each layer may only depend on those above it):

```text
core ──> config ──> project ──> app
  │        │          ▲
  │        ├─> syntax ┘
  └────────┴─> git ───┘
             agentterm ─┘
```

Concretely: `fiveed.core` depends on nothing but `std`; `fiveed.config` depends
on `std` (+ optionally `pkg/config`/`pkg/toml`, see §5); `fiveed.syntax` on
`std` (+ `pkg/syntax` if we adopt it); `fiveed.git` on `fiveed.core` (patch
text), `pkg/git`, `pkg/diff`; `fiveed.project` on `fiveed.config` (+
`fiveed.core` for diagnostics mapping); `fiveed.agentterm` on `pkg/pty`,
`pkg/vt`, `pkg/terminal`, `pkg/watch`, `fiveed.config`; `fiveed.app` on
everything plus `pkg/tui`, `pkg/ui/tokens`, `pkg/ui/doc`, `pkg/fuzzy`.

### Runtime shape

`pkg/tui`'s model is a whole-screen `draw(state, mut View<Msg>)` plus
`update(mut state, Msg) -> tui.Action`, driven by `tui.Runtime` /
`tui.run`. Keep that and do **not** invent an immediate-mode layer:

- **State** is one owned struct (or a small set of structs) in `fiveed.app`.
  Buffers, views, jump lists, git panel state, job list, agent panes.
- **Messages** are a `@derive(Copy)` enum (`Msg`); background work returns
  results as messages through a `std.sync.Channel<Msg>` and a
  `terminal.WakeChannel` waker, exactly as `pkg/tui/README.md` shows for
  "updates from a task".
- **Background work** lives in one `scope` that also contains `tui.run`;
  after `tui.run` returns, close the channel and join. Cancellation is a
  `CancelToken` from `scope_token()` or a `CancelSource`, not a flag.
- **Blocking work** (git, builds, file reads) never runs on the UI thread.
  `fiveed.git.Task<T>` and `fiveed.syntax.Worker` both become scope-owned
  tasks whose handles die with the scope.

This is a real change from the Rust design, where `Task<T>` is polled from the
UI loop and cancelled on `Drop`. Blood has no `Drop` (stated in
`std/tasks.blood`), so cancellation must be explicit (`CancelSource.cancel`,
`Task.cancel`) or scope-bound; the `Drop`-based cancellation in
`crates/fiveed-git/src/lib.rs:721` becomes a `defer` plus a cancel token.

## 2. Port map

Public surfaces below are the Rust `pub` items that must survive the port.
Line counts are the baseline from the swarm plan.

### 2.1 `fiveed-core` (1,392 lines) → `fiveed.core`

| Rust module | Blood module | Surface to port |
| --- | --- | --- |
| `lib.rs` (`Buffer`, 932 lines) | `fiveed.core.buffer` | `Buffer` (gap buffer + split line index), `View { cursor, mark }`, `Edit`, `AppliedChange`, `EditGroup`, `Anchor`, methods `new/len/is_empty/is_dirty/revision/line_count/row/start/line/byte/next/prev/find/edit/edit_in_group/undo/redo/reload/changes_from/history_group/append_output/copy_to/bytes/replacement/last_change/anchor` |
| `lib.rs` (`Endings`) → `endings.rs` | `fiveed.core.endings` | `Endings::{detect,newline,detect_endings,normalize_endings}` |
| `file.rs` | `fiveed.core.file` | `Document`, `DiskRead`, `Stamp`, `read_disk`, `MAX_FILE_BYTES`; `Document::{scratch,id,path,open,reload,needs_reload,apply_read,rename,delete,save,save_new}` |

`fiveed.core.buffer` needs no capabilities (`caps: []`): it is pure. Only
`fiveed.core.file` needs `std.sys.Fs`. `Stamp` (dev/ino/len/mtime) maps to
`std.sys.Stat` (`std/sys/fs.blood:154` `stat(path) -> std.sys.Stat`), which
exposes identity/size/time; confirm exact field names in the spike.

Design notes:

- `Buffer::slice` returns `Cow<[u8]>` because a range can straddle the gap.
  Blood has no `Cow`. Split the API: `view_of(lo, hi) -> Option<[u8]>` for the
  single-segment case, and `copy_to(mut out: std.bytes.Bytes)` /
  `slice_into(...)` for the straddling case. Do not allocate a `Vec` per read.
- `Anchor` is `Rc<Cell<usize>>` + `Weak` (`lib.rs:86`). Blood has no weak RC.
  Replace with a slot table inside `Buffer` (`Vec<Option<u64>>`) plus an
  `AnchorId(u32)` handle; `anchor()` allocates a slot, `apply()` updates live
  slots, `retain`-style compaction on growth. This is cheaper than RC anyway
  and keeps the "jump list releases anchors" property via an explicit
  `release`.
- `EditGroup::next_group` uses a process-global `AtomicU64`. In Blood make the
  counter a field of the editor state; nothing in the buffer requires a global.
- Non-UTF-8 bytes must stay editable (`lib.rs:1`). Blood `str` is UTF-8;
  keep the buffer as `std.bytes.Bytes`/`Vec<u8>` and expose text only where
  the Rust code already does (`Document` text, config strings).
- `pkg/ui/doc` (`Document`, `EditorSession`, `Selection`, `Edit`, `EditDelta`,
  `remap_span`, `HistoryLimit`, undo/redo) overlaps this crate. It is a
  committed UTF-8 document; our buffer is byte-oriented with a gap and an
  explicit 256 MiB cap. **Recommendation: port `Buffer`** and revisit `ui.doc`
  only if the spike shows its byte-level guarantees are unnecessary — see §7.

### 2.2 `fiveed-config` (566 lines) → `fiveed.config`

| Rust item | Blood module | Surface |
| --- | --- | --- |
| `Config`, `Value`, `Entry`, parser | `fiveed.config.parse` | `Config::{parse,parse_with_limit,get,string,number,color,flag,value_count,len,is_empty,iter}`; `Value::{String,Int,Bool,Reference,List}`, `Value.string`; budgets `MAX_CONFIG_BYTES`, `MAX_ASSIGNMENTS`, `MAX_VALUES`, `MAX_LIST_ELEMENTS`, `MAX_WORD_BYTES`, `MAX_REF_HOPS` |
| `Bindings` | `fiveed.config.bindings` | `Bindings::{load,resolve,key_for,chords,count}`, modifier bits `CONTROL/ALT/SHIFT/SUPER` |
| `Paths` | `fiveed.config.paths` | `Paths::{user_directory,discover,find,load}` |
| generated `commands.rs` (from `data/commands.tsv`) | `fiveed.config.commands` | `Command` enum/table, `Entry { id, name, interactive, description }` |

`fiveed.config` needs `std.sys.Fs` for `Paths.load` and `std.sys.Env` for the
user directory (`std.sys.Env.var`). Pure parsing needs nothing.

Design notes:

- The file format is a custom `key = value;` DSL with lists, references and
  palette indices, not TOML. `pkg/config` therefore does **not** replace the
  parser; its `Snapshot`/`Value`/`@derive(config.Config)` machinery is a
  possible host for typed decoding later. Port the parser as written; keep
  the budget constants as `const`s.
- `build.rs` generates `commands.rs` from `data/commands.tsv` (`include!(concat!(env!("OUT_DIR"), ...))`).
  Blood has no build scripts. Options: (a) a `@derive`-generated command table
  from an enum in source; (b) check in a generated `.blood` file and a small
  generator run by hand/CI; (c) `@derive(cli.Command)` if its shape fits
  (`skills/blood/SKILL.md` lists `@derive(cli.Command)/cli.parse`). Prefer (b)
  for fidelity: the TSV stays the single source of truth and the generator is
  ~50 lines.
- `Bindings` stores chords as `(String, u8)`. Blood's `ui.tokens.KeyChord` and
  `tui.matches_chord` already exist for matching; keep the stored form as
  strings + mod bits and convert at the boundary, so `bindings.5ed` stays
  byte-compatible.

### 2.3 `fiveed-syntax` (1,659 lines) → `fiveed.syntax`

| Rust module | Blood module | Surface |
| --- | --- | --- |
| `kind.rs` (`Kind`, `Category`, macro-generated) | `fiveed.syntax.kind` | `Kind` enum, `Category`, `Kind.category` |
| `lib.rs` (`Lexer`, `Token`) | `fiveed.syntax.lex` | `Token::{at,end,kind,preprocessor}`, `Lexer::{new,with_limit,saw_end}`, `MAX_TOKENS` |
| `index.rs` (`Index`, `Worker`, `Snapshot`, `Job`, `Symbol`, `Nest`) | `fiveed.syntax.index` | `Index::{parse,parse_into,enclosing,at}`, `Symbol`, `SymbolKind`, `Nest`, `NestClose`, `MAX_ENCLOSING_DEPTH`, `Snapshot`, `Job`, `Indenter`, `Worker::{spawn,forget,retire,spare,submit,ready}` |

`fiveed.syntax` is pure (`caps: []`).

Design notes:

- `Worker` is a dedicated thread with `mpsc` channels, a `Condvar` queue and a
  recycled `Index` (`index.rs:367`). In Blood: a `scope { fork { .. } }` plus
  `std.sync.Channel<Job>` / `Channel<Finished>`; recycling stays a plain
  `Vec` handed back through a channel. `Worker::spawn` takes a function
  pointer `Indenter`; Blood stored `fn(...)` values cannot capture and carry no
  ambient services, which is fine here (indenters are pure) but means the
  worker loop itself must be a named `fn` or an inline closure inside the
  `fork`.
- Highlighting: `pkg/syntax` produces `Run`/`Span`/`Tone` for 13 languages with
  a line-oriented incremental `Lexer`. Our `Lexer`/`Kind` predates it and
  carries richer kinds (preprocessor, categories). Decide in the spike:
  adopt `pkg/syntax` for highlighting and keep `fiveed.syntax.index` for
  symbols/nesting/indent. Do not port two highlighters.
- `Index` is also the natural feed for a Blood editor's breadcrumbs/outline;
  `pkg/grammar` (DFA/EBNF/VM) is available if we ever want real parsing, but
  the 963-line bracket/keyword scanner is not worth replacing up front.

### 2.4 `fiveed-git` (3,122 lines) → `fiveed.git`

| Rust module | Blood module | Surface |
| --- | --- | --- |
| `lib.rs` (status model, 805 lines) | `fiveed.git.model` | `Stage`, `Status`, `Change`, `Item`, `ListKind` (+ `ALL/COUNT/index/title`), `TABS`, `Lists`, `Row`, `Snapshot`, `Action`, `Preview::{patch,hunks,hunk}`, `clean` |
| `lib.rs` (`Repository`, `Task<T>`) | `fiveed.git.repo` | `Repository::{preview,execute,refresh...}`, `Task::{running,cancel,poll}`, `refresh_graph` |
| `process.rs` (1,089 lines) | `fiveed.git.process` | `GitError`, `Output`, `Running`, `run_bounded`, `is_cancelled`, `Runner::{run,run_with}` |
| `ops.rs` | `fiveed.git.ops` | `Op`, `OpAction`, `ignore_line` |
| `refs.rs` | `fiveed.git.refs` | `RefAction`, `Info::{push_remote,split_remote}` |
| `history.rs` | `fiveed.git.history` | `Step`, `Reset`, `Edit`, `Commit`, `Info::find`, `Undo`, `undo_plan`, `commit_files`, `commit_file_diff`, `commit_message` |
| `lines.rs` | `fiveed.git.lines` | line-range staging (`lines(staged, range)`) |

`fiveed.git` needs `std.sys.Fs` and `std.sys.Process` (writes).

Design notes — the big fork in the road:

- The Rust crate **shells out to `git` for everything**. Blood's `pkg/git` is a
  pure-Blood, read-only local Git implementation with no shell-outs:
  discovery, index v2–v4, packs, refs, rev-parse/walk/merge-base, diffs,
  status, `.gitignore` (`pkg/git/README.md`). Its non-goals: no transport
  (fetch/pull/push), read-only.
- **Recommended split:** reads (`Snapshot`, history, `Preview`, refs listing,
  status) move onto `pkg/git` + `pkg/diff` and stop spawning processes at all;
  writes (`stage`, `commit`, `push`, `pull`, `fetch`, branch ops, `Action`)
  stay process-based through `std.sys.Process`. That deletes most of
  `process.rs` and all of the porcelain parsing, and it removes the
  "git binary missing/odd locale" failure mode for the read path.
- Two caveats. (1) `pkg/git` refuses split-index and sparse-directory index
  extensions fail-closed, has no `reftable`, and skips non-UTF-8 index paths —
  confirm those are acceptable before committing to it. (2) Killing a process
  *group*: the Rust runner puts each child in its own group and kills the
  group with a 100 ms TERM→KILL grace (`process.rs`). `std.sys.Process.kill`
  explicitly rejects pid 0 and pids that would signal a process group
  (`std/sys.blood`, `service std.sys.Process`, `kill` doc: "A pid of 0 or above INT_MAX would signal a
  process group, so it fails EINVAL instead"). So group-kill needs either
  `pkg/pty`'s session signaling or a small FFI layer; until then, a timed-out
  `git` may leave children. See §7.
- `Task<T>`'s poll-from-the-UI-loop design becomes `Channel` + `CancelSource`
  inside the app scope. `Task::poll -> Option<io::Result<T>>` maps to
  `ch.try_recv()`; `Task::cancel` maps to `CancelSource.cancel` plus a
  `defer` that cancels if the task handle is dropped early. `is_cancelled` is
  already an error-shape check and maps to a `Cancelled` variant of
  `GitError`.
- `Preview::hunk` and `Action::Patch` are pure byte surgery on a unified diff
  (`lines.rs`, `lib.rs:624-660`); `pkg/diff` (`patch.blood`, `lines.blood`,
  `render.blood`) may replace them, but the hunk-index-to-`Action` mapping is
  ours and small — port it.

### 2.5 `fiveed-project` (1,312 lines) → `fiveed.project`

| Rust module | Blood module | Surface |
| --- | --- | --- |
| `lib.rs` (`Project`, 756 lines) | `fiveed.project.project` | `Project::{load,names,binding,approved,approve,path,reprint,rewritten,command}` |
| `jobs.rs` | `fiveed.project.jobs` | `Build::{discover,shell,argv,spawn}`, `Job::{stop,stopping,finished,poll}`, `host_mode`, `STOP_GRACE` |
| `diagnostics.rs` | `fiveed.project.diagnostics` | `Diagnostic::parse`, `Severity` |
| `reprint.rs` | `fiveed.project.reprint` | `print(config) -> str` (config round-trip) |

`fiveed.project` needs `std.sys.Fs`, `std.sys.Process`, `std.sys.Env`.

Design notes:

- The trust check (`trusted_owner`, `trusted_writers`, POSIX ACL xattr read via
  `getxattr`, `geteuid`) has no counterpart in `std.sys.Fs`. `std.os.Libc` is
  the escape hatch (FFI, `allow_ffi: true`) — `std/sys/fs.blood` shows the
  pattern of `extern service` declarations. Budget real effort for this: it is
  the only security-critical FFI in the port. Fallback for the first milestone:
  refuse to load a project file whose owner/mode check cannot be performed
  (fail closed) rather than skip the check.
- `Job` is a spawned child with stdout/stderr capture, a 2 s stop grace, and
  non-blocking `poll`. Maps to `std.sys.Process` (`run_status`,
  `spawn_io`, `kill`), a `Channel` for output, and `Tasks.with_timeout` for the
  grace. `Build::argv(host: bool)` reflects the Flatpak/host split; keep it,
  but note the Flatpak packaging is gone (Wave A) so `host_mode` can shrink to
  the flag check.
- `reprint.rs` re-emits a `Config` as canonical `config.5ed`; this is the
  round-trip test that pins the parser, so port it early and keep it as a
  property test (`std.Tape`).
- `Diagnostic::parse` is pure string work; port as-is with `std.text`.

### 2.6 `fiveed-terminal` (3,536 lines) → `fiveed.agentterm`

This is the crate that shrinks the most. Its four subsystems are all covered
by first-party Blood packages:

| Rust module | Fate | Blood equivalent |
| --- | --- | --- |
| `cell.rs` (215) | delete | `pkg/terminal` `cell.blood` (`Cell`, `Grid`), `pkg/vt` `cell.blood` |
| `screen.rs` (917), `parser.rs` (544), `emulator.rs` (432) | delete | `pkg/vt` (`Terminal`, `feed`, `page`, `screen`, `select`, `format`) |
| `input.rs` (212) | delete | `pkg/terminal` `input.blood` + `encode.blood` (`encode_key`, `encode_mouse`, paste) |
| `select.rs` (261) | delete | `pkg/vt` selection + `select_tests.blood` |
| `watch.rs` (`DirWatch`, 309) | replace | `pkg/watch` `Watch` (recursive, linear, `next_batch`) |
| `lib.rs` `Agent` + `Terminal` (646) | port, thin | `fiveed.agentterm` over `pty.Pty` + `vt.Terminal` + `terminal.Screen` |

Surface to keep: `Agent::{configured, spawn}`, `Terminal::{screen,
scrollback, resize, scroll, paste, input, select_*, mouse, poll_read}`,
`DOUBLE_CLICK`, `selection_span`. Everything else is the emulator, which
`pkg/vt` already implements with more coverage (Kitty graphics, OSC 133,
reflow, scrollback compression).

`fiveed.agentterm` needs `.Env`, `.Fs`, `.Process` plus `pty.PtySys`,
`std.os.Libc`, and (for the host edge) `terminal.HostSys` /
`terminal.TermWakeCtlSys` on the UI thread only.

Design notes:

- `pkg/pty`'s `Pty` is `linear` with a private guard, and its README is
  explicit that `Pty.close` / `kill_and_close` block for up to 2 s and must be
  offloaded to a background worker whenever a UI event loop is running. The
  Rust code's `stop`/`STOP_GRACE` logic maps to: send `Signal.Terminate` via
  `Pty.signal`, wait with `with_timeout` on a worker task, then
  `kill_and_close` in the worker; the UI only sees a message.
- The `Terminal` wrapper keeps its bounded input queue and `poll_read(budget)`
  shape; under Blood the queue is a `std.sync.Channel` and the "budget" is a
  `wait_deadline` passed to the host layer (`pkg/terminal`'s `u.wait_deadline`,
  `pkg/tui`'s `rt.poll_host`). Do not keep a `Duration`-bounded poll loop that
  sleeps; drive it from the TUI's wake edge.
- `DirWatch` → `pkg/watch.Watch` is a strict upgrade: recursive, coalescing,
  deadline-exact `next_batch`, linear handle with `defer watch.Watch.close`.

### 2.7 The new shell: `fiveed.app` (not in the surviving crates)

Not a port, but the architecture must say where it lives. `fiveed.app` owns:

- `Msg` (one `@derive(Copy)` enum) and `State`;
- `draw(state, mut View<Msg>)` using `tui`, `tui.kit` (panel, status bar, tabs,
  modal, toast, table) and `tui.VList` for listers (git changes, search
  results, compilation output);
- key routing: `Bindings::resolve` → `Command` → action;
- `tui.text_input` for prompts (uses `pkg/ui/doc`), `terminal.has_term_hazard`
  / `sanitize` for any external string (build output, git output, file
  names) before it reaches `v.text` — the `pkg/tui` README is explicit that
  untrusted strings go through `text_untrusted` or are sanitized;
- `ffi: Ffi {}` plus the grants the `pkg/tui` README prints:
  `Dep { name: "tui", caps: [.Env], allow_ffi: true }` and
  `Grant { via: ["tui", "terminal"], caps: [.Env], allow_ffi: true }`, and
  `provide { std.sys.Host, std.os.Libc, std.os.ExitCleanup, terminal.HostSys,
  terminal.TermWakeCtlSys }` in `main`.

The existing `docs/` (buffers-and-jumps, code-index, git, projects) describes
editor behavior that lives in the deleted `fiveed-ui` crate; that behavior is
out of scope for this wave and will be rebuilt on `pkg/tui` later.

## 3. Rust concept → Blood concept

| Rust | Blood | Notes |
| --- | --- | --- |
| `trait` + `impl` | `trait` + `impl` for **pure** polymorphism; `service` + `layer` for anything that needs OS access | Verified in `docs/guide/effects.md`: traits and `impl` are strictly pure — `needs` on a trait/impl is a syntax error, and a trait method cannot take a `fails E` callback. A capability-bearing interface must be a `service` with `needs` on each `layer`. Example in the repo: `pub shareable service std.sys.Clock default std.sys.Clock.Live { .. }` (`std/sys.blood:8`), `pub shareable service std.sys.Process default std.sys.SystemProcess` (`std/sys.blood:503`). |
| error enum + `thiserror` | `@derive(Copy, Eq, Show) enum E { .. }` used in `fails { E }` | `?` propagates, `??` defaults, `catch { E.V { .. } => .. }` handles. `GitError` becomes an enum in a `fails` row; `io::Result` becomes `std.sys.IoError`; `io::ErrorKind::Denied` becomes `std.sys.IoKind.Denied` (`pkg/git/README.md` uses that exact shape). Error types must satisfy `Discard`. |
| `Box<dyn Error>` / string errors | no trait objects; use a concrete enum and `std.text.show`/`Show` for display | `Config::parse` returning `Result<Self, String>` becomes `fails { Malformed }` or a `ConfigError` struct; `Document::edit -> Result<(), &'static str>` becomes a small enum (`Overlapping`, `OutOfRange`). |
| OS services (`rustix`, `std::fs`) | `needs { std.sys.Fs }`, `std.sys.Process`, `std.sys.Env`, `std.sys.Clock`, `std.sys.Stdio`; wired by `provide { L }` at `main`/test roots | Library code declares the narrowest row. Tests substitute `std.sys.MemFs`, `std.sys.Clock.Fixed`, `std.tasks.Tasks.Deterministic` — this is how the golden/fuzz corpora in `crates/*/tests/` become deterministic. `caps` in `package.blood` bounds what a package may provide/need. |
| `std::thread`, `mpsc`, `Condvar`, `Mutex`, `AtomicBool`, `JoinHandle` | `scope { fork { .. } }` → linear `Task<T,E>`, `std.sync.Channel<T>`, `std.sync.CancelSource`/`CancelToken`, `std.sync.Mutex`, `std.sync.Atomic` | `scope` joins on exit; `all`/`race`/`with_timeout` cover the fan-in cases; `Task.cancel` + `CancelToken` replace the `Drop`-cancels-thread trick (`crates/fiveed-git/src/lib.rs:721`). Workers reach only `shareable` services (`docs/guide/concurrency.md`), which is why `fiveed.git.process`'s runner state must be `shareable` or stay on the task's own stack. |
| `Arc<Mutex<..>>`, `Rc<Cell<..>>` | `std.sync.Shared<T>` (linear atomic RC) for cross-task sharing; `std.cell.Cell<T>` for single-thread interior mutability | `std/cell/lib.blood` documents `Cell` as single-threaded, `!Shareable`, `T: Copy + Storable`. Weak refs do not exist — see the `Anchor` redesign in §2.1. |
| `&mut [View]` threaded through edits | `mut views: [View]` slice param, or hold views in the editor state and pass a `Vec<View>` | Same semantics; note `Buffer::edit` mutates views *and* itself, so the call site must not alias (`docs/guide/ownership.md` rule 4/5). |
| `Cow<[u8]>` | `view [u8]` for the borrowed case + explicit copy into `std.bytes.Bytes` | A gap buffer cannot hand out one contiguous view across the gap; see §2.1. |
| `Drop` for cleanup/cancel | `defer` / `errdefer`, `linear` types, explicit `close`/`release` | Blood has no `Drop` (`std/tasks.blood`). `Document` has no fd (good); `Job`, `Task`, `Watch`, `Pty`, `Fd` are all linear or scope-bound. |
| `build.rs` codegen | `@derive`, or a checked-in generated `.blood` file | `commands.rs` from `data/commands.tsv` — see §2.2. |
| `Send`/`Sync`/`'static` bounds | `Portable`, `Shareable`, `Discard` bounds; `shareable service` | `Task<T, E>` requires `T: ?Discard`; channels require `T: ?Discard + std.Portable`. |
| `std::time::Instant`/`Duration` | `std.time.Duration`, `std.time.Timer.start()/.elapsed_ns()` | `DOUBLE_CLICK = 400ms`, `STOP_GRACE = 2s` become `std.time.millis(400)`, `std.time.millis(2000)`. |
| `std::path::Path`/`OsStr` | `str` paths, `std.path.{join,parent,normalize,relative}`, `std.path.OsPath` for non-UTF-8 | `pkg/git` notes non-UTF-8 index paths are skipped; our `Refs` code handles `OsStr` (`refs.rs:70`) and must either accept the restriction or use `OsPath`. |
| `serde`/JSON | `@derive(std.Json)` + `std.json` | Only needed if a Blood-side format wants JSON; `config.5ed` and `project.5ed` stay their own DSLs. |

## 4. What Blood provides vs what we must write

**Provided (do not rewrite):** TUI runtime/layout/focus/widgets/headless test
driver (`pkg/tui`); cell grid, diff encoder, input decoder, terminal host
(`pkg/terminal`); VT emulator (`pkg/vt`); PTY (`pkg/pty`); recursive watch
(`pkg/watch`); read-only git (`pkg/git`); diff/patch/merge (`pkg/diff`);
line lexer for 13 languages (`pkg/syntax`); fuzzy matching (`pkg/fuzzy`);
filesystem/process/env/clock/stdio services (`std.sys`); channels, mutex,
atomics, structured tasks (`std.sync`, `std.tasks`); bytes/vec/map/set/text/
sort/time/json/path/log (`std`); test doubles `std.sys.MemFs`,
`std.sys.Clock.Fixed`, `std.tasks.Tasks.Deterministic`, `std.Tape` property
tests; `std.r#test.TempDir`.

**Must be written:**

1. `fiveed.core.buffer` — gap buffer, split line index, undo/redo chain,
   anchor slots, KMP search over the gap (no std equivalent; `pkg/ui/doc` is
   UTF-8-only and has no line index).
2. `fiveed.core.file` — `Document` lifecycle (stamp compare, reload diff,
   atomic save) over `std.sys.Fs`.
3. `fiveed.config.parse` — the `key = value;` DSL with its budgets and
   reference/palette resolution. `pkg/config`/`pkg/toml` do not parse this
   syntax.
4. `fiveed.config.bindings` — chord tables and command resolution.
5. `fiveed.syntax.index` — symbol/nesting/indent index and its worker.
6. `fiveed.git.model`/`repo` — status model, `ListKind` tabs, `Snapshot`,
   `Preview` hunk→action mapping, write-path orchestration.
7. `fiveed.git.process` (reduced) — bounded child process with timeout, output
   cap and cancellation, on `std.sys.Process`; group-kill is the open item.
8. `fiveed.project.project` — `project.5ed` load, trust check (needs FFI for
   ACLs), command binding, `reprint`.
9. `fiveed.project.jobs` — build discovery/spawn/stop over `std.sys.Process`.
10. `fiveed.project.diagnostics` — compiler output parser (pure).
11. `fiveed.agentterm` — `Agent` config, `Terminal` wrapper, wake/queue glue.
12. `fiveed.app` — the shell, `Msg`, `draw`, `update`, key routing.
13. The `commands.tsv` → `.blood` generator (or a `@derive` equivalent).

## 5. Risks and gaps

Ranked by what would hurt most if discovered late.

1. **Pre-alpha churn with no back-compat.** Blood states "no backward
   compatibility before 1.0"; the skill is pinned to `v0.0.30` syntax and
   `blood rewrite --to X.Y.Z` exists because syntax moves. Every Blood package
   here would be written against a moving compiler, and `pkg/tui`/`pkg/vt`/
   `pkg/pty` are themselves young. Mitigation: pin `toolchain: "0.0.30"` in
   `workspace.blood`, keep the port behind the Rust implementation until the
   shell can replace it, and budget a rewrite pass per compiler bump.
2. **Gap-buffer/UTF-8 model mismatch.** `fiveed-core` is byte-oriented with a
   gap and explicitly supports non-UTF-8 content; Blood's text type is UTF-8
   `str`, and `pkg/ui/doc` is a UTF-8 committed document. Either we keep the
   buffer as bytes (more code, no `str` conveniences) or we accept a UTF-8-only
   editor (a behavior regression). This needs a decision before any editor
   work, not during it.
3. **Process-group kill and ACL/xattr checks are not in `std.sys`.**
   `std.sys.Process.kill` refuses pids that would signal a process group
   (`std/sys.blood`, `std.sys.Process.kill`), while `fiveed-git` relies on killing the child's
   whole group on timeout; and `fiveed-project`'s trust check reads POSIX ACL
   xattrs. Both need an FFI layer (`allow_ffi: true`, `std.os.Libc`), which
   reintroduces the exact `unsafe`/FFI surface the Rust crates were written
   to avoid (`#![forbid(unsafe_code)]`).
4. **`pkg/git` is read-only and refuses some repos.** No transport, no
   reftable, split-index and sparse-directory extensions refused fail-closed,
   non-UTF-8 index paths skipped. If a 5ed user has one of those, the read path
   must fall back to the `git` binary — which means keeping the porcelain
   parsing we hoped to delete.
5. **No `Drop`, no weak references, no build scripts.** Three Rust idioms the
   port depends on have no direct equivalent (§3). Each has a workaround, but
   each workaround is design work: linear handles and `defer` for cleanup,
   slot-table anchors instead of `Weak`, and a checked-in codegen step for
   `commands.tsv`.
6. **Worker/service constraints.** `fork` workers only reach `shareable`
   services and `std.tasks.Tasks.Live` workers get 8 MiB stacks; stored
   `fn(...)` values cannot capture or carry `needs`. The syntax worker and git
   runner both need their state reshaped to fit (channels for results, no
   ambient service calls inside stored callbacks).
7. **Trait vs service split.** Rust code that puts I/O behind a trait
   (`trait Repo`, `trait Clock`) cannot be transliterated: traits are pure in
   Blood, so those interfaces must be redesigned as services with layers. This
   is mostly a naming/shape change but touches every mock in the test suite.
8. **Toolchain and platform.** Native builds need Clang 16+/19+, `pkg/pty`
   and `pkg/terminal` compile C or call `kernel32`; `pkg/vt`/`pkg/tui` are
   zero-C but `main` still needs `ffi: Ffi {}`. WebAssembly is not a target
   for the editor (no PTY, tasks run inline) — drop any wasm ambition.
9. **Test-corpus migration.** 181 `#[test]` functions plus five fuzz/golden
   suites (`crates/fiveed-syntax/tests/golden.rs`,
   `crates/fiveed-terminal/tests/cases.rs`, `encoding.rs`, `streams.rs`) pin
   current behavior. They are the spec; they must be re-expressed as
   `test "..."` blocks with `std.Tape` properties and `pkg/tui`'s
   `tui.TestApp` / `golden_diff` before the port can be trusted.
10. **`config.5ed` compatibility.** `Bindings` and the `commands.tsv` table are
    user-visible formats; a Blood port that changes key names or chord
    encodings breaks existing configs. Keep the file formats frozen.

## 6. Phased delivery

**First milestone (M0) — "buffer and file, headless".**
`fiveed.core` ported as `fiveed.core.buffer` + `fiveed.core.file`, with the
existing `crates/fiveed-core` test corpus re-expressed as Blood tests
(`blood test pkg/fiveed/core`). No UI, no FFI, `caps: [.Fs]` only. Acceptance:
gap-buffer round-trip against a reference model, line-index exactness after
1,000 edits near the top (the `line_index_tests` case in
`crates/fiveed-core/src/lib.rs`), reload-diff anchors, and the 256 MiB cap.
This is the right first milestone because it is pure, has no dependency on
any Blood package's maturity, and the whole editor is worthless if it is
wrong.

| Phase | Contents | Gate |
| --- | --- | --- |
| **M0** | `fiveed.core` (buffer, endings, file), ported tests | `blood test` green on the core corpus; no FFI; `caps: [.Fs]` |
| **M1** | `fiveed.config` parse + bindings + paths + command table; `commands.tsv` generator | round-trip `reprint` property test; shipped `config.5ed` parses identically |
| **M2** | `fiveed.syntax` lex + index + worker; decide `pkg/syntax` adoption | golden corpus matches; worker under `scope`/`Channel`, cancels cleanly |
| **M3** | `fiveed.agentterm` on `pkg/pty` + `pkg/vt` + `pkg/watch` | spawn a shell in a `tui.TestApp`-driven harness, feed bytes, select text, resize, kill |
| **M4** | `fiveed.git` read path on `pkg/git` + `pkg/diff`; write path on `std.sys.Process` | status/log/diff parity on a fixture repo; timeout+cancel leaves no child |
| **M5** | `fiveed.project` (project load, trust check FFI, builds, diagnostics) | `Project::load` refuses untrusted files; build job stops within `STOP_GRACE` |
| **M6** | `fiveed.app` shell: buffers, panels, listers, git panel, build output, agent panes | feature parity checklist against `docs/*.md`; golden frames via `tui.golden_diff` |
| **M7** | Cut over; retire the Rust crates | CI runs both until M6 is green |

M0–M2 are independent of the risky FFI items; M4 and M5 are where the
process-group-kill and ACL gaps must be resolved. If M4's group-kill or M5's
trust check turns out to be unworkable without a large FFI surface, the
fallback is to keep those two leaves in Rust behind a small FFI boundary —
decide that at M4, not at M6.

## 7. Questions the feasibility spike (C2) must answer

1. Does `blood test` run a package whose only capability is `std.sys.Fs`, and
   does `std.sys.MemFs` cover the `Document` reload/save tests?
2. `std.sys.Stat` field names and whether mtime/ino are exposed without FFI.
3. Can a `scope`/`fork` worker be cancelled deterministically with
   `Tasks.Deterministic` in tests (for `fiveed.syntax.Worker`)?
4. Does `pkg/tui`'s `TestApp` drive a buffer+keymap loop well enough to
   replace `fiveed-terminal`'s `cases.rs` harness?
5. Can `pkg/git` open this repo (or a fixture) and produce status/diff equal
   to `git status --porcelain`?
6. Does a `fails { E }` enum with ~15 variants stay ergonomic at `fiveed.git`
   call sites, or is a struct error with a `kind` field better?
7. What does `blood build` do with a workspace of 7 packages and one binary —
   and how long does a clean build take?

## Appendix: Blood sources verified for this document

Fetched from `github.com/anomalyco/blood` at `dev` on 2027-01-01 (the skill
notes `v0.0.30` as the matching snapshot):

- `skills/blood/SKILL.md` — syntax table, `std` signatures, ownership,
  pitfalls, CLI, install.
- `README.md` — language claims, package list (`ui`, `tui`, `terminal`, `vt`,
  `pty`, `watch`, `git`, `syntax`, `diff`, `fuzzy`, `config`, `toml`).
- `docs/guide/language.md`, `docs/guide/ownership.md`,
  `docs/guide/effects.md`, `docs/guide/concurrency.md`,
  `docs/guide/packages.md`, `docs/guide/tui.md`.
- `std/sys.blood` — `service std.sys.Clock`, `service std.sys.Process`
  (including the `kill` group-signal restriction), `extern service` pattern.
- `std/sys/fs.blood` — `service std.sys.Fs` operations (`read`, `read_text`,
  `write`, `list`, `stat`, `open`, `read_some`, `write_all`, `rename`,
  `remove`, `make_dir_all`, `sync`, `close`).
- `std/tasks.blood` — linear `Task<T,E>`, `service Tasks`, `Tasks.Live`,
  `Tasks.Deterministic`, `CancelToken`, and the note that Blood has no `Drop`.
- `std/cell/lib.blood` — `std.cell.Cell<T>` (`@interior_mut`, `!Shareable`,
  `T: Copy + Storable`).
- `pkg/tui/README.md`, `pkg/tui/package.blood` — `Runtime`, `TestApp`, `VList`,
  `tui.kit`, wake channel pattern, `caps: [.Env]`, `ffi: Ffi {}`.
- `pkg/terminal/README.md`, `pkg/terminal/package.blood` — grid, encoder,
  input decoder, host, `std/rt/term_exit` on macOS/Linux, `win_console` on
  Windows.
- `pkg/vt/README.md`, `pkg/vt/package.blood` — `caps: []`, zero FFI emulator,
  paged scrollback, selection, search, reflow, Kitty graphics.
- `pkg/git/README.md`, `pkg/git/package.blood` — modules, limits, read-only
  non-goals, `std.sys.IoKind.Denied` error shape.
- `pkg/pty/README.md`, `pkg/pty/package.blood` — linear `Pty`, `SpawnOptions`,
  `WinSize`, `Signal`, `ExitStatus`, blocking close guidance.
- `pkg/watch/README.md` — recursive watcher, `Watch` linear, `next_batch`.
- `pkg/config/README.md`, `pkg/config/package.blood` — snapshots, layered
  loader, `@derive(config.Config)`.
- `pkg/syntax/README.md`, `pkg/syntax/package.blood` — 13-language lexer,
  `Lang`/`Tone`/`Run`/`Span`/`Lexer`.
- `pkg/ui/doc/README.md` — `Document`/`EditorSession`/`Edit`/`remap_span`
  (candidate overlap with `fiveed-core`).
- Directory listings for `pkg/{tui,terminal,vt,git,syntax,grammar,config,pty,watch,fuzzy,diff,toml}`
  and `std/` used to confirm the packages and file names cited above.

Rust-side citations are from this worktree: `crates/fiveed-core/src/{lib.rs,endings.rs,file.rs}`,
`crates/fiveed-config/src/lib.rs`, `crates/fiveed-config/build.rs`,
`crates/fiveed-syntax/src/index.rs`, `crates/fiveed-git/src/{lib.rs,process.rs,refs.rs}`,
`crates/fiveed-project/src/{lib.rs,diagnostics.rs}`, `crates/fiveed-terminal/src/{lib.rs,watch.rs}`.
