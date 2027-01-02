# M6 app shell: `fiveed.app` design and contract (M6.0)

Status: M6.0 contract landed (`blood/pkg/fiveed.app/` compiles, `blood check` and
`blood test` green). This document is the design for M6.1–M6.5 and the parity
checklist M6 is judged against. It records the M6.0 probes with exact commands
and verbatim signatures.

## 1. Scope

The Rust UI that M6 replaces was `crates/fiveed-ui` (68 files, 909,174 bytes) plus
`crates/fiveed-app` (3 files, 49,892 bytes): ~960 KB of immediate-mode drawing,
text layout, vt/pty pane glue, git panel, listers and prompts, written against
its own terminal stack.

`fiveed.app` is **not** a line-by-line port. It is a fresh, smaller shell that
reproduces the same user-visible behaviour (the `docs/*.md` pages) on top of
`pkg/tui` (retained-frame declarative views, layout, focus, rasterizer, input)
and the M0–M5 packages that already own the model:

| Already implemented (M0–M5) | Used by the shell for |
| --- | --- |
| `fiveed.core` (`Document`, `Buffer`, `View {cursor, mark}`, anchors, undo) | text, cursor/mark, edits, jump anchors |
| `fiveed.config` (`Config`, `Bindings`, `Command`, `COMMANDS`) | config.5ed, bindings.5ed, the command table |
| `fiveed.syntax` (`Index`, `Worker`, highlighter) | code highlighting, decls, jump-to-definition |
| `fiveed.git` (`Snapshot`, `Lists`, `Task`, `ops`) | git panel data and writes |
| `fiveed.project` (`Project`, `jobs.Build/Job`, `Diagnostic`) | project.5ed, build jobs, jump parsing |
| `fiveed.agentterm` (`Agent`, `Terminal` over `vt`+`pty`, `select`, `watch`) | agent panes |
| `pkg/tui` (`Runtime`, `View`, `VList`, `TextInputState`, `kit`, `TestApp`) | the whole frame, focus, input, tests |

What the shell itself must own: `State` + `Msg`, key routing, the draw tree,
listers, the git panel view, the build panel view, agent pane view, prompts and
overlays, the run-loop session (live `Terminal` handles and job channels) and
`main`.

In M6: everything in the parity checklist marked **M6.x** below.
Catch-up wave (after M6, tracked in §11): keyboard macros (`*keyboard*`),
snippets, `project_reprint`, theme/font keys, `execute_any_cli` repeat,
follow-mode animation + agent status dots, the touched-file watcher, and
agent-pane mouse selection/drag, and git history rewrites
(rebase/reword/drop/squash/fixup/edit/move/cherry-pick/revert/reset, in-progress
continue/abort/skip, reflog undo).

## 2. Probes (M6.0) — results

All commands run from `blood/` with `export PATH="$HOME/.blood/bin:$PATH"`.

### (a) Can a workspace package depend on `tui` and compile a `main`?

Yes. `blood/pkg/fiveed.app/package.blood` now declares:

```
Package {
    name: "fiveed.app"
    version: "0.1.0"
    entry: "fiveed.app.main"
    caps: [.Clock, .Env, .Fs, .Process]
    test_caps: [.Clock, .Env, .Fs, .Process, .Scheduler, .Stdio]
    ffi: Ffi {}
    deps: [
        Dep { name: "tui", source: .Blood, caps: [.Env], allow_ffi: true }
        Dep { name: "terminal", source: .Blood, caps: [.Env], allow_ffi: true }
        Dep { name: "ui.tokens", source: .Blood }
        Dep { name: "fiveed.core", caps: [] }
        Dep { name: "fiveed.config", caps: [.Env, .Fs] }
        Dep { name: "fiveed.syntax", caps: [] }
        Dep { name: "fiveed.git", caps: [.Clock, .Env, .Fs, .Process], allow_ffi: true }
        Dep { name: "fiveed.project", caps: [.Clock, .Env, .Fs, .Process], allow_ffi: true }
        Dep { name: "fiveed.agentterm", caps: [.Clock, .Env, .Fs, .Process], allow_ffi: true }
    ]
}
```

Facts established by probing:

- `tui` and `terminal` are **locked package dependencies**, not workspace
  members. `blood pkg info tui` → `tui 0.1.0`, tag `v0.0.30`, rev
  `c28f09053cb2`, path `pkg/tui`, `deps: [fuzzy, terminal, ui.doc, ui.tokens]`,
  `caps: [.Env]`, `allow_ffi: true`. `blood pkg lock` after the edit:
  `pkg: 13 verified dependencies` (adds `tui`, `fuzzy`, `ui.doc`).
- **No workspace `Grant` is needed.** `blood/workspace.blood` is unchanged
  (`grants` still holds only `Grant { via: ["watch", "walk"], ... }`). The
  architecture §2.7 suggestion `Grant { via: ["tui", "terminal"], caps: [.Env],
  allow_ffi: true }` is not required for locked-package deps; the caps and
  `allow_ffi` are declared on the `Dep` entries in the package manifest.
- **`ffi: Ffi {}` on `fiveed.app` is required**, not optional: removing it makes
  `blood check` refuse `fiveed.app.main` with
  `[check] rejected service_wiring: cannot provide \`std.os.Libc\`: package does
  not declare capability \`.Ffi\`` (because `main` provides `terminal.HostSys`
  and `std.os.Libc`).
- **`allow_ffi: true` must propagate** on `fiveed.git`, `fiveed.project` and
  `fiveed.agentterm` deps: without it `blood check` refused 233 definitions
  (`cannot provide \`fiveed.project.project.TrustSys\`: package does not declare
  capability \`.Ffi\``).
- `ui.tokens` is a direct dep so `main` and tests can name `ui.tokens.Theme.Dark`
  (the `Runtime.new` argument); `TestApp.new` also uses it.
- `blood pkg lock` → `blood check` → `ok: check`.

### (b) Does `blood build` produce a runnable binary?

Yes, one binary for the whole workspace:

```
blood build fiveed.app.main -o /home/samh/.hermes/profiles/eng/cache/scratch/fiveed-m6
warning: Clang 23.1.5 has a known loop-vectorization miscompile at -O2/-O3; upgrade to Clang 23.1.8+ or set BLOOD_CC to another Clang 16+ driver
ok: built fiveed.app.main -> /home/samh/.hermes/profiles/eng/cache/scratch/fiveed-m6
```

