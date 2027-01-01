> **Historical record (point-in-time).** This scoping note was written before the TUI pivot removed `fiveed-ui`, `fiveed-app`, `fiveed-render` and `fiveed-platform`; references to those crates describe the former graphical editor. See [README](README.md) and [docs](docs/README.md) for the current tree.

# 5ed mobile companion — scoping and architecture note

Status: scoping only. No protocol, client or server is implemented. This note
records what the codebase can and cannot support on iOS and recommends a small
first product.

## Executive summary

5ed is a local, keyboard-driven Linux editor. It has no network, IPC, sync,
session serialization or server layer. Its value is desktop integration: local
files and projects, a Git panel that shells out to `git`, PTY panes running
shells/agents, project build commands, and a Wayland/EGL/OpenGL + FreeType UI.
The `fiveed-ui` `Editor` owns open-buffer state in memory and drives drawing
and commands on the event loop.

An iOS app therefore cannot be "5ed ported to iOS" at low cost. Platform,
rendering, terminal, project/build and Git-execution layers are Linux-only and
the UI is not separable from them. The smallest useful v1 is a **paired,
encrypted, read-only companion to a running desktop 5ed session**: view the
live project's files, open buffers and Git status/diff on the phone, with no
shell, agent, build or arbitrary Git execution from iOS. Guarded edit/save can
follow once pairing and conflict handling are proven.

## What 5ed actually is

- Workspace: nine crates under `crates/` (`Cargo.toml`), binary `5ed-rs`
  (`crates/fiveed-app/src/main.rs`). The C++ tree in `src/` is retired
  (`RUST_MIGRATION.md`); the Rust workspace is the editor from 2.0.
- `fiveed-ui` (~16k non-test lines; `HARDENING_PLAN.md`) is the application:
  `Editor` (`crates/fiveed-ui/src/editor.rs:70`) holds `Files`, panes, layout,
  queries, Git panel, agents, build jobs, recents, themes and clipboard as a
  retained state machine driven by commands (`fiveed-ui/src/commands.rs`).
- `fiveed-app` is a single-threaded winit Wayland event loop; it opens an EGL/
  OpenGL 3.3 context through `fiveed-platform`, creates `Renderer`, loads
  config/bindings/themes and ticks `Editor`.
- Platform is Wayland + glutin/EGL + glow only (`crates/fiveed-platform/src/
  lib.rs`). Rendering uses GLSL `#version 330 core` shaders (`ship_files/
  shaders/*.frag`, `fiveed-render/src/lib.rs`) and FreeType glyph atlases.
- Terminals/agents are Linux ptys and child processes (`fiveed-terminal/src/
  lib.rs:89`, `OpenptFlags`, `flatpak-spawn`) with `inotify` directory watching
  (`fiveed-terminal/src/watch.rs`).
- Git is a subprocess runner around `git` (`fiveed-git/src/process.rs:120`,
  `--literal-pathspecs`, Flatpak host wrapping) plus parsers for refs, status,
  diffs, history and stashes. No libgit2 dependency.
- Projects: `project.5ed` is found upward, ownership/trust checked
  (`fiveed-project/src/lib.rs:28`), version 2 required; commands are shell
  strings run by `/bin/sh` or `flatpak-spawn` (`fiveed-project/src/jobs.rs`)
  and first use needs desktop approval (`fiveed-ui/src/build.rs:234`).
- **No network/sync/server layer exists.** Searching for sockets/TCP/HTTP/SSH/
  remote finds only `git` remote arguments and a `UnixStream` wake pipe for
  cancelling Git subprocesses (`fiveed-git/src/process.rs:225`). No TLS/HTTP
  crate is in `Cargo.toml`/`Cargo.lock`.

## Product options

| Option | What it is | Fit to codebase | Main problem |
| --- | --- | --- | --- |
| Read-only companion of synced files | Files copied/synced to iOS | Weak: needs sync 5ed lacks; little reuse | Sync conflicts, storage, no live context |
| Standalone mobile editor | Rewrite an editor in SwiftUI/Rust | Poor: UI, renderer, platform, terminal, git, builds all replaced | Rebuilds a different, weaker editor |
| Remote control of desktop 5ed | Phone talks to authenticated desktop endpoint | Best: desktop keeps files, Git, terminals, builds, approvals | Must add protocol, pairing, encryption, snapshot, conflict checks |
| Bidirectional sync/collab | CRDT/sync engine | Poor: documents are byte buffers/files, no persisted op log | Large subsystem with no foundation |

**Recommendation: remote session to the running desktop 5ed**, starting
read-only. It is the only option that turns existing local capabilities into a
mobile benefit without reimplementing them. The phone is a thin client; the
desktop stays the trust boundary and only place code executes.

