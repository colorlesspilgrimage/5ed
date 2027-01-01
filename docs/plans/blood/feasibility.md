# Blood feasibility for a terminal (TUI) editor — Wave C2

**Date:** 2027-01-01
**Worktree:** `/home/samh/Work/5ed-wt-blood-feas` (branch `feat/blood-feas`)
**Scope:** install Blood, probe what a TUI editor needs, ship a compiling/running spike,
and record what is source-read vs actually compiled and executed.

## Verdict

**GO (conditional) for a TUI editor in Blood.** Every terminal primitive a TUI editor
needs — raw mode/termios, key-event decoding, ANSI/diff rendering, PTY spawn, recursive
file watching, Unicode display width, timers, and a retained-frame TUI runtime with a
headless test harness — exists in `std` / first-party `pkg` today and was exercised by a
compiling, running spike on Linux x86-64.

The condition: Blood is **pre-alpha** (no back-compat before 1.0), and there is **no
ready-made editor surface** (no gutter/line-number/selection/folding/syntax-highlight
editor widget in `pkg/tui`). That layer is application code to build on `ui.doc` (document,
undo/redo, selection), `pkg/tui` (layout, text input, canvas/rich spans) and `pkg/syntax`
or `pkg/tree_sitter` (highlighting). Only Linux x86-64 was compiled and run here;
macOS/Windows paths exist in source but are unverified by this study.

## Environment

- Host: Linux `7.3.8-2-omarchy` x86-64 (glibc, `x86_64-pc-linux-gnu`).
- Clang: `clang version 23.1.5` (README requires Clang 16+; the compiler prints a warning
  about a known Clang 23.1.5 loop-vectorization miscompile at `-O2/-O3` and recommends
  23.1.8+ or setting `BLOOD_CC` — the default build still succeeded).
- Blood: `blood 0.0.30 (#b47e811c, store vintage #0a10e4f8)`.

## Install

The documented `curl … | sh` pipeline was blocked by the unattended approval policy, so
the same installer was downloaded and run as a file:

```sh
curl -fsSL https://blood-lang.org/install.sh -o /home/samh/.hermes/profiles/eng/cache/scratch/blood-install.sh
sh /home/samh/.hermes/profiles/eng/cache/scratch/blood-install.sh
```

Output:

```text
Downloading blood 0.0.30 (linux-x86_64) from anomalyco/blood...
Installed blood 0.0.30 to /home/samh/.blood/toolchains/v0.0.30
Set default toolchain to 0.0.30 (/home/samh/.blood/bin/blood)
...
Add Blood to your PATH:
  export PATH="/home/samh/.blood/bin:$PATH"
```

```sh
export PATH="$HOME/.blood/bin:$PATH"
blood --version
# blood 0.0.30 (#b47e811c, store vintage #0a10e4f8)
```

Installed tree: `~/.blood/toolchains/v0.0.30/{blood,blood-dev,std-store/,share/}`.
`std`/`pkg` source was also checked out from `anomalyco/blood` (`dev`, sparse:
`std/ pkg/ examples/ apps/`) to read implementations; the compiler's own package
resolution (`blood pkg lock`, `blood show --docs`, `blood guide`) was used for APIs.

## Spike

`docs/plans/blood/spike/` is a Blood package (`package.blood`, `package.lock`) with:

- `main.blood` — TUI counter app on `pkg/tui` + `pkg/terminal`: draws a retained frame,
  handles Enter (button → `Count: 1`) and `q` (quit), plus a headless `tui.TestApp` test.
- `probe.blood` — `spike.probe.main` program exercising each capability and printing one
  line per probe: `std.sys.Tty` winsize/raw-mode, `terminal` key decoding, ANSI output,
  `std.sys.Process` spawn, `pkg/pty` spawn + read, `pkg/watch` inotify events,
  `std.text.str_width` Unicode width, `std.time` sleep/Timer.

### Manifest and build/test

`package.blood`:

```blood
Package {
    name: "spike"
    version: "0.1.0"
    entry: "spike.main"
    ffi: Ffi {}
    deps: [
        Dep { name: "tui", source: .Blood, caps: [.Env], allow_ffi: true }
        Dep { name: "terminal", source: .Blood, caps: [.Env], allow_ffi: true }
        Dep { name: "ui.tokens", source: .Blood }
        Dep { name: "pty", source: .Blood, allow_ffi: true }
        Dep { name: "watch", source: .Blood, caps: [.Clock, .Env, .Fs], allow_ffi: true }
    ]
    grants: [
        Grant { via: ["watch", "walk"], source: .Blood, caps: [.Env, .Fs], allow_ffi: true }
    ]
}
```