940,528 bytes, ELF executable, 13 packages linked. `blood build` usage:
`blood build [ENTRY] [-o OUT] [--dev|--release] [--emit exe|dylib|cdylib|staticlib|ir]`.
Run with stdin from `/dev/null` (not a tty) it exits `1`: `tui.run`'s
`run_with_host` returns `terminal.Host.close` when `!Host.is_tty()`. That is the
expected non-tty path; a tty session is the M6.5 exit check.

### (c) `pkg/tui` 0.0.30 — signatures verbatim

From the cached package (`~/.cache/blood/v1/pkgs/91828283…`, `blake3:91828283fe58f8bd39113e99139fde31fc95496202729cff73b7289c25ff2907`):

```
// harness.blood (namespace tui)
pub struct TestApp<Msg> { pub rt: Runtime<Msg>, pub now_ns: u64 }
pub fn TestApp.new<Msg>(cols: u16, rows: u16) -> TestApp<Msg>
pub fn TestApp.new_mono<Msg>(cols: u16, rows: u16) -> TestApp<Msg>
pub fn TestApp.resize<Msg>(mut a: TestApp<Msg>, cols: u16, rows: u16)
pub fn TestApp.tick<Msg>(mut a: TestApp<Msg>, dt_ns: u64)
pub fn TestApp.press<Msg>(mut a: TestApp<Msg>, code: u32, mods: u8) -> Option<u32>
pub fn TestApp.click<Msg>(mut a: TestApp<Msg>, col: u16, row: u16) -> Option<u32>
pub fn TestApp.feed_bytes<Msg>(mut a: TestApp<Msg>, bytes: [u8]) -> Vec<terminal.Event>
pub fn TestApp.row<Msg>(a: TestApp<Msg>, row: u64) -> str
pub fn TestApp.text<Msg>(a: TestApp<Msg>) -> str
pub fn TestApp.contains<Msg>(a: TestApp<Msg>, needle: str) -> bool
pub fn TestApp.ansi_len<Msg>(a: TestApp<Msg>) -> u64
pub fn TestApp.ansi_str<Msg>(a: TestApp<Msg>) -> str
pub fn TestApp.draw<Msg>(mut a: TestApp<Msg>, f: (mut View<Msg>) -> ()) -> u64
pub fn golden_diff(want: str, got: str) -> Option<str>
pub fn lint_layout(d: tui.engine.Decl, l: tui.engine.Laid) -> Vec<LayoutIssue>
pub fn audit_frame(d: tui.engine.Decl, l: tui.engine.Laid, g: terminal.Grid) -> Vec<AuditIssue>
pub fn audit_focus<Msg>(rt: Runtime<Msg>) -> Vec<AuditIssue>

// runtime.blood (namespace tui)
pub enum Action { None, Redraw, Quit }
pub struct RunConfig { pub alt_screen: bool = true, pub inline_rows: u16 = 0u16, pub mouse: bool = true, pub kitty: bool = true, pub probes: bool = true, pub tick_ms: u64 = 0u64, pub title: str = "", pub init_cap: u64 = 256u64 }
pub fn Runtime.new<Msg>(cols: u16, rows: u16, mode: ui.tokens.Theme, caps: terminal.Caps, config: RunConfig) -> Runtime<Msg>
pub fn Runtime.capture_row<Msg>(rt: Runtime<Msg>, row: u64) -> str
pub fn Runtime.capture_text<Msg>(rt: Runtime<Msg>) -> str
pub fn Runtime.msg_at<Msg: std.Clone>(rt: Runtime<Msg>, ix: u32) -> Option<Msg>

// engine/settle.blood (namespace tui)
pub fn Runtime.render<Msg>(mut rt: Runtime<Msg>, now_ns: u64, draw: |mut View<Msg>| -> ()) -> u64
pub fn Runtime.route_event<Msg>(mut rt: Runtime<Msg>, ev: terminal.Event) -> Option<u32>
pub fn run<S: std.Storable, Msg: std.Portable + std.Clone + std.Storable>(
    mut rt: Runtime<Msg>,
    mut state: S,
    config: RunConfig,
    wch: terminal.WakeChannel,
    rx_ch: std.sync.Channel<Msg>,
    draw: |mut S, mut View<Msg>| -> (),
    on: |mut S, move Msg| -> Action,
    on_event: |mut S, terminal.Event, [u8]| -> Action,
) -> i32 needs { terminal.HostSys, terminal.TermWakeCtlSys, std.os.Libc, std.os.ExitCleanup, std.sys.Env }

// pkg/terminal
pub extern service HostSys { ... }            // host.blood:71
pub extern service TermWakeCtlSys { ... }     // wake.blood:64
pub shareable extern service TermWakeSys { ... } // wake.blood:53
pub fn WakeChannel.open() -> WakeChannel needs { TermWakeCtlSys, std.os.Libc }
pub fn WakeChannel.waker(ch: WakeChannel) -> Waker
pub fn WakeChannel.close(move ch: WakeChannel) needs { TermWakeCtlSys, std.os.Libc }
pub fn caps_from_env() -> Caps needs { std.sys.Env }
pub fn has_term_hazard(s: str) -> bool
pub fn sanitize(s: str) -> str

// kit (namespace tui.kit)
pub fn panel<Msg>(mut v: tui.View<Msg>, key: str, title: str, layout: tui.Box = tui.Box {}, body: (mut tui.View<Msg>) -> ())
pub fn status_bar<Msg>(mut v: tui.View<Msg>, key: str, left: str, right: str)
pub fn tabs<Msg>(mut v: tui.View<Msg>, key: str, items: Vec<TabItem>, active: u64)
pub fn modal<Msg>(mut v: tui.View<Msg>, key: str, title: str, options: tui.Overlay = tui.Overlay {}, body: (mut tui.View<Msg>) -> ())
pub fn toast<Msg>(mut v: tui.View<Msg>, key: str, kind: ToastKind, msg: str)
pub fn text_input<Msg>(mut v: View<Msg>, key: str, mut state: TextInputState, placeholder: str, options: TextInputOptions = TextInputOptions {})
```

Notes that shaped the contract:

- `TestApp.draw` returns the number of painted nodes; `TestApp.press`/`click`
  return `Option<u32>` = index into `a.rt.view.msgs` (the routed widget message).
  There is no `TestApp` hook to inject a *non-widget* `Msg`: tests call
  `fiveed.app.on_msg(mut state, msg)` directly, which is the same function
  `tui.run` calls.
- `TestApp` has no terminal; `tui.run` opens its host through `terminal.HostSys`.
  So headless tests never touch `HostSys`.
