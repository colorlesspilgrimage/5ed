> **Point-in-time audit (Blood tree).** Base: `master` @ `353af58`. Findings are routed to the fix streams in [the audit pass plan](../plans/audit-pass-plan.md).

# 5ed (Blood) security-hardening audit

**Scope and method.** Read-only review of `blood/pkg/fiveed.*` at git master `353af58` (workspace `blood/`, packages `core`, `config`, `syntax`, `agentterm`, `git`, `proc`, `project`, `app`, `gl`, `gfx`) against the upstream Blood runtime at `~/.hermes/profiles/eng/cache/scratch/blood-src` (`pkg/tui`, `pkg/terminal`), which is what actually writes bytes to the terminal. Threat model: untrusted files, repos, configs and themes; file/git/agent/build/terminal-reply text; process spawning; file writes; the kitty graphics tier. I traced every untrusted-text producer to its draw call and checked whether it passes through `fiveed.app.state.safe_text` (`terminal.has_term_hazard` → `terminal.sanitize`), because the TUI renderer does **not** sanitise: `View.text` and `view_input_box` both call `view_push_text` (raw), only `View.text_untrusted`/`View.span_untrusted`/`View.link_span` sanitise (`blood-src/pkg/tui/leaves.blood:5-6, 42-79, 273-274`), and `pkg/tui/engine` contains no sanitiser at all. Nothing was edited, built or executed; every claim below comes from reading the current tree.

## Findings

### SEC-01 — High — Untrusted commit message is drawn raw in the reword prompt's text inputs

Files: `blood/pkg/fiveed.app/git_panel.blood:974-987`, `blood/pkg/fiveed.app/prompt.blood:73-87`, `blood/pkg/fiveed.app/prompt.blood:232`, `blood-src/pkg/tui/input.blood:456-465, 780-793`, `blood-src/pkg/tui/leaves.blood:273-274`

Evidence (`git_panel.blood:974-987`):
```
pub fn open_reword(mut s: fiveed.app.state.State, commit: str, message: str) {
    let parts = split_message(message)
    let summary = parts.0
    let description = parts.1
    fiveed.app.prompt.PromptState.ask(
        mut s.prompt,
        fiveed.app.prompt.PromptKind.GitReword,
        "Reword   /   Tab description    Enter save",
        summary,
    )
    tui.TextInputState.set_text(mut s.prompt.second, description)
```
and `prompt.blood:76,84` (`s.title = safe_text(title)` but `s.input.set_text(initial.clone())`), `prompt.blood:232` (`tui.text_input(mut v, "prompt-input", mut s.prompt.input, …)`), `input.blood:792` (`view_input_box(mut v, id, state.cache, opts)`) → `leaves.blood:274` (`view_push_text(mut v, display_text)`).

Why it matters: `PromptState.ask` sanitises the *title* but not the *input*. `TextInputState.set_text` does not sanitise and `view_input_box` pushes the raw document text into `decl.text`, so a repo whose HEAD commit message contains ESC/CSI/OSC (git permits any byte except NUL) injects control sequences into the terminal when the user opens the reword prompt (`r` in the Commits box). `message` comes straight from `git log --format=%B` via `jobs.blood:1050-1052`, and the same raw text is also handed to `s.prompt.second`. The editor buffer path is safe because `editor.blood:529-534` wraps every line in `safe_text`; the input widget has no such wrapper.

Fix: sanitise on the way into the widget (the `paste` path at `input.blood:528-543` already does exactly this). In `PromptState.ask`:
```blood
    s.input.set_text(fiveed.app.state.safe_text(initial.clone()))
```
and in `open_reword` / `failed` wrap `description`/`parts.1` with `safe_text` before `TextInputState.set_text`. (A durable fix belongs upstream: `view_input_box` should use `view_push_text_untrusted`, or `set_text` should sanitise like `paste`.)

### SEC-02 — Medium — Atomic save loses the file mode: a 0600 file becomes 0644 (and the temp file is created world-readable)

Files: `blood/pkg/fiveed.core/file.blood:351-368`, `blood/pkg/fiveed.core/file.blood:428`, `blood/pkg/fiveed.core/file.blood:438-441`, `blood/pkg/fiveed.core/file.blood:446`