## Recommended v1 (smallest useful)

A **live read-only project viewer**:

1. User enables remote access in desktop `config.5ed` (off by default), pairs
   once (QR or one-time code), and picks allowed projects/sessions.
2. Desktop 5ed serves: project name/root display path, file tree, text files
   from allowed roots, live open buffers (name, dirty flag, active context) and
   read-only Git status/diff/history.
3. iOS shows files/diffs, refreshes on foreground connections, and remembers
   the paired desktop. No shell, agents, builds, terminal output, staging/
   commit/push or arbitrary commands in v1.
4. Desktop shows connected device, scope and a revoke action.

Why no editing in v1: 5ed's save path is deliberately protective (atomic
temp+rename, metadata preservation, conflict stamps; `fiveed-core/src/file.rs`
`needs_reload`, `apply_read`, `Document::save`). Remote writes need revision
preconditions, desktop dirty-buffer policy and reload-race handling; that
belongs in a separate milestone. Later v1.1: guarded single-file edits/save
using base revision/hash checks routed through the desktop `Document` (so undo
and dirty state work), with desktop-confirmed build/test only if ever wanted.

## Reuse map: what travels, what does not

| Crate | Reusable on iOS? | Notes |
| --- | --- | --- |
| `fiveed-config` | Mostly | Pure Rust parser for `.5ed` grammar (`fiveed-config/src/lib.rs`); only useful if shared settings are needed. Don't expose desktop bindings/keymaps blindly. |
| `fiveed-core` | Partly | Buffer/undo/view logic is portable bytes-in-memory; file I/O uses `rustix`, Unix metadata/xattrs and runtime dirs (`fiveed-core/src/file.rs`). Split pure code from Unix persistence or keep desktop-side. |
| `fiveed-syntax` | Yes | Pure Rust C/C++ byte lexer and index (`fiveed-syntax/src/lib.rs`, `index.rs`). Optional mobile highlighting; not needed for v1. |
| `fiveed-git` | Parsing/model partly | `git` execution, process groups, polling, `UnixStream` wakeups, Flatpak wrapping are desktop-only. Parsers/`clean()` reusable server-side; mobile receives read-only view models. |
| `fiveed-project` | Desktop only | Owner/mode/symlink checks, `project.5ed` shell commands, child processes. iOS cannot build/run project commands; never accept mobile-supplied commands. |
| `fiveed-terminal` | No | Linux pty/termios/epoll/inotify; iOS has no PTY/fork/exec. Terminals/agents stay desktop-only. |
| `fiveed-ui` | Not directly | Monolithic `Editor` couples documents, filesystem, processes, Git, agents and drawing. Extract small read models; don't port `Editor`. |
| `fiveed-render` | No for iOS | OpenGL 3.3 core GLSL, glow, FreeType atlas and GPU objects; would need a separate Metal/GLES layer. Unneeded for a native thin client. |
| `fiveed-platform` | No | winit Wayland + glutin EGL only; no iOS window/input/GPU layer. |
| `fiveed-app` | No | Wayland event loop, decorations, GL setup. New desktop adapter belongs here/a new crate, not a mobile target. |

## Required desktop/protocol changes

Add a small, versioned protocol and desktop service, not generic remote desktop
or screen streaming.

- **New crate `fiveed-remote`** (no UI/Wayland dependency): messages, framing,
  capabilities, path validation, read models. Network I/O on worker threads;
  completion wakes the winit loop. Requests must reach `Editor` on the main
  thread—never call `Editor` from a socket thread. Desktop adapter lives in
  `fiveed-app`/`fiveed-ui`.
- **Transport**: TLS 1.3 (e.g. rustls) over TCP on loopback/LAN, mutual auth
  with per-device keys/certificates created at pairing. No plaintext, no
  unauthenticated discovery. A cloud relay is out of v1 (accounts, metadata,
  operations, different threat model).
- **Pairing**: desktop displays short-lived QR/one-time secret; both sides pin
  device public keys. Explicit, local, times out, revocable. Store phone key in
  iOS Keychain; desktop key in config dir with `0600`. Never derive auth from
  `project.5ed` or repo content.
- **Network exposure**: default disabled via e.g. `remote_enabled = false`;
  bind only while enabled; prefer loopback + user-initiated tunnel or explicit
  LAN opt-in; show listening/connected state and revoke in desktop UI. Reject
  unpaired clients before large allocations; rate-limit and bound sizes.