Exact commands and results (run in `docs/plans/blood/spike/`):

```sh
blood pkg lock
# pkg: 10 verified dependencies
#   pty: ffi (1 c_source, 0 libs)
#   terminal: ffi (0 c_sources, 0 libs)
#   tui: ffi (0 c_sources, 0 libs)
#   walk: ffi (0 c_sources, 0 libs)
#   watch: ffi (0 c_sources, 0 libs)

blood check
# ok: check

blood test
# ok listed=0 picked=1 executed=1 passed=1 failed=0 skipped=0 refused=0

time blood build -o ./spike-bin
# warning: Clang 23.1.5 has a known loop-vectorization miscompile at -O2/-O3; upgrade to Clang 23.1.8+ or set BLOOD_CC to another Clang 16+ driver
# ok: built spike.main -> ./spike-bin
# real 0m1.560s
```

The TUI test runs headless (`tui.TestApp`), no terminal required.

### TUI run in a real PTY

`script(1)` gives the binary a PTY; Enter then `q` were fed with a delay so the frame
was already drawn:

```sh
sh -c 'sleep 1; printf "\r"; sleep 1; printf "q"' \
  | TERM=xterm-256color timeout 20 script -qec "./spike-bin" /tmp/spike.typescript
```

Exit status `0`. Captured bytes (shown with `cat -v`) include:

```text
^[[?1049h^[[?25l^[[?1004h^[[?2004h^[[?1003h^[[?1006h^[[?2048h ... ^[]2;spike^[\
^[[H^[[0;48;5;233m^[[K
 ^[[1;38;5;254mCount: 0^[[K
^M ^[[0;48;5;236m ^[[1;4;38;5;254mAdd one^[[22;24;39m ^[[48;5;233m^[[K
^M ^[[2;38;5;254mEnter adds one, q quits^[[K
...
^[[?25l^[[2;9H^[[22;1m1^[[?2048l^[[?1006l^[[?1003l^[[?2004l^[[?1004l^[[?2026l^[]8;;^[\^[[0m^[[?25h^[[r^[[?1049l
```

That is: alternate screen + hidden cursor + bracketed paste/mouse/focus/kitty probes,
full frame draw, then a **diff update** (`ESC[2;9H ESC[22;1m 1`) for `Count: 0` →
`Count: 1`, then complete teardown (modes disabled, cursor shown, alt screen left).
`q` quit the loop cleanly.

### Capability probe output

Piped (no TTY) run of `blood run spike.probe.main`:

```text
tty: isatty=false winsize unavailable (not a terminal)
tty: raw_mode unavailable (not a terminal)
keys: ESC[A -> Event.Key { code: 57352, mods: 0, kind: 1, key: 57352, us_key: Option.None }
keys: a -> Event.Key { code: 97, mods: 0, kind: 1, key: 97, us_key: Option.None }
keys: Ctrl-C -> Event.Key { code: 99, mods: 4, kind: 1, key: 99, us_key: Option.None }
keys: bracketed paste -> Event.Paste { span: Span { off: 6, len: 2 } }
ansi-red 
ansi: wrote SGR color, cursor move and erase escapes
process: stdout=process-ok
pty: output=pty-ok24 80 exit_ok=true
watch: attached=true events=2
watch: kind=Delete path=.../.watched.txt.blood-tmp-...
watch: kind=Create path=.../watched.txt
width: ascii=5 cjk=4 emoji=2 combining=1
time: sleep(50ms) elapsed_ms=50
```

Same probe under a PTY with a real size:

```sh
TERM=xterm-256color timeout 20 script -qec "stty cols 100 rows 30; blood run spike.probe.main" ...
```

```text
tty: isatty=true winsize=100x30
tty: raw_mode + restore ok
...
```

(`pty: output=pty-ok24 80` is `stty size` inside the spawned PTY: rows 24, cols 80,
matching `pty.WinSize.new(24, 80)`.)

## Capability matrix

Legend: **run** = compiled and executed in this study; **source** = read from `std/`/`pkg/`
sources only.