Evidence (`file.blood:356, 428, 438-446`):
```
let opened: Result<std.os.Fd, std.sys.IoError> = try std.sys.Fs.open(path, std.sys.OpenHow.CreateNew)
...
    let (temp, fd) = create_temp(parent, leaf)?
    ...
        // Owner, mode and POSIX ACL copying has no std.sys.Fs operation;
        // SystemFs.write preserves mode bits, but the manual temp+rename path
        // here cannot. Reported as a contract gap.
    }
    ...
        std.sys.Fs.rename(temp, target)?
```
Why it matters: `open(CreateNew)` creates the temp file with the default creation mode (`0666 & ~umask`, i.e. 0644 on a stock umask) and nothing copies the original's mode, owner or ACL before the rename. Saving a private file (`~/.ssh/config`, a `.env`, a 0600 credential file) silently widens it to 0644 and, for the window before the rename, leaves the full new contents in a world-readable `.5ed-save.*` entry in the same directory. It also breaks the setuid/exec-bit contract for scripts (mode becomes 0644 → a saved `+x` script stops running).

Fix: pass the original mode to the create, and default new files to 0600. `std.sys.Fs.open_mode_os` exists (`std.sig:5536`):
```blood
    let mode: u32 = match current { .Some(c) => c.mode & 0o7777, .None => 0o600 }
    let opened = try std.sys.Fs.open_mode_os(std.path.OsPath.from_str(path), std.sys.OpenHow.CreateNew, mode)
```
(`create_temp` needs the mode threaded in; `Stamp` already carries the source `Stat` at `file.blood:434-437`.)

### SEC-03 — Medium — Graphics worker writes to fd 1 concurrently with the render loop; the "whole frame per write" assumption is false

Files: `blood/pkg/fiveed.app/gfx.blood:199-230`, `blood/pkg/fiveed.app/gfx.blood:300`, `blood/pkg/fiveed.app/gfx.blood:340`, `blood-src/pkg/terminal/host.blood:1191-1210`, `blood-src/pkg/tui/engine/host.blood:270-294, 350-369`

Evidence (`gfx.blood:199-230`):
```
priv fn write_all(bytes: [u8]) needs { std.os.Libc } {
    let at = 0u64
    while at < bytes.len() {
        let n: i64 = std.os.Libc.write(1, bytes[at..bytes.len()]) ?? -1
        if n <= 0i64 {
            return
        }
        at += n.to_u64()
    }
}
...
/// Write a batch of complete escape frames, never more than about a kilobyte
/// per write so a concurrent frame write from the render loop can only land
/// between whole frames, never inside one.
```
Why it matters: the worker thread (`app.blood:735-738` forks `gfx.worker`) writes APC frames directly to fd 1 while the TUI runtime's own writer (`host_write_loop`) writes the screen frame to the same fd with no shared lock. `host_write_loop` retries partial writes (`EAGAIN`/`EINTR`, and short writes) in a loop, so a screen frame *is* split across several `write(2)` calls under pty backpressure — precisely when the worker's blocking `write(1, …)` is also in flight. An APC frame can then land inside a CSI frame (or vice versa), corrupting the display, and a half-written `ESC _ G` makes the terminal swallow the rest of the screen frame as string data. `fiveed.gfx.at`/`back` (`gfx.blood:100-110`) also assume the DECSC/DECRC pair is not interleaved with the renderer's own cursor movement.

Fix: do not write to fd 1 from two threads. Either (a) return the graphics bytes to the render loop and let it append them to the frame buffer it already owns (a `Vec<u8>` handed over the existing `Channel<Frame>`), or (b) wrap every `write(1, …)` (renderer and worker) in one process-wide mutex and make the worker write whole frames only. (b) is a one-line change at the call sites; (a) removes the concurrency entirely.

### SEC-04 — Medium — Search results are unbounded; a large file plus a common substring amplifies into millions of lister items re-scored every frame

Files: `blood/pkg/fiveed.app/jobs.blood:733-764`, `blood/pkg/fiveed.app/jobs.blood:949-957`, `blood/pkg/fiveed.app/listers.blood:147-175`, `blood/pkg/fiveed.app/listers.blood:204-205`, `blood/pkg/fiveed.app/listers.blood:278, 313`

Evidence (`jobs.blood:745-755`):
```
                let line = line_text(bytes, start, i)
                if line.contains(query) {
                    let label = std.text.with_capacity(64u64)
                    label.push(name.clone())
                    label.push(":")
                    label.push_u64(line_no)
                    items.push(fiveed.app.listers.ListerItem {
                        label: label,
                        detail: line,
                        target: (id << 32u64) | line_no,
                    })
                }
```
Why it matters: `run_search` has no cap on `items` and `on_ready` installs the whole vector (`jobs.blood:949-957`). A 256 MiB file (`MAX_FILE_BYTES`, `file.blood:7`) of repeated `a` lines searched for `a` produces tens of millions of `ListerItem`s, each cloning the full line into `detail` (roughly 2× file size resident, plus the `docs` copy sent through the channel by `search_docs`, `jobs.blood:1392-1399`). Then `listers.draw` calls `sync_rows` → `matches()` and `matches()` again each frame (`listers.blood:204-205, 278, 313`); `matches()` allocates `Vec<u64>` + `Vec<i64>` of length n, runs `item_score` on every item and `sort_matches` — four full passes plus a sort per frame, on the UI thread. A single search on a hostile file hangs the editor.