- **Read-only API (v1)**: `hello/capabilities`, `list_projects`,
  `list_files(root, prefix)`, `read_file(path, range?, revision?)`,
  `list_open_buffers`, `git_status(path)`, `git_diff(path, ...)`,
  `subscribe/events` (file changed, buffer dirty, Git updated, session ended).
  Version the protocol and declare limits. Paths are relative to allowlisted
  roots, canonicalized, no symlink escape, no `.git/config` credentials/unrelated
  files. Return bytes + metadata; files need not be UTF-8.
- **Later edit API**: `write_file(path, base_revision, bytes)` applies through
  desktop `Document` so conflict/reload logic is authoritative, or uses an
  explicit compare-and-swap revision. Account for dirty desktop buffers; never
  silently overwrite unsaved edits.
- **Live updates**: reuse existing workers (`fiveed-ui/src/worker_bridge.rs`,
  `fiveed-git`) or a polling adapter; don't add a second watcher that mutates
  documents.
- **Explicitly absent**: shell, PTY, agent spawn, build/run, arbitrary command
  dispatch, raw `project.5ed`/`config.5ed` execution, staging/commit/push in v1,
  screen pixels/key events. Future commands must be a validated enum allowlist,
  with project commands still requiring desktop approval.

## iOS constraints

- **No local toolchain**: sandbox has no arbitrary filesystem, no user-program
  execution, no PTY, no `git`/compiler/agent runtime. Designs assuming 5ed's
  terminals or builds on-device are invalid.
- **Background execution**: iOS suspends connections shortly after
  backgrounding; no persistent daemon. v1 assumes foreground reconnect.
  Build/agent notifications via APNs need a relay server, a later privacy
  decision; don't route file contents through push.
- **Input**: hardware keyboards work via UIKit text/key events, but 5ed's
  xkbcommon/physical-key/chord model doesn't map directly. Prioritize scrolling,
  search, file/diff navigation and explicit actions over emulating the command
  deck. Any editor later needs a custom input accessory and hardware-keyboard
  tests.
- **Rendering/UI**: use native SwiftUI/UIKit for the thin client. If Rust UI is
  ever wanted, expect a new Metal renderer/input layer (not GLSL 330/Wayland).
  Shared pure crates can compile as a static library behind a small C/UniFFI
  boundary; keep FFI/`unsafe` minimal.
- **App Review**: a remote viewer/control client is viable, but executing
  downloaded code or shipping a local interpreter/terminal creates review and
  security risk. Keep execution on desktop; use OS crypto/TLS and declare
  encryption/export compliance. Local-network discovery triggers iOS permission
  prompts.
- **Lifecycle/state**: phone may be offline/suspended or change networks. Cache
  last metadata/file list with explicit freshness and a disconnected state;
  never present stale diffs as current without a revision/time marker.

## Security model and threats

Assets: source code, repo data, config paths, Git credentials/remotes,
agent/terminal output, and desktop command execution. Desktop user is the
principal; phone is a scoped, revocable client.

- **Network attacker/MITM**: paired keys pinned; TLS 1.3 mutual auth; version/
  capabilities checked; never fall back to plaintext.
- **Stolen/lost phone**: per-device key + revoke; minimal scope; optional desktop
  confirmation on reconnect; Keychain/lockscreen protection; no long-lived
  bearer tokens in plain files.
- **Malicious/compromised client**: per-request path validation against allowed
  roots, reject `..`/symlink escape/NUL/control names, bounded frames/files/
  requests (same hardening mindset as `SECURITY_AUDIT.md`, `HARDENING_PLAN.md`).
- **Untrusted repo content**: file/branch names, diffs, commit messages are
  untrusted; keep `fiveed-git::clean` and control-character escaping. Don't
  render raw terminal escapes/HTML from repo content on iOS.
- **Command injection**: mobile never builds shell strings or passes raw args to
  `git`; desktop already uses `--literal-pathspecs` and validates refs
  (`fiveed-git::clean_ref`). Future commands are enums with server validation.
- **DoS/secrets**: cap frame/file/range/tree/diff sizes and concurrency; timeout
  reads; slow clients must not block the editor. Exclude `.git/config` credential
  helpers, environment variables and terminal/agent panes from v1; don't log
  contents or pairing secrets.
- **Supply chain**: the workspace denies unsafe in most crates and audits deps
  (`deny.toml`). Adding TLS/network crates is material new surface; keep the set
  small and reviewed.

## Data model, config and persistence compatibility

Files and `project.5ed` stay authoritative on desktop. 5ed does not persist
editor session state: open files, panes, unsaved buffers, undo, Git panel and
queries live in `Editor` memory. The only user-state file found is
`<user directory>/recent-projects.txt` (`fiveed-ui/src/start.rs:13`, cap 12);
config/themes/fonts come from XDG-style `Paths` (`fiveed-config/src/lib.rs:398`).
A companion cannot restore a session after desktop 5ed exits and must not invent
a second document format. Show the live session when connected; otherwise show
last-cached data clearly marked stale.