- `kit.panel` (via `emit_title`) and `kit.status_bar` render with `v.text`, **not**
  `v.text_untrusted`: kit builders trust their strings. Sanitization is therefore
  the app's job at the boundary (see §6).
- `kit.panel`'s layout is a positional `tui.Box` (4th arg) before the body
  closure; `kit.modal` takes `tui.Overlay` as its 4th arg and accepts labeled
  tail fields (`width:`, `height:`, `border:`, `padding:`).

### (d) Does a headless test drive `draw` + `on` and compare golden frames?

Yes. `blood/pkg/fiveed.app/tests/app_test.blood` builds `State` from
`Config.parse("")`, renders 40x8 through `tui.TestApp.new<Msg>(40, 8)`, and
compares `app.text()` with a frozen frame through `tui.golden_diff`:
`ok listed=0 picked=4 executed=4 passed=4 failed=0 skipped=0 refused=0`.

```
 *scratch*
 ──────────────────────────────────────




 5ed                         Ln 1 Col 1
```

(that is `GOLDEN_EMPTY` in `app_test.blood`: 8 rows — panel title, border,
four body rows, the empty message line, the status bar; `capture_text` trims
trailing blanks per row, so a 40-column frame yields 39-cell rows).

The fallback (`Runtime.render` into a grid + `Runtime.capture_text`) is not
needed and is not used.

Test-harness facts worth keeping:

- `blood check` typechecks package code, not test bodies; a bad test body only
  fails under `blood test` (`refused`). Always run both.
- Tests may use `?` (test fn returns a Result implicitly) and `provide { std.sys.Host } { ... }`
  when they need `std.sys.Stdio.eprintln` (the golden test prints the frame it
  got on mismatch). `Stdio` itself is a service, not a provider.
- `std.sys.Stdio` has `eprintln`/`write_out`, not `println`.

## 3. Module map (one Blood file per concern)

`blood/pkg/fiveed.app/`:

| File | Namespace | Concern | State? |
| --- | --- | --- | --- |
| `state.blood` | `fiveed.app.state` | `Panel`, `Focus`, `EditStyle`, `EditMode`, `Msg`, `JobKind`, `JobSlot`, `State`, `State.new`, `default_state`, `note`, `allocate`, `safe_text` | yes |
| `keys.blood` | `fiveed.app.keys` | `map_for`, `key_name`, `route`, `apply`, `on_key` | no |
| `draw.blood` | `fiveed.app.draw` | `draw` (top frame), `status_left`, `status_right` | no |
| `editor.blood` | `fiveed.app.editor` | `EditorPane` (document + view + scroll), `title`, `dirty`, `cursor_row/col`, `visible_rows`, `cursor_position`, `draw_pane` | pane |
| `listers.blood` | `fiveed.app.listers` | `ListerKind`, `ListerItem`, `ListerState`, `set_items`, `close`, `move_by`, `target`, `title`, `draw` | yes |
| `git_panel.blood` | `fiveed.app.git_panel` | `GitBox`, `BOXES`, `GitPanelState`, `new`, `close`, `needs_refresh`, `draw`, `handle_key` | yes |
| `build_panel.blood` | `fiveed.app.build_panel` | `BuildStatus`, `BuildPanelState`, `new`, `clear`, `push_line`, `draw`, `handle_key` | yes |
| `agent_panel.blood` | `fiveed.app.agent_panel` | `AgentStatus`, `MAX_AGENT_PANES`, `AgentPane`, `AgentPanelState`, `configure`, `open_pane`, `close`, `visible`, `draw`, `handle_key` | yes |
| `prompt.blood` | `fiveed.app.prompt` | `PromptKind`, `PromptChoice`, `Toast`, `PromptState`, `ask`, `close`, `text`, `second_text`, `draw` | yes |
| `app.blood` | `fiveed.app` | `draw_frame`, `on_msg`, `on_event`, `run` (the `tui.run` wiring) | no |
| `main.blood` | `fiveed.app` | `pub fn main() -> u8` | no |
| `session.blood` *(M6.4)* | `fiveed.app.session` | run-loop-owned live handles: `fiveed.agentterm.Terminal` per pane, job channels, `terminal.WakeChannel.waker` | no |
| `jobs.blood` *(M6.5)* | `fiveed.app.jobs` | background job slots: git reads/writes, build, search, syntax, disk check | no |
| `tests/app_test.blood` | `fiveed.app` | M6.0 contract smoke tests | — |

Rule: `State` is owned, `Storable` data only — no linear handles. Live
`Terminal`s, `Job`s and channels live in the run-loop `session` keyed by id, so
`tui.TestApp` can build and render `State` headless.

## 4. `Msg` and `State`

```blood
@derive(Copy, Eq, Show)
pub enum Msg {
    Noop, Quit,
    EditorFocus(u64),          // panels[i]
    ListerPick(u64), ListerDismiss,
    PromptSubmit, PromptCancel,
    GitSelect(u64), GitRefresh, BuildRefresh,
    AgentFocus(u64), AgentRestart, ToastDismiss,
    JobReady(u64),             // slot id: drain that job's result channel
    DiskChanged(u64),          // document id
}
```

`Msg` is one `@derive(Copy)` enum: every payload is a small id, and bulk data
(git snapshot, build lines, terminal cells) is drained from the job's channel
when `JobReady(slot)` arrives, or read from the session by pane id. That keeps
`Msg: std.Portable + std.Clone + std.Storable` and lets widget closures send
messages without moving strings.

```blood
pub struct State {
    root: str, config: Config, bindings: Bindings,
    edit_style: EditStyle, edit_mode: EditMode, space_pending: bool,
    panels: Vec<EditorPane>, active: u64, focus: Focus,
    overlay: Option<Panel>,
    message: str, toast: Option<Toast>,
    listers: ListerState, git: GitPanelState, build: BuildPanelState,
    agents: AgentPanelState, prompt: PromptState,
    jobs: Vec<JobSlot>, quit: bool, next_id: u64,
}
```

Invariants: `panels.len() >= 1`; `active` is clamped through
`State.active_index`; `overlay` is `Some(Git|Build|Agent)` only while that
panel is open; `message` and every `str` that came from outside (path, git
output, build output, agent name, prompt title) is already sanitized by
`State.note` / `safe_text`.

## 5. Key routing