Fix: cap the result count in `run_search` (e.g. `MAX_SEARCH_HITS = 10_000`, stop and set a truncated flag), cap `detail` to the first ~200 bytes of the line, and cache `matches()` on `(items.len(), query.rev())` instead of recomputing it four times per frame.

### SEC-05 — Medium — Build-panel output and diagnostics grow without limit; `diagnostic_at` re-parses every line per call

Files: `blood/pkg/fiveed.app/build_panel.blood:83-92`, `blood/pkg/fiveed.app/build_panel.blood:116-125`, `blood/pkg/fiveed.app/build_panel.blood:180-201`, `blood/pkg/fiveed.app/jobs.blood:632-706`

Evidence (`build_panel.blood:83-92`):
```
pub fn BuildPanelState.push_line(mut s: BuildPanelState, line: str) {
    match fiveed.project.diagnostics.Diagnostic.parse(line) {
        .Some(d) => s.diagnostics.push(d),
        .None => (),
    }
    s.output.push(fiveed.app.state.safe_text(line))
    if s.follow && s.output.len() > 0u64 {
        s.scroll = s.output.len() - 1u64
    }
}
```
Why it matters: `run_build` drains the child's output in bounded chunks (`jobs.blood:656-686`) but forwards every line to the UI, which stores each one forever in `s.build.output` and `s.diagnostics`. An approved project command (or a build script) that prints `yes` fills memory with no ceiling until the process dies; `Diagnostic.parse` also allocates per matching line. `diagnostic_at` walks and re-parses from line 0 on every row it is asked about (`build_panel.blood:116-125`), so a click on row N costs O(N) parses.

Fix: ring-buffer the output (keep the last `MAX_BUILD_LINES`, e.g. 20 000, dropping the oldest and adjusting `scroll`) and cap `diagnostics` the same way; make `diagnostic_at` use the already-stored `diagnostics` (which carry their line index) instead of re-parsing.

### SEC-06 — Medium — Binding load is quadratic: a 4 MB config with many `keys_*` maps hangs startup

Files: `blood/pkg/fiveed.config/bindings.blood:59-72`, `blood/pkg/fiveed.config/bindings.blood:104-123`, `blood/pkg/fiveed.config/bindings.blood:129-137`, `blood/pkg/fiveed.config/parse.blood` budgets (`MAX_ASSIGNMENTS = 65_536`)

Evidence (`bindings.blood:59-72, 104-123`):
```
priv fn lookup_at(cfg: fiveed.config.parse.Config, key: str, index: u32) -> Option<…> {
    let entries = cfg.iter()
    let found: Option<…> = Option.None
    for (k, i, value) in entries {
        if i == index && k == key { found = Option.Some(value.clone()) }
    }
    found
}
...
priv fn binding_map_names(cfg: …) -> Vec<str> {
    let out = Vec.new<str>()
    for entry in cfg.iter() {
        ...
        let exists = false
        for seen in out { if seen == name { exists = true; break } }
        if !exists { out.push(name.clone()) }
```
Why it matters: `lookup_at` is a full linear scan of every assignment, `resolve_at` can chain up to `MAX_REF_HOPS` (64) of them, and `Bindings.load` calls `config_value` once per discovered `keys_*` map while `binding_map_names` itself dedupes linearly. A crafted `bindings.5ed`/`config.5ed` within the 4 MB / 65 536-assignment budget (e.g. 65 536 distinct `keys_aN = …` names) makes load cost ~A×M ≈ 4×10⁹ string comparisons — minutes of frozen startup with no progress or timeout. `Config.get` is indexed; this path bypasses it.

Fix: build one `Map<(str, u32), Value>` from `cfg.iter()` up front (or use `Config.get` for index 0) and dedupe names with a `Map<str, bool>`; `resolve_at` then does 64 hash lookups instead of 64 linear scans.

### SEC-07 — Medium — Git command log is an unbounded, quadratically-concatenated string of raw git stderr

Files: `blood/pkg/fiveed.app/git_panel.blood:639-649`, `blood/pkg/fiveed.app/jobs.blood:1022-1027`, `blood/pkg/fiveed.app/git_panel.blood:572-580`

