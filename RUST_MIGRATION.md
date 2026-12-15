# 5ed Rust migration

[Tracking issue #94](https://github.com/colorlesspilgrimage/5ed/issues/94) tracks the move from the C++ editor at `dfd2c38` to a native Rust executable. The Rust editor is the released editor from 5ed 2.0.0 on, and the C++ editor is legacy. Keep new feature development on hold and add a matching Rust regression test for each C++ maintenance fix.

## Run the development build

Install rustup and the Linux build dependencies in [Getting started](docs/getting-started.md). Rustup uses the pinned toolchain in this checkout. Run these commands in a Wayland session from the repository root.

```sh
cargo build --locked
target/debug/5ed-rs scripts/screens/sample.cpp scripts/screens/sample.h
```

The development binary reads the shipped assets from the checkout when they are absent beside the executable. Use `-U <directory>` for an isolated user configuration. No settings migration is required.

## Compatibility checklist

| Area | Implemented | Still required before cutover |
| --- | --- | --- |
| Baseline | Frozen C++ revision, reference screenshots, fixtures and benchmark workload | Paired results from the final Rust build, recorded in `tests/reference/cutover/` (see Cutover paired runs) |
| Core | Byte gap buffer, incremental line starts, cross-buffer undo groups, independent views, undo, redo, reload, atomic replacement and save conflicts | Complete layout, history and file behavior scenarios |
| Configuration | Parse trees for shipped settings, project, bindings and themes, command metadata and keymaps | Complete diagnostics, fallback settings, bindings and command behavior |
| Platform | Native Wayland, EGL, OpenGL 3.3, text input, mouse positioning, FreeType glyph atlas, Wayland text clipboard, clipboard timeouts and collection mode, integer and fractional output scaling, themed client-side title bar and resize border (`FIVEED_DECORATIONS`) | Tiled and activated window states for the title bar (winit has neither), see-through resize border, full shader compatibility checks |
| UI | Resizable nested panes, per-buffer zoom, scrollbars, FPS display, notepad-like mode, theme selection, live reload, UI and post shaders, cursor and mark styles, cursor animation, Command Deck title strip, file and status bars and key hints, prompts, Command Deck listers and query bars in the active panel, command list, word and line editing, query replace and keyboard macros, the file lister's directory listing | Wrapping, remaining theme styles and remaining commands |
| Syntax | C/C++ lexer with all 15 reference digests, asynchronous highlighting, definition and declaration lists, cross-buffer search and sticky jumps | Full code index, complex indentation and navigation parity |
| Projects | Project discovery, matching, command approval, F keys, builds, command output, compiler jumps, project rewriting, Flatpak host commands and graceful command shutdown | Paired project and build scenarios against the reference editor, including a Flatpak host run |
| Terminal | Linux PTYs, one pane per session, VT screen, scrollback, key routing, mouse reporting, mouse text selection, follow replay, opening newly created files and shutdown | The remaining C++ fixture (fuzz) cases |
| Git | Background status, diffs, staging, commits, branches, stashes, remotes, tags, worktrees, submodules, history editing, graph, conflicts, merge and rebase handling, command log and cancellable network commands | Comparison against the C++ panel on real repositories |
| Hardening | Rust lint and dependency checks, review of every unsafe block with a lint requiring SAFETY comments, long-session and file-safety tests, paired benchmark run against C++ with stalls in large-file editing, reload and terminal polling fixed, external reload read and large-file virtual indentation off the event thread | A final paired run on the release host |
| Packaging | The Rust packages are the released ones. CMake, `scripts/package.sh` and `scripts/check-package.sh` build and check Rust DEB, RPM and tarball packages by default, and the Flatpak manifest builds the Rust editor offline. Release 2.0.0 collects the `deb-tar`, `rpm` and `flatpak` CI artifacts. `scripts/package.sh --editor cpp` and `scripts/check-package.sh --editor cpp` build and check the legacy C++ packages, which CI builds as the `*-cpp` jobs on branches but never for a tag | CI install and version checks suffice for Flatpak. A physical device is optional. |

## Editing

Use `Alt+X` and run `open_panel_hsplit` to split a pane above and below, `open_panel_vsplit` to split it left and right or `close_panel` to remove a pane. Ctrl+Comma and Ctrl+Shift+Comma cycle through up to 16 panes. Use Alt+B to toggle the file bar. Set `mode = "notepad-like"` in the configuration or run `set_mode_to_notepad_like` to use Shift selection and typing over selected text.

Drag a divider to resize adjacent panes. The split keeps its proportions when the window changes size. Use Ctrl+wheel to zoom, `set_face_size` for a shared font size, or `set_face_size_this_buffer` for an independent size. Once a buffer has a private size, zooming it only changes that buffer. Use `show_scrollbar` and `hide_scrollbar` per pane. `toggle_fps_meter` runs a continuous redraw while the meter is enabled and the editor has focus.

Use the shipped bindings for word and line navigation, line shifts, comments and brace insertion. Ctrl+Q starts a replacement, Ctrl+Shift+Q uses the current identifier and Alt+Q uses the selected bytes. Press Y to replace, N to skip and Escape to finish. Ctrl+A replaces within the selection in one undo step. The command list also exposes `replace_in_buffer` and `replace_in_all_buffers`. Read-only output is excluded.

Use Ctrl+U to record editor input, Ctrl+Shift+U to finish and Alt+U to replay. Replay stops at a project approval prompt, an exit prompt, Git or an agent session.

Use Ctrl+I to filter open buffers and Alt+\ to return to the previous buffer in the current pane. Ctrl+K selects a buffer to close. Ctrl+Shift+K closes the current file. A dirty buffer needs confirmation before its edits are discarded.

Ctrl+O lists the working directory in the open lister, and `interactive_new` and `open_in_other` use the same lister. Folders come first, hidden names last, and open files show `LOADED`, with `*` when they have unsaved edits. The text field holds the path: type to filter the entries after its last slash, where a space or underscore matches anything. Return and Tab enter the selected folder or open the selected file. With no match, Open or New creates the typed name, and `interactive_open` reports that the file does not exist. A slash enters the folder you typed or asks to create it. Backspace over a slash goes up one folder, and Ctrl+Backspace also removes the folder name from the field. Entering a folder changes the working directory.

Use `undo_all_buffers` or `redo_all_buffers` to follow the order of edits across files. A replacement across several files counts as one group.

Run `open_all_code` or `open_all_code_recursive` to open files matching `treat_as_code` in the working directory. Hidden entries and symlinks are skipped. `close_all_code` keeps unsaved buffers open. Use `go_to_user_directory` for the configuration folder and `make_directory_query` for a new directory. `rename_file_query` moves a file on the same filesystem without overwriting another file, then saves pending edits. `delete_file_query` needs a manual Y to remove the file and discard edits. Both actions check the file metadata again before modifying the directory entry and reject symbolic links.

Use `set_eol_mode_to_lf` or `set_eol_mode_to_crlf` to choose how Return and snippets insert newlines. Saving then normalizes all line endings in one undoable step, including removal of lone carriage returns. `set_eol_mode_to_binary` keeps bytes unchanged. `set_eol_mode_from_contents` uses the reference editor’s 8 KiB sample and treats NUL and lone carriage returns as binary. Until a mode is selected, the development build keeps existing line endings on disk and detects how to insert new lines.

The desktop clipboard is read on paste. Ctrl+Shift+V in the editor cycles the previous paste through recent clipboard text. The history keeps up to 64 entries and 16 MiB, always retaining the latest entry. The Rust build reads the selection itself and gives up after one second without data, five seconds in total or 64 MiB, then shows the reason in the footer. Ctrl+V pastes with indentation in code buffers like the reference editor. `multi_paste` appends the next older clip on a new line. `multi_paste_interactive` pastes one clip, then Up and Down change how many, R reverses their order, Return keeps the text and Escape removes it. `multi_paste_interactive_quick` asks for the number first. `begin_clipboard_collection_mode` records every selection copied elsewhere while 5ed is unfocused, lists them and stops at Escape. The reference editor polls the desktop, so Rust collection mode reads the selection when the window regains focus.

## Wrapping and virtual whitespace

Code wraps by default (`enable_code_wrapping`), other text always wraps, and `*output*` buffers follow `enable_output_wrapping`. `toggle_line_wrap` changes the current buffer. A broken row ends in a ghost `\` and prefers a break after assignments, commas, logical operators and statement ends. With `enable_virtual_whitespace` (`toggle_virtual_whitespace` flips it for all files), a code line's leading blanks take no space and the text starts at the column the auto-indenter would choose. Saving a code file with `automatically_indent_text_on_save` reindents it. Typing layout punctuation or Return in code reindents the touched lines. The break scoring does not yet use nesting depth, so continuation rows of long calls can differ from the reference editor.

## Code commands

Tab cycles matching words from the current file and other open buffers. Ctrl+Shift+Tab filters the candidates in a menu. Ctrl+J opens the 19 built-in snippets. Shift+Tab indents the current line, Ctrl+Tab indents the selected lines and `auto_indent_whole_file` handles a buffer. The current rules use braces, parentheses, brackets and preprocessor tokens. Complex C++ continuations still need comparison with the reference editor.

Alt+LeftBracket selects the surrounding scope. Add Shift to choose the outermost scope. Alt+Minus removes the selected brace pair. Strings and comments do not participate in delimiter matching. Commands for scope, parenthesis, cursor-line and whitespace highlighting are available from Alt+X.

## Search and navigation

Ctrl+Shift+F searches for a word in editable buffers. Alt+F searches for a substring with ASCII case folding. Ctrl+Shift+T uses the identifier at the cursor. Results appear in `*search*` in the next pane. Alt+Shift+M, Alt+N and Alt+Shift+N visit the first, next and previous results. The development build limits result lists to 50,000 matches or approximately 32 MiB of output.

Use Ctrl+Shift+I for the current file’s functions and declarations. Run `jump_to_definition` to filter definitions across indexed files. Ctrl+Shift+Period filters the active jump list. Return on a read-only result opens its target in the next panel and Shift+Return uses the same panel. Search and compiler locations in open buffers follow edits, undo and redo.

## Themes

Use `Alt+X` and `theme_lister` to filter loaded themes and inspect color swatches. The first matching theme in the user, data and shipped directories wins. The active theme and its adjacent `ui.frag` and `post.frag` are watched for changes. An invalid theme keeps the previous colors. A shader that fails to compile falls back to the standard renderer for its pass. Diagnostics go to `*messages*`. The development build reads regular theme and shader files up to 4 MiB each. Only load trusted shader sources.

## Projects and builds

Use `Alt+X` and `load_project` to discover a version-2 project. The first project command prompts for approval. Press Y to allow commands from that project until it is reloaded. Use `Alt+Shift+X` to select a command or use the project's F keys. Use `Alt+M` for an independent build script or Makefile search. `Alt+Shift+M` jumps to the first diagnostic, and `Alt+N` and `Alt+Shift+N` step through diagnostics. The development build stops a runaway command after 64 MiB of captured output or roughly one million lines. Starting another command stops the running one. A stopped command receives SIGTERM, and its process group receives SIGKILL if it is still running two seconds later. On exit the editor allows half a second before SIGKILL. Inside Flatpak, commands run on the host through `flatpak-spawn --host` in the project directory. Set `FIVEED_HOST_COMMANDS=0` to run them in the sandbox or `FIVEED_HOST_COMMANDS=1` to force host execution.

Run `project_reprint` to rewrite the loaded `project.5ed` in the latest project-file version through its buffer, so the change can be undone. Comments, unknown keys and other platforms' entries are dropped. The rewrite follows your own link to the real file and refuses a file that changed since it was loaded, a link owned by another user and a file or folder that other users can change.

The command list shares the existing metadata during migration. A listed command can still be unavailable. Unported actions display an explicit message. Tracking a command and implementing its behavior are separate checks.

## Terminal and agent panes

Use `Alt+A` to run a configured agent. The Rust build reads agent definitions from the startup configuration. Each session gets its own pane, split to the right of the active pane, so several agents are visible at once. Opening a session that is already shown focuses its pane. A session whose pane was closed keeps running and returns in a new pane when opened again. At most eight sessions run at once. `Ctrl+,` switches focus, `Ctrl+Shift+F` toggles follow mode, and `Ctrl+Shift+W` ends the focused session and closes its pane. Ctrl+Shift+C copies the screen to the Wayland clipboard and Ctrl+Shift+V pastes text into the terminal.

The PTY feeds a Rust port of the C++ terminal emulator. It runs the C++ test cases and recorded program streams from `src/base/tests`, so both implementations share one golden file and the tmux-checked streams. A program that asks for the mouse gets clicks, drags, releases and wheel steps in the classic, UTF-8, urxvt and SGR encodings; hold Shift to bypass it. Dragging in a pane selects text, a double click selects a word and a triple click a line, and dragging after either extends by word or line. Dragging above or below the pane scrolls one line per mouse move. With Shift held, a program that asks for the mouse can still be selected. The selection follows its lines into the scrollback, and typing, pasting or a change of width or screen drops it. Ctrl+Shift+C copies the selection, or the screen when nothing is selected. Follow mode tracks already open files under a running agent’s working directory. Attribution uses the most recent output and is approximate. The real buffer reloads in one undoable edit. A disposable copy replays changes of up to 64 KiB in buffers of up to 1 MiB when the changed bytes are UTF-8. Other reloads skip playback.

Set `agent_open_touched_files = true` to open text files that an agent finishes writing or moves into place under its working directory. Dot directories, `node_modules` and `__pycache__` are not watched, and at most 4096 directories are. Only regular files up to 2 MiB with no NUL byte in the first 8 KiB open, and names starting with `.` or ending with `~` are skipped. A file opens as a buffer without taking a pane, and `*messages*` names it. Each session opens at most 32 files and never reopens one it opened before. With follow mode on, the editor pane shows the new file at its start without playback.

## Git panel

Open the current repository with `Alt+G`. Use `1` through `5` to choose a list, `/` to filter it and `?` for help. Press Space to toggle a file or Enter to stage lines and hunks. Press `c` to commit the index. Tab switches between the summary and description. Use Ctrl+Enter to submit. The draft stays open if Git rejects the commit. Use `Ctrl+,` to return to editing and `q` to close the panel.

`[` and `]` switch a box between lists: Files and Submodules, and Branches, Remotes, Tags and Worktrees. In Commits, Space checks out a commit, `r` rewords, `d`, `s` and `f` drop, squash and fix up, `e` stops a rebase there, Ctrl+K and Ctrl+J move a commit, `F` fixes up from the index, `g` resets, `t` reverts, `C` and `V` cherry-pick, Enter lists the files of a commit and `z` undoes the last branch move. Set `git_panel_graph = false` to hide the graph. `m` continues, aborts or skips a merge, rebase, cherry-pick or revert, `d` discards a file, `i` ignores it, `x` opens a menu of the current list's commands and `L` shows the command log. Escape cancels a running fetch, pull or push. `-` goes up from a submodule to its superproject.

The Rust build invokes the installed Git directly. Repository hooks and filters can run with your permissions. Only open trusted repositories. The panel disables terminal prompts, external diffs, text conversion and the filesystem monitor. It caps diff output at 2 MiB and cancels obsolete reads when the selection changes.

## Verification

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
cmake -S . -B build -DFIVEED_EDITOR=cpp
cmake --build build --target wl_keys
scripts/smoke-rust.sh target/release/5ed-rs build/wl_keys
```

The smoke test needs Sway, wl-clipboard, grim and a working software OpenGL driver. It runs under a private home directory. The config tests compare parse trees with the existing golden files. The lexer test reproduces the C++ test's chunk schedule, edge inputs and 150,000 seeded inputs. Review intentional changes to shared fixtures against both implementations.

### Build packages

`FIVEED_EDITOR` selects the editor the CMake build installs and packages. The default is `rust`, and the release workflow collects the Rust packages. `FIVEED_EDITOR=cpp` or `--editor cpp` selects the legacy C++ editor. The Rust build needs the same development packages as the C++ one, because CMake still configures both, and a Rust toolchain. Run these commands from the repository. The rustup proxy picks the toolchain from `rust-toolchain.toml`.

```sh
scripts/package.sh deb dist
scripts/package.sh tar dist
scripts/package.sh rpm dist
scripts/check-package.sh dist/*.deb
scripts/check-package.sh --install dist/*.tar.gz
scripts/smoke-package.sh /usr/bin/5ed
```

CMake runs `cargo build --release --locked -p fiveed-app` into `cargo-target` in the build directory and installs the result as `5ed` beside `ship_files`, so `/usr/bin/5ed` and the asset lookup work as for the C++ editor. Set `CARGO` to use a particular cargo. The package version comes from the workspace `Cargo.toml`, which is the only place the release version is written: the release workflow reads it from there and compares it with the tag. `--version` and the tarball name keep it as written (`5ed-2.0.0-linux-x86_64.tar.gz`), and DEB and RPM metadata write a pre-release such as `2.0.0-dev` as `2.0.0~dev`, which sorts before `2.0.0`.

The Rust editor opens `libwayland-client.so.0`, `libwayland-egl.so.1`, `libxkbcommon.so.0` and `libEGL.so.1` at run time, so `ldd`, dpkg-shlibdeps and rpm cannot see them. The DEB lists `libwayland-client0`, `libwayland-egl1`, `libxkbcommon0` and `libegl1`, and the RPM requires the matching sonames. Packages build FreeType from source and link it statically (the `bundled-freetype` feature), because freetype-sys needs FreeType 2.13.2 and Ubuntu 22.04, Debian 12 and AlmaLinux 9 ship older versions. The C library and zlib are linked and found automatically. The editor does not need `libwayland-cursor` or `libOpenGL`: it reads cursor themes itself and loads OpenGL through EGL. For the Rust packages `scripts/check-package.sh --install` also checks that `ldconfig -p` lists the four opened libraries.

The Flatpak manifest `packaging/flatpak/io.github.colorlesspilgrimage.FiveEd.yml` builds the Rust editor. `io.github.colorlesspilgrimage.FiveEd.cpp.yml` builds the legacy C++ one with the same application id and permissions, so install one or the other. It builds with the `rust-stable` SDK extension and has no network access. `packaging/flatpak/cargo-sources.json` lists every crate in `Cargo.lock` for flatpak-builder to download. After a change to `Cargo.lock`, run `scripts/update-flatpak-cargo-sources.sh` with `FLATPAK_CARGO_GENERATOR` set to `flatpak-cargo-generator.py` from [flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools) and commit the result. The `flatpak` CI job fails when the file is out of date.

### Release

The release workflow runs when a `v*` tag is pushed. It also has a manual "Run workflow" button for a place where tags cannot be pushed. Give it the tag (`v2.0.0`, which must equal `v` and the version in the workspace `Cargo.toml`) and the commit to release, as a full or short SHA. The workflow resolves the commit, builds the packages from it, creates the tag at that commit through the API (or accepts an existing tag only when it already points at that commit), and leaves a draft release for you to publish. It never publishes, and it fails when the release is already published. A tag created this way does not start a second run. The legacy `*-cpp` package jobs are skipped for a manual run, as they are for a tag.

### Benchmarks

Run both release binaries on the same machine with the same inputs. For example, these commands measure startup and the 50-file workload. Unset `FIVEED_BENCH_SCENES` for the full suite.

```sh
export FIVEED_BENCH_SCENES="startup idle_files"
scripts/bench-reference.sh build cpp.tsv
scripts/bench-rust.sh target/release/5ed-rs build/wl_keys rust.tsv
scripts/bench.sh --compare cpp.tsv rust.tsv
```

The Rust wrapper stages the executable and assets in a temporary directory. The optional `FIVEED_BENCH` log needs a new path. It records up to 262,144 presented frames, then counts dropped records. Rust step time includes event handling, polling and UI preparation. Draw time includes the final renderer flush, post-processing and buffer swap. The editors schedule frames differently, so review frame counts alongside percentiles and elapsed times.

Run `scripts/bench-reference.sh <release-build-dir> <output.tsv>` in a full Git checkout. The script extracts the original input files from the revision in `tests/reference/revision` into a temporary directory. The harness expects a binary named `5ed`, a `wl_keys` helper and the frame log format selected by `FIVEED_BENCH`. The included C++ measurements are the medians of five development runs on software GL. Those historical results exclude the code-tree settle time because the scene timed out after 120 seconds. New runs must finish without timeouts. Use `scripts/bench-median.py run{1..5}.tsv` for each editor and `scripts/bench.sh --compare cpp.tsv rust.tsv` to compare the medians. Both steps require matching metrics, units and workload sizes. For cutover, use five fresh paired runs on identical hardware. Compare median startup, large-file open, p95 editing and scrolling latency, search, replacement, peak RSS and Git latency within 10%. Require at least 90% terminal throughput and no sustained idle CPU or memory growth.

### Cutover paired runs

The cutover comparison is recorded in `tests/reference/cutover/`: five raw runs per editor, the per-editor medians and the `bench.sh --compare` output. Both editors were release builds of 2.0.0 (`f2ab9d3`) run on one host in headless Sway with software GL (llvmpipe) and the pixman compositor renderer, twelve scenes per run, alternating the editors. The `code_tree` scene is excluded: the C++ editor's index settle exceeds the harness's 120-second idle cap, so its run fails there; the historical reference above excluded the same scene's settle time for the same reason, and no cutover criterion metric reads it.

Every criterion metric passes. Median startup is 0.80x (first frame) and 0.87x (settled). The large-file open settles at 0.99x with a 0.51x draw p95. P95 editing latency is 0.02x: the 136 ms C++ step stall is gone. P95 scrolling latency is 0.88x with a 0.03x step max, search step p95 is 0.03x, and the Git panel settles immediately with 0.16x and 0.11x step p95s on open and browse. Peak RSS stays within 10% in every scene and is 0.84x on the large file. Terminal throughput is 1.00x: both editors print the 20 MiB output in 3638 ms. Idle CPU is flat at 1 ms per second with no memory growth. The one trade-off is per-frame draw time under software GL, 8-30% higher on four scenes, while the Rust editor schedules 2-8x fewer frames for the same input; the input step time, which the stalls were about, is better in every scene.

Keep the legacy executable available until all application, input, screenshot, safety, performance and package checks pass. Switch directly to the Rust build once verified. Retain the last C++ release for rollback and keep the fixtures and attribution after removing the old implementation.

## Rollback

Release 1.1.0 is the last C++ release and stays the rollback: its packages remain on the releases page, and the C++ sources and `src/base/5ed_version.h` (still 1.1.0) stay in the tree. To build the legacy C++ editor from the current tree, configure CMake with `-DFIVEED_EDITOR=cpp`, or run `scripts/package.sh --editor cpp deb dist` and `scripts/check-package.sh --editor cpp dist/*.deb`. Both editors read the same configuration files, so a rollback needs no settings change.