```
terminal.Event ──(widget consumed: tui routes it)──► Msg ──► on_msg ──► tui.Action
       │
       └─(no widget message)─► on_event(s, ev, bytes)
                                   │ focus
                                   ├─ Git    → git_panel.handle_key
                                   ├─ Build  → build_panel.handle_key
                                   ├─ Agent  → agent_panel.handle_key (forwards bytes to pty)
                                   └─ else   → keys.on_key
                                                 key_name(ev) -> Option<(key, mods)>
                                                 route(s, key, mods) = Bindings.resolve(s.bindings, map_for(s), key, mods)
                                                 apply(mut s, cmd) -> tui.Action
```

- `map_for` picks `keys_agent` / `keys_git` / `keys_code` (code buffer) /
  `keys_file` (chains to `keys_global` per `docs/bindings.md`).
- Modifier bits are `fiveed.config.bindings.{CONTROL=1, ALT=2, SHIFT=4, SUPER=8}`.
  `bind_by_physical_key` and `lalt_lctrl_is_altgr` are read from `s.config` in
  `key_name` (M6.1).
- `apply` is the single `Command -> action` table. M6.0 implements `.Exit5ed`
  (`quit = true`, `.Quit`); M6.1 fills every arm of `fiveed.config.commands.COMMANDS`
  (commands with no M6 behaviour return `.None` and are listed in §11).