File bytes need not be UTF-8 and line endings matter (LF/CRLF/binary in
`fiveed-core/src/endings.rs`, `file.rs`), so protocol frames carry bytes +
metadata rather than assuming JSON strings. Keep `.5ed` parser only where
shared (e.g. theme/read settings); don't share desktop bindings/commands/agents
or execute project commands from phone. Theme shaders are desktop GLSL and not
portable. Desktop still enforces root containment/file-type checks regardless of
iOS sandbox.

## Milestones and scope (rough effort)

Sizing for one or two engineers; protocol/pairing/security review dominates, not
the iOS screens.

1. **Design + threat model (0.5–1 wk)**: freeze v1 schema, allowlist/path rules,
   TLS choice, pairing UX, desktop config keys, loopback vs LAN. Protocol
   fixtures/tests.
2. **`fiveed-remote` + desktop adapter (2–3 wks)**: framing, project/file/
   buffer snapshots, Git read models, limits; event-loop wakeup in `fiveed-app`;
   framing/path fuzz tests; server off by default.
3. **Pairing + transport (1–2 wks)**: TLS 1.3 mutual auth, QR/one-time pairing,
   key storage/revoke, connection indicator/audit. Test with a CLI client first.
4. **iOS thin client (2–3 wks)**: SwiftUI projects/files, open buffers, Git
   status/diff, reconnect/stale states, Keychain pairing, accessibility and
   hardware-keyboard navigation; TestFlight build.
5. **Hardening + release (1–2 wks)**: mobile threat review, caps/timeouts,
   permission tests, App Review notes/privacy manifest, docs. Then judge whether
   guarded edits justify v1.1.
6. **Optional v1.1 edit/save (2–4 wks, after v1)**: revisioned read/write via
   desktop `Document`, dirty policy, conflict UX, desktop confirmation, tests.

Total credible v1: roughly 6–10 engineer-weeks plus design/review, assuming a
native SwiftUI client and no relay, push, editing or terminal features.

### Explicit non-goals for v1

- Standalone on-device 5ed, project builds, or syncing a new document store.
- Terminals, agents, shells or remote code execution from iOS.
- Editing/saving, staging/committing/pushing, or project command dispatch.
- Cloud relay/accounts/push, multi-user collaboration, CRDT sync.
- Pixel streaming/full remote desktop (keyboard/mouse over video).
- Sharing desktop key bindings, themes/shaders or `project.5ed` execution.

## Risks and open questions

- **Scope creep to "remote IDE"**: each added capability multiplies security
  and input work. Keep v1 read-only and prove usefulness first.
- **Event-loop coupling**: `Editor`/`Renderer` aren't a service; extracting read
  models may mean adding snapshot methods, not refactoring UI into a server.
- **No session model**: define stable IDs (path-based for saved files;
  omit untitled/scratch in v1) and test reload/rename behavior.
- **Network exposure**: LAN/NAT and iOS local-network permissions are awkward
  for "anywhere" use; a relay changes threat model, App Store and privacy story.
- **Git expectations**: users may expect stage/commit/push. Resist or design
  explicit allowlists/approval; read-only status/diff is still useful.
- **Validation gap**: no iOS build or pairing prototype exists. First spike:
  confirm on-device TLS/pairing and the desktop wakeup bridge before full UI.

## Concrete codebase learnings

- `Cargo.toml` has only winit/glow workspace deps; no async runtime, HTTP, TLS,
  WebSocket or RPC library exists. Transport is new infrastructure, not an
  existing seam.
- `crates/fiveed-app/src/main.rs` owns winit events, `Editor` and frame timing;
  a remote adapter must integrate main-thread access and wakeups deliberately.
- File handling is careful and worth reusing for future remote writes:
  `DiskRead` background read and `Document` atomic save + metadata/xattrs
  (`fiveed-core/src/file.rs`), `needs_reload`, background reload scan
  (`fiveed-ui/src/worker_bridge.rs`). Don't write directly around it.
- Project trust (`fiveed-project/src/lib.rs:28,67`) and command approval
  (`fiveed-ui/src/build.rs:234`) are desktop security features; don't weaken
  them for mobile convenience.
- Tests are mostly headless/in-process (`crates/*/src/tests`, golden fixtures,
  `scripts/` smoke tests). Add protocol/path/limit tests in the same style; they
  run without a phone or compositor.
- The `SECURITY_AUDIT.md` threat model (untrusted files/repos/configs/terminal
  output; no panics, unbounded work, command injection) extends directly to the
  companion endpoint plus network/mobile adversaries.