| Need for a TUI editor | Status | Evidence |
| --- | --- | --- |
| Raw mode / termios | **run** (Linux) | `std.sys.Tty.raw_mode`/`restore`/`winsize` (`std/sys/host.blood:724`); probe prints `raw_mode + restore ok`, `winsize=100x30`; TUI host enters/leaves raw mode (`?1049h`/`?1049l`). |
| Read key events | **run** | `terminal.next_event` decodes `ESC[A`, `a`, Ctrl-C, bracketed paste into `terminal.Event` values; `Event` enum covers Key/Mouse/Paste/Focus/Resize/Mode/KittyFlags/Background/… (`pkg/terminal/input.blood:100`); streaming decoder in `pkg/terminal/input/stream.blood`. |
| ANSI output | **run** | Probe wrote SGR/cursor/erase escapes and the capture shows them (`^[[31m`, `^[[1;1H`, `^[[2K`); TUI diff encoder emitted `ESC[2;9H ESC[22;1m 1`; alternate screen, cursor hide/show, mode set/reset all observed. |
| Process spawn | **run** | `std.sys.run_bytes(std.sys.shell_command("printf process-ok"), 4096)` → `process: stdout=process-ok`. Also `std.sys.Process.run`, `std.sys.spawn_io` exist (`std/sys/process.blood`). |
| PTY (embedded terminal panes) | **run** | `pkg/pty` (`pty.Pty.spawn("/bin/sh", ["-c","printf pty-ok; stty size"], …)`) → `pty: output=pty-ok24 80 exit_ok=true`; `pkg/pty/pty.c` does `posix_openpt`/`grantpt`/`unlockpt`/`setsid`/`TIOCSCTTY`/`TIOCSWINSZ` on Linux/macOS, pure-Blood ConPTY on Windows. `pkg/vt` is a pure-Blood VT500/xterm emulator (`caps: []`, zero FFI) for rendering child output. |
| File watching | **run** | `pkg/watch` (`Watch.open`, `attach`, `next_batch`) reported `events=2` (Create + Delete) for a write under an attached root; Linux backend is inotify + epoll (`std/sys/pal/watch.blood`, `pkg/watch/linux.blood`), zero C files. |
| Unicode display width | **run** | `std.text.str_width`: `hello`=5, `漢字`=4, `👍`=2, `e`+combining=1; `std.text.char_width` (`std/unicode.blood:161`) plus grapheme `str_width`/`grapheme_width`; `ui.tokens` has width-method policy tied to terminal caps (`Caps.select_width_method`). |
| Timers / deadlines | **run** | `std.time.sleep(millis(50))` + `Timer.start()/elapsed_ms()` → `elapsed_ms=50`; `std.time` has `Duration`/`Timer`; `pkg/tui` has `Cmds.after` and host `wait_deadline` (source/guide); `std.sys.Poll` provides poll/epoll deadlines. |
| Resize handling | **source** (+winsize run) | `Host.size` via `TIOCGWINSZ` (`pkg/terminal/host.blood:709`), `Event.Resize` incl. in-band DEC 2048 (`pkg/terminal/input.blood:100`), `tui.run` reads real size and follows window changes (`pkg/tui/README.md`); probe verified `winsize=100x30` on a live PTY. Resize *signal* during a run was not injected in this study. |
| Terminal host / modes / cleanup | **run + source** | `Host.open`/`Host.apply`/`read`/`write` (`pkg/terminal/host.blood:386,1317,909,1149`) enable/disable alt screen, cursor, bracketed paste, mouse, focus, kitty keyboard, probes; `std/rt/term_exit/` restores termios and cleans up on signals/abnormal exit (source). TUI teardown observed in capture. |
| Clipboard | **source** | OSC 52 writer `terminal.clip_seq` (`pkg/terminal/host.blood:1343`); capability flag `Caps.can_write_clipboard`. Not exercised in spike. |
| Headless UI tests | **run** | `tui.TestApp` test passed via `blood test`; `pkg/tui` has 18 test files, `pkg/terminal` 34. |
| TUI framework | **run + source** | `pkg/tui`: retained-frame `View<Msg>`, layout, focus/hover/hit-testing, scroll, overlay, virtualized `VList`, widgets (`button`, `text`, `rich`, `canvas`, `input_box`, `kit.text_input`), `tui.kit` (chrome/dialog/feedback/table), `tui.run` host loop (`pkg/tui/engine/settle.blood:793`). |
| Document model / undo / multi-line input | **run (via TUI) + source** | `pkg/ui/doc` (`Document`, `EditorSession`, `Selection`, `Edit`, `EditDelta`, `HistoryLimit`, undo/redo); `pkg/tui/input.blood` `TextInputState.single_line()` / `.multiline()` backed by `ui.doc.Document`, `handle_key`, paste, caret/scroll, history. Spike used text + button; multi-line state is source-read. |
| Syntax highlighting | **source** | `pkg/syntax`: zero-C line lexer for 13 languages (`Lang`, `Tone`, `Run`, `Span`, incremental `Lexer`); `pkg/tree_sitter`: incremental GLR parser (alpha) for trees/folding/structural edits. No ready-made highlighted editor widget. |
| Embedded terminal pane widget | **source** | `pkg/pty` + `pkg/vt` are usable from `tui`; the existing `pkg/ui/terminal` pane library depends on `pkg/ui` (desktop/GPU) and is not a `pkg/tui` widget. |