Evidence (`git_panel.blood:639-649`):
```
pub fn log(mut s: fiveed.app.state.State, text: str) {
    s.git.command_log = "${s.git.command_log}${text}\n"
    fiveed.app.state.State.note(mut s, text)
}

/// Append the output of a finished git command to the command log.
pub fn record(mut s: fiveed.app.state.State, text: str) {
    if text.len() > 0u64 {
        s.git.command_log = "${s.git.command_log}${text}\n"
    }
}
```
Why it matters: each `record` re-allocates and copies the whole accumulated log (`git failed: ${error}` at `jobs.blood:1027` can carry a multi-kilobyte `git` stderr, up to the 16 MB runner limit). Repeated failing git operations on a hostile repo make every append O(total) and the log grow without bound, and the log is kept raw in memory (sanitised only at draw, `git_panel.blood:578`). Only the last two lines are ever shown (`git_panel.blood:574-578`).

Fix: keep a fixed ring of the last N lines (`Vec<str>` capped at e.g. 200, `remove(0)` on overflow) instead of one concatenated `str`; `draw` then iterates the tail directly with no `std.text.lines` split per frame.

### SEC-08 — Low — Graphics capability is accepted from any `Event.Unknown` span containing any `OK` APC reply; image id and decoder overflow flag are ignored

Files: `blood/pkg/fiveed.app/app.blood:249-255`, `blood/pkg/fiveed.app/gfx.blood:84-91`, `blood/pkg/fiveed.gfx/gfx.blood:18-32`

Evidence (`gfx.blood:84-91` and `fiveed.gfx/gfx.blood:18-32`):
```
pub fn Gfx.note_reply(mut g: Gfx, bytes: [u8]) {
    if g.graphics { return }
    if fiveed.gfx.reply_ok(bytes) { g.graphics = true }
}
...
pub fn reply_ok(bytes: [u8]) -> bool {
    let at = std.bytes.find(bytes, 0u64, bytes.len(), b"\x1b_G")
    if at >= bytes.len() { return false }
    let end = std.bytes.find(bytes, at, bytes.len(), b"\x1b\\")
    if end >= bytes.len() { return false }
    let frame = bytes[at..end + 2u64]
    match terminal.parse_kitty_apc_reply(frame) {
        .Some(reply) => reply.status is .Ok,
        .None => false,
    }
}
```
Why it matters: the app's own query uses `i=31337` (`gfx.blood:183`, `GRAPHICS_QUERY`), but `reply_ok` accepts *any* kitty reply with status `OK` found anywhere in the unknown span, and `app.blood:249-255` forwards the span without checking `Decoder.last_overflow` (upstream documents that an overflowed event's span "may cover only a truncated tail", `blood-src/pkg/terminal/input.blood:296-301`). Any process that can write to the same tty (or a hostile terminal emulator) can flip the shader tier on; the app then emits APC graphics frames and GL work that the terminal may not support. Impact is limited to self-inflicted display corruption, hence Low, but the check should be exact.

Fix: require `reply.image_id == 31337` (the `KittyApcReply` field exists) and pass the `last_overflow` flag down, or at least require the span to start with `ESC_G` and end with `ESC\` (`at == 0 && end + 2 == bytes.len()`).

### SEC-09 — Low — Decoder `max_string_bytes` is 128, so the 4096-byte graphics-reply cap is unreachable and replies over 128 bytes are silently dropped

Files: `blood-src/pkg/tui/runtime.blood:144`, `blood-src/pkg/terminal/input/stream.blood:942`, `blood-src/pkg/terminal/input.blood:234`, `blood-src/pkg/terminal/caps_replies.blood:514-516`, `blood/pkg/fiveed.gfx/gfx.blood:8, 28`

Evidence (`input/stream.blood:942` + `input.blood:234`):
```
pub fn input_stream() -> InputStream { InputStream { cursor: decoder() } }
...
    pub max_string_bytes: u64 = 128,
```
and `caps_replies.blood:514-516`: "Accepts frames up to 4096 bytes; when framing through `Decoder` / `InputStream`, set `Decoder.Options.max_string_bytes` to at least `4096` (default `128`)".

Why it matters: `tui` builds its decoder with `terminal.input_stream()` (`runtime.blood:144`) and the app never constructs its own `Decoder`, so `KITTY_APC_MAX_LEN = 4096` in `fiveed.gfx` is dead weight: a terminal reply longer than 128 bytes is discarded by the decoder (`ti_discard_over`) and never reaches `reply_ok`. Fail-closed, so no injection — but a legitimate reply that carries extra keys (`i=31337,p=1,I=2;OK`) or an error detail is silently ignored and the shader tier never turns on. The app also has no way to raise the option through `tui`.

Fix: upstream, add `Decoder.Options` passthrough to `tui.run`/`input_stream_with(options)` and set `max_string_bytes: 4096` (as `terminal/screen.blood:159` already does); in the app, check `reply.image_id` once the full frame is visible (SEC-08).

### SEC-10 — Low — 512 KiB of stack arrays inside the graphics worker thread

Files: `blood/pkg/fiveed.app/gfx.blood:260`, `blood/pkg/fiveed.app/gfx.blood:284`, `blood/pkg/fiveed.app/gfx.blood:238-304`

Evidence (`gfx.blood:260, 284`):
```
    let vbuf: [u8; 262144] = [0u8; 262144]