- Ctrl-C quits only when `on_event` returns `.None` (tui's own rule).

## 6. Draw structure

```
draw(mut s, mut v)
└─ v.col(width: .Fill, height: .Fill)
   ├─ v.box(width: .Fill, height: .Fill)          // work area
   │  ├─ overlay None|Editor → editor.draw_pane   // tui.kit.panel("editor", title, Box{Fill,Fill})
   │  ├─ overlay Git         → git_panel.draw     // tui.kit.panel("git-panel", ...)  [M6.3: 5 boxes + preview]
   │  ├─ overlay Build       → build_panel.draw   // tui.kit.panel("build-panel", ...) [M6.3: output + diagnostics]
   │  └─ overlay Agent       → agent_panel.draw   // tui.kit.panel("agent-panel", ...) [M6.4: vt rows + input line]
   ├─ v.text_untrusted(s.message, .{ dim: true }) // message line (one row, always present)
   └─ tui.kit.status_bar(mut v, "status", status_left(s), status_right(s))
if s.listers.open: listers.draw   → tui.kit.modal("lister") { tui.text_input(query); VList rows }   [M6.3]
prompt.draw                       → tui.kit.toast("toast", ...) and tui.kit.modal("prompt") { tui.text_input } [M6.4]
```

- **Top-level draw takes `mut s: State`.** `tui.text_input` needs
  `mut TextInputState` (it syncs the scroll offsets into the state), and
  `tui.run`'s draw callback is `|mut S, mut View<Msg>|`, so the mutability is
  legitimate. Draw is still idempotent for a given state.
- **Listers** use `tui.VList` for row heights (`s.listers.rows`) and
  `tui.VList.visible_range(viewport_h, overscan)` to mount only visible rows;
  the filter input is `tui.text_input`. `ListerItem.target` is what
  `Msg.ListerPick` carries.
- **Git panel** (M6.3): five boxes on the left as `tui.kit.tabs` (active box from
  `GitBox.index`) over `VList`s; right side a `VList` of diff/log lines from
  `fiveed.git.model.Preview`; bottom-right command log. Titles and rows go
  through `safe_text`.
- **Build panel** (M6.3): `VList` of output lines with follow-tail
  (`VList.set_follow_tail`), diagnostics from
  `fiveed.project.diagnostics.Diagnostic.parse` drive the jump commands.
- **Sanitization rule (hard):** every string that came from outside — file
  paths, buffer names, git refs/messages, build output, agent names and agent
  output, prompt input, config/project error text — passes
  `state.safe_text` (`terminal.sanitize` when `terminal.has_term_hazard`, else
  clone) before it reaches a kit builder, because `kit.panel`/`kit.status_bar`
  call `v.text`. Raw frame text from the message line uses `v.text_untrusted`
  as a second line of defence. Test: `app_test.blood` plus a hazard-string
  golden in M6.2.

## 7. Agent panes

- `AgentPanelState` holds only owned data: `panes: Vec<AgentPane>` (name,
  program, rows, cols, status, follow, scroll, lines) and `configured:
  Vec<fiveed.agentterm.Agent>` from `Agent.configured(config)`.
- The live `fiveed.agentterm.Terminal` (linear: pty + vt emulator) lives in the
  run-loop `session` (M6.4), keyed by pane index. `Terminal` is created on the
  pane's first draw so the program gets the pane's real size
  (`Agent.spawn(a, base, rows, cols)` needs `pty.PtySys, std.sys.Fs`).
- Reading: `session` polls `Terminal.extra_fd()` through
  `terminal.WakeChannel.wait_host(wake, mut host, extra_fd, ns)`; on readable,
  `Terminal.poll_read(t, deadline)` feeds the vt and the session copies the
  visible rows into `AgentPane.lines` (sanitized) — `Msg` stays `Copy`.
- Input: `keys_agent` chords that 5ed owns go through `keys.route`; everything
  else is `Terminal.input`/`paste`/`mouse` bytes. `Control+,` leaves the pane.
- `agent_close` / `kill_buffer` / quit: send hangup, then `Terminal.stop(move t)`
  and the `pkg/pty` close is **offloaded to a worker** (`std.tasks.fork`) so a
  program that ignores hangup cannot stall the UI loop; the terminal is reaped
  on the worker and the pane reports `Exited(code)`.
- Host terminal: only `main` holds `terminal.HostSys` (via `provide`); panes
  never touch the host directly.

## 8. Background jobs

`fiveed.app.jobs` (M6.5) owns a slot table `Vec<JobSlot>` in `State` and a
session-side channel per slot. Pattern (from `pkg/tui` README): take
`let waker = wake.waker()` before `tui.run`; a worker sends
`Msg.JobReady(slot)` to `inbox` and calls `waker.wake()`; `on_msg` drains the
slot's result channel and applies it.

| Job | Runs | Result applied by |
| --- | --- | --- |
| `GitRefresh` | `fiveed.git` `Snapshot` read (`Task.poll` in the loop; writes via `fiveed.git.ops.OpAction.run`) | `git_panel` state |
| `Build` | `fiveed.project.jobs.Job` (`Build.discover`/`shell`/`spawn`, `Job.poll`) | `build_panel.push_line`, status, exit code |
| `Search` | buffer search over `State.panels` | lister items (`*search*`) |
| `Syntax` | `fiveed.syntax.Worker.spawn/submit/spare` | `EditorPane` highlight snapshot / `Index` |
| `DiskCheck` | 4 Hz `stat` of open documents (`Document.needs_reload`/`apply_read`) | reload or `"Modified externally, and has unsaved changes"` |

`JobSlot { id, kind, label, running }` is what `status_left` counts
(`(N jobs)`).

## 9. Public contract (frozen for M6.1–M6.5)

Namespaces and signatures are frozen as written in the files; the complete list
is the `pub` surface of each module (see §3 table). The load-bearing ones:

```blood
// fiveed.app.state
pub fn State.new(config: fiveed.config.parse.Config) -> State
pub fn State.default_state() -> State fails { fiveed.config.parse.ConfigError }
pub fn State.active_panel(s: State) -> Panel
pub fn State.active_index(s: State) -> u64
pub fn State.note(mut s: State, text: str)
pub fn State.allocate(mut s: State) -> u64
pub fn safe_text(s: str) -> str

// fiveed.app.keys
pub fn map_for(s: fiveed.app.state.State) -> str
pub fn key_name(ev: terminal.Event) -> Option<(str, u8)>
pub fn route(s: fiveed.app.state.State, key: str, mods: u8) -> Option<fiveed.config.commands.Command>
pub fn apply(mut s: fiveed.app.state.State, cmd: fiveed.config.commands.Command) -> tui.Action
pub fn on_key(mut s: fiveed.app.state.State, ev: terminal.Event) -> tui.Action

// fiveed.app.draw
pub fn draw(mut s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)
pub fn status_left(s: fiveed.app.state.State) -> str
pub fn status_right(s: fiveed.app.state.State) -> str

// fiveed.app.editor
pub struct EditorPane { pub id: u64, pub doc: fiveed.core.file.Document, pub view: fiveed.core.buffer.View, pub top: u64, pub left: u64 }
pub fn EditorPane.new(id: u64) -> EditorPane
pub fn EditorPane.title(p: EditorPane) -> str
pub fn EditorPane.dirty(p: EditorPane) -> bool
pub fn EditorPane.cursor_row(p: EditorPane) -> u64
pub fn EditorPane.cursor_col(p: EditorPane) -> u64
pub fn EditorPane.visible_rows(p: EditorPane, height: u64) -> (u64, u64)
pub fn cursor_position(s: fiveed.app.state.State) -> (u64, u64)
pub fn draw_pane(s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)

// fiveed.app.listers
pub fn ListerState.new() -> ListerState
pub fn ListerState.set_items(mut s: ListerState, kind: ListerKind, move items: Vec<ListerItem>)
pub fn ListerState.close(mut s: ListerState)
pub fn ListerState.move_by(mut s: ListerState, delta: i64)
pub fn ListerState.target(s: ListerState) -> Option<u64>
pub fn ListerState.title(s: ListerState) -> str
pub fn draw(mut s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)

// fiveed.app.git_panel
pub fn GitBox.index(b: GitBox) -> u64
pub const BOXES: [GitBox; 5]
pub fn GitPanelState.new() -> GitPanelState
pub fn GitPanelState.close(mut s: GitPanelState)
pub fn GitPanelState.needs_refresh(s: GitPanelState) -> bool
pub fn draw(s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)
pub fn handle_key(mut s: fiveed.app.state.State, ev: terminal.Event) -> tui.Action

// fiveed.app.build_panel
pub fn BuildPanelState.new() -> BuildPanelState
pub fn BuildPanelState.clear(mut s: BuildPanelState)
pub fn BuildPanelState.push_line(mut s: BuildPanelState, line: str)
pub fn draw(s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)
pub fn handle_key(mut s: fiveed.app.state.State, ev: terminal.Event) -> tui.Action

// fiveed.app.agent_panel
pub const MAX_AGENT_PANES: u64 = 8u64
pub fn AgentPanelState.new() -> AgentPanelState
pub fn AgentPanelState.configure(mut s: AgentPanelState, move agents: Vec<fiveed.agentterm.Agent>)
pub fn AgentPanelState.open_pane(mut s: AgentPanelState, name: str) -> Option<u64>
pub fn AgentPanelState.close(mut s: AgentPanelState)
pub fn AgentPanelState.visible(s: AgentPanelState) -> Option<u64>
pub fn draw(s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)
pub fn handle_key(mut s: fiveed.app.state.State, ev: terminal.Event) -> tui.Action

// fiveed.app.prompt
pub fn PromptState.new() -> PromptState
pub fn PromptState.ask(mut s: PromptState, kind: PromptKind, title: str, initial: str)
pub fn PromptState.close(mut s: PromptState)
pub fn PromptState.text(s: PromptState) -> str
pub fn PromptState.second_text(s: PromptState) -> str
pub fn draw(mut s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)

// fiveed.app
pub fn draw_frame(mut s: fiveed.app.state.State, mut v: tui.View<fiveed.app.state.Msg>)
pub fn on_msg(mut s: fiveed.app.state.State, msg: fiveed.app.state.Msg) -> tui.Action
pub fn on_event(mut s: fiveed.app.state.State, ev: terminal.Event, bytes: [u8]) -> tui.Action
pub fn run(mut rt: tui.Runtime<fiveed.app.state.Msg>, mut state: fiveed.app.state.State, config: tui.RunConfig, wake: terminal.WakeChannel, inbox: std.sync.Channel<fiveed.app.state.Msg>) -> i32 needs { terminal.HostSys, terminal.TermWakeCtlSys, std.os.Libc, std.os.ExitCleanup, std.sys.Env }
pub fn main() -> u8
```

Changing a frozen signature is a wave-breaking change; add new functions
instead.

## 10. Waves (disjoint files)

| Wave | Owns (only these files) | Work | Exit test |
| --- | --- | --- | --- |
| M6.1 | `state.blood`, `keys.blood`, `tests/keys_test.blood` | `key_name` (all key codes, mods, `bind_by_physical_key`), `map_for` by focus + `treat_as_code`, `apply` for every `COMMANDS` entry (explicit no-op table for deferred commands), buffer/panel commands on `State` (`split`, `close_panel`, `quick_swap_buffer`, save/open/new) | `keys_test`: every command in `COMMANDS` has an `apply` arm; default bindings from `ship_files/bindings.5ed` resolve to the documented commands; `State` commands keep the invariants |
| M6.2 | `editor.blood`, `draw.blood`, `tests/editor_test.blood`, `tests/golden/*.txt` | visible rows from `Buffer`, cursor and mark drawing, line-number margin, `enable_output_wrapping`, `use_error_highlight`/`use_jump_highlight`, `highlight_line_at_cursor`, notepad mode cursor, two-pane split, horizontal scroll | golden frames: empty, file with cursor+mark, two panes, notepad, wrapped output, hazard string |
| M6.3 | `listers.blood`, `git_panel.blood`, `build_panel.blood`, `tests/listers_test.blood`, `tests/git_panel_test.blood`, `tests/build_panel_test.blood` | command/buffer/locations/project-command lister with fuzzy filter (`pkg/fuzzy` via tui) and `VList`; git panel five boxes + preview + command log + `handle_key` (`docs/git.md` keys); build output + diagnostics + jump commands | lister frames, git panel frames from a fixture repo (`git init` in a temp dir), build panel frame with a parsed diagnostic, `Alt+N`/`Alt+M`/`Return` jumps |
| M6.4 | `agent_panel.blood`, `prompt.blood`, `session.blood` (new), `tests/agent_panel_test.blood`, `tests/prompt_test.blood` | prompt kinds, toast, confirm modal, `session` holding `Terminal`s + channels, spawn on first draw, poll/feed, key/mouse forwarding, scrollback, exit line + `Enter` restart, pty close on worker | prompt/toast frames; agent pane frame from a scripted vt screen (no pty needed); one pty round-trip test gated on a tty |
| M6.5 | `app.blood`, `main.blood`, `jobs.blood` (new), `tests/parity_test.blood` | `tui.run` wiring end to end, job slots + waker, config/project/bindings load into `State` with errors to `*messages*`, CLI args (files, `--help`, `--version`), tick for disk check, parity checklist checked off | `blood build fiveed.app.main` runs in a pty (smoke script) and the parity checklist has no unchecked M6 row |

Cross-wave calls are by the frozen signatures in §9 only. `draw.blood` (M6.2)
already calls `listers.draw`, `prompt.draw`, `git_panel.draw`, `build_panel.draw`,
`agent_panel.draw`; those files are owned by M6.3/M6.4 and must keep their
signatures.

## 11. Feature parity checklist (docs/*.md → module → proof)

| Doc | Feature | Module | Proof |
| --- | --- | --- | --- |
| using | command lister, project command lister | `listers.blood`, `keys.blood` | M6.3 lister frames; `keys_test` |
| using | cursor and mark, moving | `editor.blood`, `keys.blood` | M6.2 goldens |
| using | panels and buffers (split, switch, swap, close, save/reload) | `state.blood`, `editor.blood`, `keys.blood`, `app.blood` | M6.1 `keys_test`, M6.2 two-pane golden; `save`/`save_all_dirty_buffers` queue the pane and `flush_file_ops` writes it with `Document.save`/`save_new` (`keys_test`, `input_test`) |
| using | search and replace (incremental, replace step) | `editor.blood`, `prompt.blood`, `listers.blood` | M6.2/M6.3/M6.4 |
| using | build panel and jumps | `build_panel.blood`, `jumps.blood`, `jobs.blood` | M6.3 build frame; M6.5 job; catch-up: build-panel jumps record the jump stack (`jumps_test`) |
| using | undo / redo | `fiveed.core` (done), `keys.blood` | core tests + M6.1 |
| using | keyboard macros (`*keyboard*`) | `keys.blood`, `state.blood` | catch-up: `keys_test` record/replay round-trip (`Control+U` record, `Control+Shift+U` stop, `Alt+U` replay) |
| using | running other programs (`execute_any_cli`) | `build_panel.blood`, `jobs.blood`, `prompt.blood` | M6.5 (output buffer + jumps); catch-up: two-field prompt, `execute_previous_cli` repeat, `prompt_test`/`build_panel_test` |
| using | snippets (`Control+J`) | `listers.blood`, `state.blood`, `keys.blood` | catch-up: snippet lister, config `snippets` override, brace-aware expansion (`listers_test`, `keys_test`) |
| buffers-and-jumps | special buffers `*scratch*` `*messages*` `*compilation*` `*search*` `*decls*` `*dump*` | `state.blood` (`note`), `build_panel.blood`, `listers.blood` | M6.0 golden shows `*scratch*`; M6.3/M6.5 |
| buffers-and-jumps | jump forms, sub-jumps, jump list, sticky jumps | `fiveed.project.diagnostics`, `fiveed.core` anchors, `build_panel.blood`, `jumps.blood` | M6.3 jump tests; catch-up: jump list forms/sub-jumps/sticky walk, jump stack and `jump_to_last_point` (`jumps_test`) |
| buffers-and-jumps | jump keys (`Alt+N`, `Alt+Shift+N`, `Alt+Shift+M`, `Alt+.`, `Alt+,`, `Control+Shift+.`, `Return`, `Shift+Return`, `Control+P`) | `keys.blood`, `jumps.blood` | M6.1 dispatch; catch-up: `goto_*_jump*`, `jump_to_last_point`, `goto_jump_at_cursor[_same_panel]`, `if_read_only_goto_position[_same_panel]`, `view_jump_list_with_lister` (`jumps_test`) |
| code-index | symbol index, jump to definition | `fiveed.syntax.Index`, `jobs.blood` (Syntax), `jumps.blood`, `listers.blood` | M6.5; catch-up: `State.indexes` from `JobOutcome.Syntax` (`ensure_indexes`), `jump_to_definition[_at_cursor]`, function listers (`jumps_test`); index tests already in `fiveed.syntax` |
| scopes | scope select/place/delete, `close_all_code`, `open_all_code[_recursive]` | `scopes.blood`, `jumps.blood`, `keys.blood`, `jobs.blood` | catch-up: brace-pair scans over `fiveed.syntax.lex`, selection, brace/line deletion, `place_in_scope`, clean/dirty close, open-all scan (`jumps_test`) |
| git | open/close, five boxes, preview, keys, filter, graph; write ops: stage/unstage file/hunk/line, stage-all, discard, ignore, commit/amend (message prompt), stash push/list/apply/pop/drop, branch new/checkout/rename/delete/merge, fetch/pull/push/push-new/force-push, remote delete/checkout, tag checkout/branch/delete, worktree add/remove, submodule update, `x` box menu, confirm prompts, command log, filter refusals | `git_panel.blood`, `jobs.blood`, `prompt.blood`, `fiveed.git` | M6.3 fixture-repo frames and key tests; M6.5 `git_panel_test` fixture repos: files stage/unstage/all/discard/ignore, commit/amend/failed commit keeps prompt, stash push/apply/pop/drop, branches new/switch/rename/delete + clean merge, conflicting merge stop + `IN PROGRESS: merge` + `m c/a`, tags, local bare remote fetch/pull/push/push-new/remotes fetch/delete/checkout + rejected push force-with-lease, unmerged branch force delete, `x` menu, hunk/line stage and staged-side unstage, stage-all filter refusal, command log |
| git | not yet ported: commit files drill (`Enter` in Commits), switching into worktrees/submodules (currently log-only), `L` command-log toggle | `git_panel.blood`, `jobs.blood` | missing in `fiveed.app`; `docs/git.md` describes the reference behaviour |
| git | history rewrites (rebase, reword, drop, squash, fixup, edit, move, cherry-pick, revert, reset, in-progress continue/abort/skip, reflog undo) | `git_panel.blood`, `jobs.blood`, `fiveed.git.history` | M6.5 `git_panel_test` fixture repos: reword/drop/squash/fixup/edit/move, merge refusal, conflict stop + `m` `a`, cherry-pick single + marked range, revert, reset soft/mixed/hard, `z` undo/redo, filter refusals, `IN PROGRESS` status box; `keys_test` dispatch |
| projects | project load, commands, F-keys, `project_command_lister`, build without project, `project_reprint`, `project_go_to_root_directory`, `go_to_user_directory`, `open_file_in_quotes`, `open_matching_file_cpp`, default handlers | `fiveed.project` (done), `build_panel.blood`, `keys.blood`, `jobs.blood`, `jumps.blood` | M6.3/M6.5; catch-up: `project_reprint` job rewrites the project file via `Project.reprint`, refusals to `*messages*` (`parity_test`); `load_project` job + untrusted refusal, F-key approval prompt + real command run, command lister, root/user directory, quoted and matching-file opens, `default_*` handlers (`jumps_test`) |
| agents | agent open/close, keys_agent, key forwarding, scrollback, mouse forwarding, exit + restart, 8-pane cap | `agent_panel.blood`, `session.blood`, `keys.blood` | M6.4 |
| agents | follow mode animation, agent colours/dots in the status bar, touched-file watcher (`agent_open_touched_files`), 4 Hz reload | `session.blood`, `agent_panel.blood`, `editor.blood`, `draw.blood`, `jobs.blood`, `app.blood` | reload check in M6.5; catch-up: `follow_test` (watcher filters/caps/open-once, replay timing/caps/line-by-line/strike/fade, agent dots/working/idle, pty selection click/double/triple/drag/copy, follow and selection goldens) and `wire_test` (Session wired into `run`: spawn, ticks, watcher poll, key/mouse/copy/paste routing, follow toggle, disk-reload replay) |
| bindings | `bindings.5ed` format, key names, always-bound keys, later duplicate wins, errors to `*messages*`; Command/Insert modes (`Return` enters insert, `Escape` returns to command), `keys_space` map and the Space leader hint | `fiveed.config.bindings` (done), `keys.blood`, `state.blood`, `draw.blood` | M6.1 `keys_test`; `bindings_test` loads `keys_space` with modifiers; `input_test` covers modes, leader run/cancel and the hint; `editor_test` checks `[command]`/`[insert]` and the bar cursor |
| keys | every default binding in `keys_global`/`keys_file`/`keys_code`/`keys_space` resolves; Command mode gates printable input and `Space` opens the leader | `keys.blood` + `ship_files/bindings.5ed` | M6.1 test walks `Bindings`; `keys_test` `map_for`/`route` for `keys_space`; `input_test` mode and leader tests; `check-docs` keeps `docs/keys.md` fresh |
| commands | every command reachable from the command lister; `keys_space` binds only existing commands | `keys.blood`, `listers.blood`, `app.blood` | M6.1 exhaustive `apply` arm test; M6.3 lister frame; every bound command is live (audit below); `write_text_input`/`write_text_and_auto_indent` are dispatched through `on_key_matched`/`type_text` (`input_test`); leader commands run via `keys_space` (`input_test`) |
| config | `mode`, `mapping`, `bind_by_physical_key`, `lalt_lctrl_is_altgr`, `show_line_number_margins`, `enable_output_wrapping`, `use_error_highlight`, `use_jump_highlight`, `use_scope_highlight`, `highlight_line_at_cursor`, `git_panel_commit_count/graph/width_percent`, `agents`, `treat_as_code`, `reload_changed_files` | `state.blood`, `editor.blood`, `git_panel.blood` | M6.2/M6.3 goldens with non-default config |
| config | theme/font keys (`cursor_roundness`, `mark_thickness`, `lister_roundness`, font face, `use_file_bars`, `hide_file_bar_in_ui`, `enable_virtual_whitespace`, `enable_undo_fade_out`, `use_paren_helper`, `use_comment_keywords`) | `state.blood` (`ThemeConfig`), `keys.blood` | catch-up: parsed/stored/clamped, toggle commands flip them (`keys_test`); font/AA/rounding/palette are documented terminal no-ops (TUI uses `ui.tokens.Theme.Dark`); virtual-whitespace rendering hook is exposed on `State.theme` |
| notepad-mode | `mode = "notepad-like"`, selection ranges, keys | `state.blood` (`EditStyle`), `editor.blood`, `keys.blood` | M6.2 golden + M6.1 |
| getting-started | build, checks, where files live | `main.blood`, `app.blood` | `blood build fiveed.app.main`; `blood check`; `blood test` |

### Remaining no-op `apply` arms (audit 2027-01-02, after the jumps catch-up)

`keys.blood` keeps exhaustive arms for every command in `commands.tsv`. The
editor catch-up implemented the code-aware editing, clipboard, EOL and
reload/reopen commands; the jumps catch-up (branch `feat/blood-cu-jumps`)
implemented the rest:

- **Scopes** (`scopes.blood`): `select_surrounding_scope[_maximal]`,
  `select_next_scope_absolute`, `select_next_scope_after_current`,
  `select_prev_scope_absolute`, `select_prev_top_most_scope`, `place_in_scope`,
  `delete_current_scope`, `close_all_code`, `open_all_code[_recursive]`
  (`jumps_test`). Scope pairs come from a `fiveed.syntax.lex` token scan;
  `open_all_code` scans the hot directory in the `OpenAll` job.
- **Jumps / code index** (`jumps.blood`): `goto_first_jump`, `goto_next_jump`,
  `goto_prev_jump`, `goto_next_jump_no_skips`, `goto_prev_jump_no_skips`,
  `goto_jump_at_cursor[_same_panel]`, `if_read_only_goto_position[_same_panel]`,
  `jump_to_last_point`, `jump_to_definition`, `jump_to_definition_at_cursor`,
  `view_jump_list_with_lister`, `list_all_functions_*` (jump list, jump stack,
  `State.indexes` fed by `JobOutcome.Syntax`, function lister; `jumps_test`).
  The build panel's own `Alt+N`/`Alt+Shift+N`/`Alt+Shift+M`/`Enter` jumps keep
  working and now record the jump stack (`jumps.record_follow`).
- **File / project** (`keys.blood`, `jobs.blood`, `jumps.blood`): `load_project`
  (`Project.load` in the `ProjectLoad` job, untrusted refusals to `*messages*`),
  `project_command_f1..f16` and `project_fkey_command` (approval prompt, then the
  `ProjectCommand` job runs the configured shell line), `project_command_lister`,
  `project_go_to_root_directory`, `go_to_user_directory` (`UserDir` job),
  `open_file_in_quotes`, `open_matching_file_cpp`, `allow_mouse`,
  `default_startup`, `default_file_externally_modified`, `default_try_exit`,
  `default_view_input_handler` (`jumps_test`).
- **Text input** (`keys.blood`, `app.blood`, `prompt.blood`): unbound printable
  keys reach the buffer and the prompt/lister inputs through `on_key_matched`
  (`typed_scalar` → `type_text` / `TextInputState.handle_key`), and
  `insert_text` advances the cursor past the inserted bytes.
  `write_text_input`/`write_text_and_auto_indent` keep explicit `apply` arms
  that do nothing because the reference rev `2a3bf89` gives them the default
  `CommandSpec`; the interactive dispatch is in `on_key_matched`.
  `load_state` layers `bindings.5ed` over `config.5ed` with `Config.appended`,
  so the shipped chords resolve; prompt and lister keys (`Enter`, `Tab`,
  arrows, `Escape`, `Backspace`) are handled in code per `docs/bindings.md`
  (`input_test`).
- **File work queued by `apply`**: `apply` has no capabilities, so `save`,
  `save_all_dirty_buffers`, `Save as`, `Rename file`, `Delete file` and
  `Make directory` push pane ids/paths onto `State.file_*`; the run loop calls
  `flush_file_ops` (which has `std.sys.Fs`) every frame and runs
  `Document.save`/`save_new`/`rename`/`delete`/`Fs.create_dir`.
- **Git panel reads**: `open_git_panel` and the panel's `Ctrl+R`/`R` queue
  `Msg.GitRefresh` on `State.pending`; `run_queued` submits the `Git` job, so
  the panel fills in instead of sitting at "reading the repository...".
- **Clipboard**: the history/paste commands use `State.clipboard`; there is no
  system clipboard service, so the OS clipboard is not written (parity gap
  noted in §13).

Notes on fidelity: `use_scope_highlight` is parsed and stored on `State.theme`
(the terminal draws the selection through `ATTR_REVERSE`; there is no separate
scope-highlight colour channel in `ui.tokens`); `default_file_externally_modified`
keeps the `fiveed.app` wording "Modified externally, and has unsaved changes"
(the docs say "and it has unsaved changes"); `project_go_to_root_directory`
sets the hot directory (`State.root`) and notes the path rather than opening
the file lister (the file lister lists the loaded project's files, not a
directory scan).

## 12. Decisions recorded for the parent

1. `tui`/`terminal`/`ui.tokens` are locked package deps, not workspace members;
   `workspace.blood` grants are untouched (no `Grant` for `tui`/`terminal`).
2. `fiveed.app` needs `ffi: Ffi {}` and `allow_ffi: true` on `tui`, `terminal`,
   `fiveed.git`, `fiveed.project`, `fiveed.agentterm`.
3. `blood build fiveed.app.main -o OUT` is the single-binary build; a non-tty run
   exits 1 by design (`tui.run`'s `Host.is_tty` check).
4. Headless tests use `tui.TestApp` + `tui.golden_diff` (not `Runtime.render`).
   Widget messages route through `TestApp.press/click`; app messages are sent by
   calling `on_msg` directly.
5. Top-level `draw` takes `mut State` (needed by `tui.text_input`).
6. `draw_frame`/`on_msg`/`on_event` are the three `tui.run` callbacks; they are
   public so tests and M6.5 can call them without a terminal.
7. `test_caps` of `fiveed.app` include `.Stdio` so the golden test can print the
   frame it got on mismatch (inside `provide { std.sys.Host }`).
8. `docs/plans/blood/upstream-gaps.md` and `port-plan.md` were **not** edited;
   gaps found are listed here for the parent to record.

## 13. New upstream gaps / friction (for `upstream-gaps.md`)

- `blood check` does not typecheck test bodies: a test using `std.sys.Stdio.eprintln`
  passed `blood check` and was only refused by `blood test`. Gate must run both.
- `std.sys.Stdio` is a service, not a provider; a test that wants to print must
  `provide { std.sys.Host }` (and add `.Stdio` to `test_caps`). `Stdio` has
  `eprintln`/`write_out`, no `println`.
- `kit.panel`/`kit.status_bar` draw with `v.text`, not `v.text_untrusted`;
  callers must sanitize titles/status strings themselves.
- `TestApp` has no way to inject a non-widget `Msg` (no `send(msg)`); tests call
  the app's own `on_msg`.
- `TestApp.press` returns an index into `rt.view.msgs` (`u32`), not the message.
- `blood pkg lock` adds transitive deps (`fuzzy`, `ui.doc`) to the lock file;
  `ui.tokens` needed a `ref: refs/tags/v0.0.30` line added by the lock update.
- Every build prints the Clang 23.1.5 loop-vectorization warning (toolchain
  warning, not a project issue).
- `tui.run` takes no extra-fd or per-turn deadline parameter (and its
  `run_with_host` is private), so the live agent `Session` cannot be woken by
  its pty fd or set the loop's poll deadline: the draw callback calls
  `run_step` (sync + nonblocking `poll(0)` + touched watcher) every 16 ms and
  `poll_deadline` (min of follow tick and touched deadline) is only a tested
  helper. Wiring the fd needs an upstream `tui.run` hook.
- There is no clipboard service for app code: `AgentCopyScreen` copies through
  `Session.copy_selection` into `State.clipboard` (falling back to the visible
  screen text) and `AgentPaste` pastes that back; the system clipboard is not
  written (the terminal package has OSC 52 output but no app-facing API).