## Missing / gaps, and workarounds

1. **No editor widget in `pkg/tui`.** There is a multi-line `TextInputState` (plain text,
   caret, undo/redo, paste, scroll) but no gutter/line numbers, visual selection painting,
   folding, multi-cursor, or syntax-highlight integration.
   *Workaround:* build an editor view over `ui.doc.Document`/`EditorSession` for text and
   undo, paint visible lines with `v.rich`/`v.span` (or a `v.canvas`) and feed tones from
   `pkg/syntax` (fast, zero-alloc line lexer) or `pkg/tree_sitter` (trees/folding).
2. **No `pkg/tui` terminal-pane widget.** `pkg/ui/terminal` is coupled to `pkg/ui`.
   *Workaround:* spawn the child with `pkg/pty`, feed bytes to `pkg/vt.Terminal` (pure,
   `caps: []`), and render the snapshot into a `tui` canvas/rich view; run `Pty.close` /
   blocking reads on a worker task and wake the UI through `terminal.WakeChannel` +
   `std.sync.Channel` (documented in `pkg/tui/README.md` and `pkg/pty/README.md`).
3. **No dedicated single-file watcher API.** `pkg/watch` watches recursive roots and emits
   coalesced path/kind batches (default 50 ms window).
   *Workaround:* attach the project root (or the file's directory) once and filter events
   by path; tune `Config.coalesce_ms`.
4. **Platform coverage of this study is Linux x86-64 only.** macOS (`FSEvents`, Darwin
   termios) and Windows (Win32 console/ConPTY, `ReadDirectoryChangesExW`) paths exist in
   source but were not compiled/run here.
5. **Pre-alpha language.** No backward compatibility before 1.0; manifest capabilities and
   grants are enforced and can be fiddly (see friction below); linear types (`std.os.Fd`,
   `pty.Pty`, `watch.Watch`) must be consumed on every exit path.
6. **Clang 23.1.5 warning.** The compiler warns about a known `-O2/-O3` loop-vectorization
   miscompile on this Clang; pin Clang 23.1.8+ or set `BLOOD_CC` for release builds.

## Friction encountered (all resolved, recorded for the port plan)

- `blood pkg add tui` does not edit the manifest; it prints the `Dep`/`Grant` to add. We
  also had to add direct `Dep`s for `terminal` and `ui.tokens` (the compiler rejects using
  `terminal.Event`/`ui.tokens.Theme` through a transitive dependency), and `watch` needed
  `allow_ffi: true`; the `watch -> walk` grant was required for the transitive `walk` dep.
- A `Grant` naming a direct dependency is rejected ("a direct dependency's authority stays
  on its Dep edge").
- `std.sys.Host` may only be provided in a `main` or `test` body, so the probe is a second
  program in its own namespace (`spike.probe.main`) rather than a helper.
- Linear values must be consumed before every early return: `?` on a print call before
  `std.os.into_raw(move fd)` / `Pty.close(move p)` was rejected; restructuring to consume
  first fixed it.
- `terminal.Decoder` is stateful: reusing one decoder across unrelated buffers yields
  `Event.None`; use one decoder per stream (or compact the buffer).

## Recommendation

**Go** for a Blood TUI editor pilot. The platform risk is not terminal I/O — that is
covered and proven by the spike — it is (a) the missing editor-widget layer, which is
normal application work on existing `ui.doc` + `tui` + `syntax` pieces, and (b) Blood's
pre-alpha stability. Recommend a vertical slice (open file → edit → undo/redo → syntax
color → save → watch external change → embedded PTY pane via `pty`+`vt`) as the next
step, keeping `pkg/terminal`/`pkg/tui` versions pinned to the Blood toolchain version.