...
    let hbuf: [u8; 262144] = [0u8; 262144]
```
Why it matters: `send_sprites` declares two 256 KiB arrays on the stack of the forked `gfx.worker` thread (`app.blood:735-738`), and the language zero-initialises each on every entry. Whether this is safe depends entirely on the thread stack size the runtime gives `std.sys.Threads.Live`, which the app never sets and I did not verify (see "Out of scope"). On a 256 KiB or 512 KiB thread stack this overflows on the first sprite render; on a default 2–8 MiB stack it is merely 512 KiB of stack burned plus 512 KiB of memset per cell-size change.

Fix: allocate both buffers once in `Gl` (`std.bytes.Bytes.with_capacity(262144)`) and reuse them; `render` already takes `mut out: [u8]`.

### SEC-11 — Low — Terminal-reported pixel size is trusted without bound; `4u32 * cell_w` wraps

Files: `blood/pkg/fiveed.app/gfx.blood:95-101`, `blood/pkg/fiveed.app/gfx.blood:238, 253-259, 277-283`, `blood/pkg/fiveed.gl/gl.blood:387-395`

Evidence (`gfx.blood:95-101, 238`):
```
pub fn Gfx.note_size(mut g: Gfx, cols: u32, rows: u32, px_w: u32, px_h: u32) {
    if cols == 0u32 || rows == 0u32 { return }
    g.cell_w = px_w / cols
    g.cell_h = px_h / rows
}
...
        match fiveed.gl.Context.open(4u32 * cell_w, 4u32 * cell_h) {
```
Why it matters: `px_w`/`px_h` come straight from the terminal's resize report (untrusted input). A reply claiming `px_w = 4_000_000_000, cols = 1` yields `cell_w = 4e9`; `4u32 * cell_w` wraps to a small value, so `Context.open` requests a pbuffer of the wrapped size and `max_w` becomes that wrapped value — the bounds checks in `render_err` then pass against the wrapped `max_w`, and `vw = V_COLS * cell_w` wraps too. Everything stays memory-safe (the `vneed > 262144` guard at `gfx.blood:256` and the `out.len() < need` check at `gl.blood:392-395` hold), but a huge `px_w` with `cols` large enough to avoid the wrap makes EGL attempt a multi-gigapixel pbuffer, which is a cheap way to make the worker thread stall or the driver allocate hard.

Fix: clamp in `note_size` before dividing (`px_w.min(cols * 512)`), and reject `cell_w == 0 || cell_w > 512` (same for height) before calling `Context.open`.

### SEC-12 — Low — Editor paste inserts raw control bytes into the buffer (display sanitised only at draw)

Files: `blood/pkg/fiveed.app/app.blood:402-430`, `blood/pkg/fiveed.app/editor.blood:529-534`

Evidence (`app.blood:413-420`):
```
    let text = Vec.new<u8>()
    let k = off
    while k < off + len {
        text.push(bytes[k])
        k = k + 1u64
    }
    let cursor = s.panels[i].view.cursor
    let edits: [fiveed.core.buffer.Edit; 1] = [fiveed.core.buffer.Edit.insert(cursor, move text)]
```
Why it matters: clipboard content is untrusted, and this path (unlike `tui.TextInputState.paste`, `blood-src/pkg/tui/input.blood:528-543`, which sanitises) stores it verbatim. Today every renderer of buffer text calls `safe_text` (`editor.blood:530`, `editor.blood:882`, `listers.blood:323-324`), so nothing is injected *now*; the guarantee is by convention across call sites rather than by construction, and the raw bytes are written to disk on save (a file the user may later open elsewhere) and copied through the in-app clipboard. Any future buffer-text draw that forgets `safe_text` becomes a live hole.

Fix: sanitise at paste time the same way `TextInputState.paste` does (`terminal.push_sanitized` with `multiline: true`), so buffers never hold terminal control bytes that came from the clipboard.

### SEC-13 — Low — `Document.rename` / `save_new` do exists-then-rename (no `RENAME_NOREPLACE`)

Files: `blood/pkg/fiveed.core/file.blood:290-300`, `blood/pkg/fiveed.core/file.blood:447-452`

Evidence (`file.blood:293-298`):
```
    // Rust uses renameat2(RENAME_NOREPLACE); std.sys.Fs.rename replaces, so
    // refuse an existing target first (MemFs/SystemFs have no noreplace op).
    if std.sys.Fs.exists(target_abs)? {
        fail std.sys.io(std.sys.IoKind.Exists, target_abs.clone())
    }
    std.sys.Fs.rename(source, target_abs)?;
```
Why it matters: the check and the rename are separate syscalls, so another process in the same directory can create the target (or a symlink) in between and the rename silently replaces it. Same pattern for `save_new` (`file.blood:447-452`). Requires a local attacker racing the editor in a directory they can write — hence Low — and the code already acknowledges the gap.

Fix: when the runtime exposes `renameat2`/`RENAME_NOREPLACE`, use it; otherwise `open(target, CreateNew|WriteOnly)` as a lock before the rename and unlink on failure.

### SEC-14 — Low — Trust check and execution are separated by path (TOCTOU on `project.5ed` / build script)

Files: `blood/pkg/fiveed.project/project.blood:686-765`, `blood/pkg/fiveed.project/jobs.blood:150-162`

Evidence (`project.blood:693-704`, `project/jobs.blood:152-162`):
```
    let link_res: Result<i32, std.os.Errno> = try TrustSys.lstat(cpath, mut link_st)
    ...
    let file_res: Result<i32, std.os.Errno> = try TrustSys.stat(cpath, mut file_st)
    ...
    let spawned: Result<std.sys.IoChild, std.sys.IoError> = try std.sys.spawn_io(cmd, opts)
```
Why it matters: `untrusted_reason` walks lstat/stat/getxattr on the path, and later `Build.spawn` opens the same path by name. Between the two a local attacker who can write to the directory (which the ACL/mode checks are meant to exclude) could swap the file. Low because the parent-directory ownership/mode/ACL checks at `project.blood:730-763` already require the folder to be non-writable by others.

Fix: open the script with `O_NOFOLLOW` once and `fstat` the fd, then execute `/bin/sh -c` against `/proc/self/fd/N` or pass the script text on stdin; or at minimum re-check `untrusted_reason` immediately before `spawn_io` and accept the residual window.

### SEC-15 — Low — Git stderr (remote URLs, possibly with embedded credentials) is shown in the command log and message line

Files: `blood/pkg/fiveed.app/git_panel.blood:645-649`, `blood/pkg/fiveed.app/git_panel.blood:572-579`, `blood/pkg/fiveed.app/jobs.blood:1022-1027`

Evidence (`jobs.blood:1022-1027`):
```
                fiveed.app.git_panel.record(mut s, message.clone())
                ...
                fiveed.app.git_panel.record(mut s, "git failed: ${error}")
```
Why it matters: git error text is stored and displayed verbatim (sanitised for terminal hazards, not redacted). Messages such as `fatal: Authentication failed for 'https://user:token@host/…'` or `fatal: unable to access 'https://…'` carry the remote URL as configured, so a token embedded in `.git/config` (a repo-supplied file) lands on screen, in the command log, and in any screenshot/session recording. The command log is not written to disk (checked: no file write of `command_log`), so this is display-only.

Fix: run `git` with `-c credential.helper=` (already no-prompt via env) and scrub `://[^/@\s]+@` in `record()` before storing; or redact the userinfo of any URL-shaped token in git stderr.

### SEC-16 — Low — `std.Unsafe` capability granted to `main` and the app runtime, though no unsafe block exists

Files: `blood/pkg/fiveed.app/main.blood:79`, `blood/pkg/fiveed.app/app.blood:702`

Evidence (`main.blood:73-80`):
```
        fiveed.gl.GlSys, std.Unsafe,
```
Why it matters: the whole workspace contains no `std.Unsafe` block (grep: only these two `needs` entries). Granting it is unnecessary authority on the process that parses untrusted config, project files and terminal replies; if a future change adds an unsafe block, the capability check will not catch it.

Fix: delete `std.Unsafe` from both `needs` lists; the GL FFI goes through `GlSys`, not unsafe.

### SEC-17 — Low — Config-supplied binding key names are drawn with trusted `v.span` in the hint modal

Files: `blood/pkg/fiveed.app/draw.blood:122-126`, `blood/pkg/fiveed.app/draw.blood:195-201`, `blood/pkg/fiveed.config/bindings.blood:173-180`

Evidence (`draw.blood:195-200`):
```
    let kc = std.text.with_capacity(8u64)
    kc.push(" ")
    kc.push(key)
    v.span(kc, tui.Style { foreground: fg, background: bg, bold: true })
    v.span(" ", tui.Style { foreground: th.quiet.foreground })
    v.span(label.clone(), tui.Style { foreground: th.quiet.foreground })
```
Why it matters: `Bindings.load` validates modifiers but not key names (`bindings.blood:173-180` accepts any string), and `hint_key` returns unknown names unchanged (`draw.blood:151`). A config file is valid UTF-8, so a literal ESC (0x1B) is legal inside a key-name string and reaches `v.span` unsanitised. Config is user-owned, so this is Low, but the threat model lists untrusted configs.

Fix: wrap with `safe_text` (`v.span(fiveed.app.state.safe_text(kc), …)`) or reject key names outside the known table in `Bindings.load`.

### SEC-18 — Low — `write_all` treats any failed/short write as a quiet return, leaving a partial escape sequence on the terminal

Files: `blood/pkg/fiveed.app/gfx.blood:199-208`, `blood/pkg/fiveed.app/gfx.blood:213-230`

Evidence (`gfx.blood:201-206`):
```
    while at < bytes.len() {
        let n: i64 = std.os.Libc.write(1, bytes[at..bytes.len()]) ?? -1
        if n <= 0i64 {
            return
        }
        at += n.to_u64()
    }
```
Why it matters: on `EINTR` (signal during write), `EAGAIN`, or `EPIPE`, the worker returns mid-frame and leaves the terminal in a half-written APC/CSI state — the rest of the stream is then interpreted as string data. It also spins forever if `write` keeps returning `EINTR`… no: `n <= 0` returns immediately, so `EINTR` aborts a frame rather than retrying. `gfx.blood:217-219` also `break`s out of `write_frames` on a frame without a terminator and then writes the remainder anyway.

Fix: retry on `-EINTR`/`-EAGAIN` (poll, like `host_write_loop`), treat `EPIPE` as a permanent shutdown, and only `write_all` a batch once it is known to end on a frame boundary.

## Checked and found safe

- **Central sanitiser.** `fiveed.app.state.safe_text` (`state.blood:662-668`) is the single gate; `State.note` (`state.blood:639-641`) and `State.toast` (`state.blood:644-651`) sanitise at ingest. Hazards are C0, DEL, C1, line/paragraph separators and BiDi (`std.text.is_term_hazard` via `terminal.has_term_hazard`, `blood-src/pkg/terminal/sanitize.blood`).
- **Status bar.** `draw.blood`: `right` via `safe_text(status_right(s))` (:220), `agent_name` via `safe_text` (:251), `title` via `status_title` → `safe_text(pane.title())` (:377); `focus` is an app-constant enum match (:360-368); mode pills, follow flag, job count and "working/exited/failed" labels are literals. `status_title` slices after an ASCII `/` only, so no scalar split.
- **Editor panes.** Every rendered line goes `from_utf8_lossy` → `safe_text` before glyphs are emitted (`editor.blood:529-534`); the follow-playback body does the same (`editor.blood:882-883`); the pane title is sanitised in `pane_title` (`editor.blood:675-682`) and again via `kit.panel`'s `clipped_title` (:704-706); `tag_text` is a literal.
- **Git panel.** Error/title (`:479-487`), row labels (`:528`), preview lines (`:567`), command-log lines (`:578`) and filter (`:484`) all pass through `safe_text` at draw; menu entries (`:540-549`) are app constants. `rows[i].label` and preview text are stored raw and sanitised only at draw — acceptable as long as every draw site keeps the wrapper.
- **Build panel.** Title (`:164`), status line (`:141-160`, numbers only) and every output row (`:198`) are sanitised. Diagnostics are parsed from raw lines but carry only numbers/strings that are sanitised where drawn.
- **Agent pane.** The agent's VT screen is never drawn: its output is flattened to plain text (`Terminal.plain_text`) and mirrored into the `*agent*` buffer, which is rendered through the editor's `safe_text` path. No kitty passthrough.
- **Listers, prompt, toast, message line.** Lister labels/details sanitised (`listers.blood:323-324`), headings are constants + counts; `PromptState.ask` sanitises the title (`prompt.blood:76`); toast uses `v.text_untrusted` (`prompt.blood:161`); message line uses `v.text_untrusted` (`draw.blood:33`) on an already-sanitised value.
- **Process spawning.** No shell-string construction anywhere: `fiveed.git.process.Runner` and `fiveed.project.jobs.Build` build argv arrays and call `std.sys.spawn_io`/`spawn` with `own_group: true`. `/bin/sh -c` is used only for the *approved* `project.5ed` command script (`fiveed.project/jobs.blood:86-97`) and the user-typed `execute_any_cli` command (`fiveed.app/jobs.blood:18`); the approval flag is in-memory only (`project.blood:87, 515, 535-541, 585`), never read from the repo file, and a changed script text is re-asked.
- **Git argv hardening.** Every call carries a `--` terminator; ref names go through `clean_ref_text` (rejects leading `-` and NUL), hashes through `hash_name`, and commit messages through `checked_commit` before `git log --format=%B <name> --` (`history.blood:1451-1468`). Env is forced non-interactive (`GIT_TERMINAL_PROMPT=0`, `GIT_EDITOR=true`). No `sh -c`, no `-c` option injection found.
- **Process groups.** `fiveed.proc.Group` signals the positive pgid via `killpg` (`proc.blood`), `flatpak-spawn --host` builds `--env=NAME=VALUE`/`--directory=` as single argv elements after `--`, so a value starting with `-` cannot become an option.
- **Config / bindings / project parsing.** Bounded read + UTF-8 validation before parse (`paths.blood:90-127`, `MAX_CONFIG_BYTES = 4 MiB`), budgets on assignments/values/list elements/nesting depth (`parse.blood`), strict `to_str` so `Parser.value`'s lead-byte slicing is safe; project files bounded by `MAX_PROJECT_BYTES` with UTF-8 check (`project.blood:394-417`); project load paths are normalised and must be absolute (`project.blood:340-343`); symlinked project/build files owned by others are refused, ACLs are consulted and every check fails closed (`project.blood:686-765`).
- **Syntax lexer.** Every `token()` path advances `l.at` by at least one byte before dispatch, so no non-advancing loop; `raw()`/line-comment/block-comment scans are single-pass because `eat` consumes; token count and source length are capped (`MAX_TOKENS`, `finished = len > 4 GiB`); indices are u32 with a length guard.
- **Graphics tier string safety.** No external string is interpolated into an escape stream: `fiveed.gfx.transmit/place/delete/at/back` format only integers and base64 (`fiveed.gfx/gfx.blood:36-110`); shaders are compile-time `c"…"` constants (`gl.blood:220-222`); `transmit` chunks at `CHUNK_RAW = 3072` → 4096 base64 chars with `enc` sized 4096.
- **GL FFI.** No `std.Unsafe` block in the workspace. `dlopen` uses bare sonames (no `/`, so no CWD lookup), `RTLD_NOW`; `render_err` rejects zero/over-max bands (`gl.blood:389-391`), computes `need` in u64 and checks `out.len() >= need` before `glReadPixels` (:392-395); the row flip stays inside `out` (:431-445); `Context.open` fails soft to the cell-mask tier.
- **CStr / libc use.** `getxattr`/`lstat`/`stat` in `project.blood:27-31` go through `CStr.from_str` (rejects interior NUL) into a fixed `MAX_ACL_BYTES` buffer; `n > MAX_ACL_BYTES` → fail closed; `ERANGE`/`ENOSYS` → fail closed; only `ENODATA`/`EOPNOTSUPP` mean "no ACL".
- **File open limits.** `MAX_FILE_BYTES = 256 MiB` with `read_regular_bounded_fd` and a post-read size/identity check (`file.blood:96-115`); save refuses when the on-disk stamp changed (`preflight`, `persist`), re-stats the target through an `O_NOFOLLOW` fd before renaming, and temp files are created with `CreateNew` (O_EXCL) in the target's own directory so a symlink cannot be pre-planted. No undo/swap/cache files are written to disk at all.
- **Secrets on stderr.** Only `std.os.eprint` is `"5ed: could not load config\n"` (`main.blood:96`) — no paths, env values or tokens; no logging of `Env.Snapshot`.

## Out of scope / unverified

- **Thread stack size for `gfx.worker`** (SEC-10): I did not find where `std.sys.Threads.Live` sizes its stacks; whether 512 KiB of stack arrays is fatal depends on that value.
- **Whether the TUI runtime ever sets `Decoder.Options.max_string_bytes`** beyond `terminal.input_stream()`'s default: grepped `pkg/tui` and found only that construction (`runtime.blood:144`); no other construction exists in the checkout, but a build-time override would not be visible here.
- **Dynamic behaviour**: nothing was executed, so the DoS costs in SEC-04/05/06/07 are complexity estimates from the code, not measured timings; the credential-in-URL case in SEC-15 is from git's documented error text, not reproduced.
- **Upstream `pkg/tui` and `pkg/terminal` internals** other than the draw/decoder/host-write paths cited were not audited; in particular `kit.panel`/`kit.modal`/`kit.status_bar` title handling was assumed trusted per their docs, and I did not verify whether `View.link_span`'s OSC 8 URL handling could be reached with attacker text (the app does not use links).
- **Clipboard**: no system clipboard service exists (in-app only), so clipboard-injection vectors beyond paste were not examined.
- **`fiveed.agentterm` VT emulator internals** live in std (`vt.Terminal`); only the app's use of `plain_text` was reviewed, not the emulator's own parser.
- **Windows/macOS paths**: `std.path.host_flavor()` branches, `flatpak-spawn` host argv and the darwin `.dylib` names in `fiveed.gl` were read but not exercised.
