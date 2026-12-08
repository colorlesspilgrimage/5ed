# Roadmap

Status: 5ed 0.1.0 builds and runs on x86-64 Linux (X11/GLX, GCC, CMake). Done: items 1 to 5, 7 and 9, most of 8 and of 10. Open: Wayland (6), the rest of quality (8) and documentation (10), then a performance pass (13) and a theming engine (14). See `git log`. `SHRINK_PLAN.md` has the numbers and the history of the code size cut.

Items are roughly in the order intended. Each should leave the tree building and the editor launching.

## How to build and test

    cmake -S . -B build                      # Debug by default; -DCMAKE_BUILD_TYPE=Release for -O3 with IPO
    cmake --build build -j
    cmake --build build --target build-tests # the test programs are not built by default
    ctest --test-dir build --output-on-failure

- `-DFIVEED_SANITIZE=ON` builds with AddressSanitizer and UndefinedBehaviorSanitizer (use Debug). `-DFIVEED_GUI=OFF` configures without X11, OpenGL and FreeType and builds only the headless tests.
- A Release build also needs `scripts/check-release-link.sh <source-dir> <build-dir>` to pass: the IPO link prints no symbol-type warning.
- `scripts/compare-screens.sh <old-build-dir> <new-build-dir> [out-dir]` compares screenshots of two builds (local only, needs `xvfb-run` and ImageMagick). See `SHRINK_PLAN.md`, Safety net.
- After a wanted change of a golden file: `FIVEED_GOLDEN_UPDATE=1 scripts/test-golden.sh . <build-dir>`, then review the diff.

## 1. Finish the Linux-only cleanup (done)

- 5ed is Linux x86-64 only (GCC, X11/GLX). Other platform code is gone.

## 2. Unify the base layer (done)

- `src/5ed.cpp` is the only source of `5ed`. It includes the base layer (`base/5ed_base.cpp`), the platform layer, core and custom, in that order. Each layer defines before the next one uses it, so there are no prototype headers for the layers before it. The test programs are one translation unit each as well.

## 3. Remove the `.so` split (done)

- The build writes one executable, `build/5ed`, and copies `ship_files/` (fonts, themes, default config and bindings) beside it.
- There is no `.so` split, no `custom_api` or `system_api` vtable, no `system_load_library` and no plugin path. Customisation is an edit of `src/custom/` and a rebuild.
- Release uses IPO. The OpenGL entry points are static pointers named `fiveed_*`, so the IPO link prints no symbol-type warning (item 6).

## 4. Simplify generated code (done)

- Command metadata is the checked-in list `src/custom/5ed_command_list.h`, one `COMMAND` line per command. `scripts/check-commands.sh` (`check-commands`) checks it against the command definitions and against the golden list `src/custom/tests/golden/commands.txt`. Family macros (such as `MOVE_LINES_COMMAND`) are read by the check. Managed IDs are in `src/custom/5ed_managed_ids.h`.
- No generator runs in the build. The API generators, the lexer generator, the keycode generator and the docs system are removed. Command descriptions show in the `command_lister`.
- The C++ lexer is hand-written: `src/base/5ed_lexer_cpp.cpp` and `.h`. It keeps the quirks of the old generated lexer (listed at the top of the file). `test_lexer_golden` (ctest `lexer-golden`) checks token digests of a frozen corpus (`src/base/tests/lexer_data/`, do not edit) and seeded fuzz inputs.
- Removed features (owner decision, listed in `SHRINK_PLAN.md`): the self profiler, the log graph, project script generation (`setup_new_project`, `setup_build_sh`), the `miblo_*` and example commands, the tutorial, audio, the custom X11 error box and the XSETTINGS DPI probe. A user `bindings.5ed` that names a removed command shows the "Invalid command" error for that line. 239 commands remain.
- A fatal startup error prints `Fatal Error: <text>` to stderr and ends with status 1.

## 5. Configuration (done)

- One parser path (`def_config_from_text`) and one grammar (`src/custom/5ed_config.h`) for `config.5ed`, `bindings.5ed`, themes and `project.5ed`. `project.5ed` needs `version(2);`. A project with `version(0)`, `version(1)` or no version prints an error and loads nothing.
- Search order: project directory, config directory, data directory, binary directory. The config directory is `$XDG_CONFIG_HOME/5ed` when that value starts with `/`, else `$HOME/.config/5ed`. The data directory is `$XDG_DATA_HOME/5ed` when that value starts with `/`, else `$HOME/.local/share/5ed`. `$HOME` counts only when it starts with `/`. 5ed does not read `~/.5ed/`. `-U <dir>` replaces the config directory only.
- `.5ed` strings escape `\`, `"`, newline, tab and NUL, and `project_reprint` uses the same escapes.
- A compound can be 64 levels deep and a file can hold 65536 values. These limits stop a hostile `project.5ed` (for example `a = { a };`).
- `fkey_command` keeps `,` between `.F1` and `.F2`: the grammar needs `,` between compound elements.
- The config keys `default_flags_sh` and `default_compiler_sh` were removed from `ship_files/config.5ed`; nothing read them.

## 6. Platform and rendering (partly done)

- The context is OpenGL 3.3 core (`src/platform/opengl/5ed_opengl_context.h`). The loader is `src/platform/opengl/5ed_opengl_load.h`. Each pointer name starts with `fiveed_`, so it is not the OpenGL name.
- Link libraries: libX11, libXfixes (clipboard change event), libGL, libfreetype, libm, libstdc++, libgcc_s, libc. There is no librt, no fontconfig, no libdl and no ALSA.
- Wayland: design in `WAYLAND_PLAN.md`; stage 3 (window, EGL, keyboard, pointer) is in the tree behind the CMake option `FIVEED_WAYLAND` (off by default; the default build is unchanged).
- The window seam is complete (plan stages 0 and 1). `linux_5ed.cpp` declares the `window_*` functions (`window_init`, `window_event_fd`, `window_has_pending_events`, `window_handle_events`, `window_clipboard_needs_poll`, `window_request_clipboard`, `window_set_title`, `window_set_cursor`, `window_show_cursor`, `window_swap_buffers`, `window_get_scale`, `window_set_fullscreen`, `window_is_fullscreen`). `src/platform/linux/linux_5ed_x11.cpp` defines them and holds every Xlib, XKB, XIM, XFixes and GLX call and the `X11_Vars` struct (`x11vars`). The X11 and GLX headers are still included at the top of `linux_5ed.cpp`, because the OpenGL loader and the failure cleanup need the GLX types. The build is still one translation unit. No user-visible change.
- Plan stage 2 (neutral input layer) is done in part. `src/platform/linux/linux_5ed_keysym.cpp` has no display call: `keysym_table_build` (the key symbol to `Key_Code` table, by language or physical), `keysym_find`, `keysym_resolve` (the Shift symbol and the extra codes) and `keycode_from_key_name` (the XKB position names). The X11 backend finds the symbols and key names of the hardware keys and calls them. `test_keysym` (`ctest` name `keysym`, 367 checks) tests them without a display. The two key code tables held 255 entries, one short for key code 255 (a read past the end, found by the sanitizer build); they hold 256 now. Not done: xkbcommon in the X11 backend (the option in the plan); the Wayland backend will use the same functions with xkbcommon symbols.
- Plan stage 3 is done (`FIVEED_WAYLAND=ON`): `src/platform/linux/linux_5ed_wayland.cpp` (registry, `xdg_toplevel`, an EGL 3.3 core context, keyboard, pointer, key repeat) and `linux_5ed_xkb.cpp` (the key tables from an xkbcommon keymap, tested by `test_xkb`, `ctest` name `xkb`). The backend is chosen at start in `window_init`: `FIVEED_BACKEND=wayland|x11`, else Wayland when `WAYLAND_DISPLAY` is set, with X11 as the fallback. `scripts/smoke-wayland.sh` (`ctest` name `wayland-smoke`) runs 5ed in headless weston and checks configure, buffer attach and commit; a CI job builds and tests with the option on. Headless weston has no input device, so keyboard and pointer are not tested in a real compositor yet.
- Remaining: plan stages 4 and 5 (clipboard, cursor shapes, scale, text-input, decorations).

## 7. Remove audio (done)

- All audio code is removed (no ALSA, no `dlopen`, no audio API, no audio thread). A user `bindings.5ed` that names one of the removed example music commands shows the "Invalid command" error.

## 8. Quality (mostly done)

- CI: `.github/workflows/ci.yml` builds Debug and Release with the system GCC on Ubuntu 24.04 and runs `ctest` in both. Release also runs `scripts/check-release-link.sh`. A third job builds Debug with `-DFIVEED_SANITIZE=ON` and runs `ctest`.
- `ctest -N` lists the tests: the check scripts and their tests (`check-commands`, `check-docs`, `check-structure`, `check-security`, `check-opengl`), `project-file`, `command-line`, `keysym`, `buffer-undo`, `api`, `code-index`, `lexer`, `lexer-golden`, `layout-lookup`, `table`, `date-time`, `escapes`, `icon`, `opengl-context`, `glx-fail`, `golden` and `gui-smoke`.
- `golden` (`scripts/test-golden.sh`) compares headless dumps of the shipped bindings, config, themes and `project.5ed` with `src/custom/tests/golden/`.
- `gui-smoke` (`scripts/smoke-gui.sh <build-dir>`) runs the real `5ed` in `xvfb-run` and sends keys with `xtest_keys` (XTEST, no `xdotool`). It opens a file, types and saves, runs `duplicate_line` from the command lister, loads this repo's `project.5ed`, checks the reload of a changed file, an agent pane and follow mode, builds and jumps with `Alt+M` and `Alt+Shift+M`, selects with `Shift+Right` in notepad-like mode, ends with `Alt+F4` (status 0), and checks the fatal error line and status 1 for a binary without fonts. It needs `xvfb-run`, `libxtst-dev` and Mesa software GL, and exits 77 (skipped) without `xvfb-run` or `xtest_keys`.
- The build uses `-Wall -Wextra` and `-Wunused-function` is on. No `-Wno` flag remains. `-Wno-write-strings` (string literals passed to `char*`, about 1,270 sites) is gone: string parameters and string tables are `const char*`. `-Wno-unused-parameter` (108 sites) and `-Wno-missing-field-initializers` (7 sites) are gone too: the parameters are unnamed (`/*name*/`), `CUSTOM_COMMAND_SIG` and `HOOK_SIG` mark `app` as unused, and the partial initialisers are `{}` then assigned.
- The sanitizer build (`-DFIVEED_SANITIZE=ON`) passes ctest, `check-security` and the GUI smoke test. The test programs leak their arenas, so ctest sets `detect_leaks=0` for them. The leak check on `5ed` itself ran: the sanitizer build with `ASAN_OPTIONS=detect_leaks=1:log_path=<dir>` runs the whole GUI smoke test (52 checks, every run ends with `Alt+F4` or a fatal error) and writes no leak report. The check sees only memory that nothing points to at exit; the editor keeps its models in globals and never frees them, so growth during a long session is a question for the performance pass (item 13: resident size in `scripts/bench.sh`).
- `cmake --install build --prefix <dir>` writes `lib/5ed/` (executable plus `ship_files`), `bin/5ed` (symbolic link), `share/applications/5ed.desktop` and `share/icons/hicolor/48x48/apps/5ed.png`. 5ed finds its runtime files beside the real path of the binary (`/proc/self/exe`), so the binary stays in `lib/5ed/`. DESTDIR works. There is no MIME install. The window icon is `packaging/5ed.png` (48x48 RGBA, saved with uncompressed pixels); CMake writes the icon array from it.
- The buffer test (`test_buffer_undo`) has a `View` (a fake fixed-width face and layout function, no fonts). It checks the cursor, the mark and the scroll lines after single edits and batches against a reference, and the line starts after every pair of ordered edits on a small text. The test found a bug in `buffer_remeasure_starts` (see item 8's fixes below).
- Fixed: `buffer_remeasure_starts` moved the line starts of a batch in one order. A batch whose edits removed lines (a negative shift) overwrote starts it had not moved yet, so the line starts were wrong after the batch. The moves that go to lower indices now run in the order of the edits, the others in the reverse order.
- Remaining: tests for the layout code of the custom layer and the rest of the view code (scrolling, `view_move_view_to_cursor`).
- Fixed, and each changes what a user sees: the code now reads `use_comment_keywords`, the key the shipped `config.5ed` already had, so `NOTE` and `TODO` in comments are highlighted by default (the old spelling `use_comment_keyword` still works); the unused `-L` option and its flag are gone (`-L` is still accepted and ignored); `default_compiler_sh` and `default_flags_sh` are gone from the shipped `config.5ed` (golden `config.txt`: two assignments fewer).

## 9. Housekeeping (done)

- `FCODER_*` include guards are `FIVEED_*`. `FCODER_TRANSITION_TO` stays in `scripts/check-structure.sh` (a removed-macro check) and in `UPSTREAM_CHANGES.txt` (history, the 4coder changelog linked from `README.md`).
- The tutorial is removed. Documentation replaces it (item 10).
- `ship_files/themes` stays. The `LICENSE` file has a `Copyright (c) 2026 5ed contributors` line and keeps the line for Allen Webster, as MIT requires.

## 10. Documentation (done)

- `docs/` holds the user documentation: `README.md` (index), `getting-started.md`, `using.md`, `config.md`, `bindings.md`, `themes.md`, `projects.md`, and the generated `keys.md` and `commands.md`. The tutorial it replaces is gone. The root `README.md` links to it.
- `scripts/gen-docs.sh` writes `keys.md` (from `ship_files/bindings.5ed`) and `commands.md` (from `src/custom/5ed_command_list.h`). The test `check-docs` regenerates both and fails on a difference. It also checks that every key of `ship_files/config.5ed` is in `docs/config.md`, that every command or setting name in the hand-written pages exists, and that relative links resolve. `scripts/test-check-docs.sh` tests that script. `check-structure` no longer forbids a top-level `docs/`.
- Done: the descriptions in `5ed_command_list.h` that were wrong or terse are rewritten (typos, the `project_command_F1` to `F16` texts, the startup, exit and input hooks, the `_skip_whitespace` seeks); more can follow. To reword one, change the golden line in `commands.txt` in the same change.
- Done: `buffers-and-jumps.md` (the special buffers, the jump formats, the jump list and a worked build-and-jump example that the GUI smoke test also runs), `notepad-mode.md` (checked by the smoke test) and `code-index.md`. `check-docs` now checks the names in these pages and in `agents.md` too.
- Found while writing them: `treat_as_code` lists `.cs`, `.java`, `.rs`, `.glsl`, `.m` and `.mm`, but only `.cpp`, `.h`, `.c`, `.hpp` and `.cc` get the lexer, the code keys and the index (the lexer is C++ only). `config.md` says so. The shipped value is unchanged.
- `agents.md` documents the agent panes, the reload and the follow mode.

## 11. Agent panes (done)

- `Alt+A` (`agent_open`) lists the agents of `config.5ed` and opens one in a pane; `agent_open_1` to `agent_open_4` skip the list. The pane, the reload and the follow mode are documented in `docs/agents.md`.
- Goal: a user opens a pane that runs their agent tool (Codex, Claude Code, or any command) and watches it edit their code in the editor pane as it works.
- The tool runs as an ordinary child process. 5ed does not speak an agent protocol. A structured protocol is a later question.
- Agents are configured in `config.5ed` only. `project.5ed` is not read for them: the hot directory can be an untrusted checkout, so it must not start a program.
- The parts: `src/base/5ed_term.cpp` (the emulator, no I/O), `src/platform/linux/linux_5ed_pty.cpp` (`system_pty_*`: pty, fork, epoll, pidfd), `src/custom/5ed_agent.cpp` (sessions, config, drawing, input, follow mode, commands). A pane is a buffer `*agent: NAME*` with no text: `default_render_caller` draws the screen in its place and `default_view_input_handler` sends the keys to the program. `keys_agent` holds the chords that stay with 5ed.
- Stage 1, terminal pane (done): a program on a pty, drawn in a pane, with the cursor movement, SGR colours, the alternate screen, scroll regions, scrollback, key encoding, bracketed paste and resize that full-screen tools need.
- Stage 2, live files (done): `buffer_reload_from_disk` (core API) replaces the text of a buffer with the text of its file as one edit, so one undo restores the old text, and it keeps the cursor and scroll as far as the change allows. `default_file_externally_modified` calls it for a buffer with no unsaved edits when `reload_changed_files` is true. A buffer with unsaved edits is never overwritten: a message says so, and the `reload_from_disk` command takes the disk text when the user wants it.
- Decision: the existing file-change thread polls the modification time of every open file each 250 ms (the poll count follows the number of files), instead of `inotify`. It is simpler, it has no watch limit, and it covers a file that is replaced by a rename. It costs one `stat` per open file each round.
- Stage 3, watching (done in part): a reloaded buffer fades the changed range for 1.5 s. Follow mode (`agent_follow_edits`, `agent_follow_toggle`, Control+Shift+F in the pane) shows the file the agent changed last, at the change; it is off by default, and a key or a click in an editor panel turns it off.
- Stage 4, touched files (done): `agent_open_touched_files` (off by default) opens each text file that appears or is rewritten under the agent's directory, in a background buffer, so the tabs show what it touched. `src/platform/linux/linux_5ed_dirwatch.cpp` (`system_dirwatch_*`) is a recursive `inotify` watch in the main `epoll`, with a limit of 4096 directories. Dot directories, `node_modules` and `__pycache__` are skipped. Decision: this uses `inotify` because it must see files that nobody has open yet, where the reload poll only looks at open files.
- Stage 5, mouse (done): the emulator tracks modes 1000/1002/1003 and the encodings 1005/1006/1015, and `term_encode_mouse` builds the report. The pane sends clicks, drags, motion and the wheel to the program when it asks for them, and Shift bypasses that, as in xterm. Without reporting, a left click selects text (double click a word, triple click a line, drag a range, with autoscroll at the edges) and Control+Shift+C (`agent_copy_screen`) copies the selection, or the screen when nothing is selected. The selection uses stable line ids, so it follows the text into the scrollback. The middle button is now delivered to the core, and a press and release in the same step now give both events.
- Reflow (done): a resize to another width lays the main screen and its scrollback out again (`term_reflow_main` in `src/base/5ed_term.cpp`). A row that an automatic wrap ended is marked `TermAttr_Wrapped` on its last cell, and the rows that carry the mark form one line. The cursor stays on its character, with the pending wrap at the end of a full row; a wide character that does not fit moves to the next row. The alternate screen is cut as before. Copying a selection joins wrapped rows without a line break and keeps the spaces at the edge. A resize that only changes the height works as before. 9 golden cases and a selection test cover it; the fuzz test resizes at random.
- Tests: `term` (68 golden cases fed whole and byte by byte, key encoding, replies, a seeded fuzz with invariants, and 8 recorded streams of vim, less, nano, top and ls whose expected screens come from tmux, in `src/base/tests/term_streams/`), `pty` (`src/platform/linux/tests/5ed_pty_test.cpp`), `reload` (`src/core/tests/5ed_reload_test.cpp`), `dirwatch` (`src/platform/linux/tests/5ed_dirwatch_test.cpp`), and a fake agent in `scripts/smoke-gui.sh` that edits a file under `xvfb-run` and checks the reload, the unsaved case, follow mode, touched files, mouse reports (with and without Shift) and selection.
- The agent runs with the user's permissions, as any terminal program would. 5ed does not sandbox it and does not grant it extra access.
- Open questions: whether to share the emulator code with a later general terminal command.

## 12. Git panel, modelled on LazyGit (done)

- Goal: `Alt+G` (`git_open`) opens a git panel for the repository of the project directory (or of the active buffer's file). It looks and works like LazyGit: a column of stacked boxes on the left (Status, Files, Branches, Commits, Stash), a main box on the right that shows the diff or log of the selected line, and a bar at the bottom with the keys of the focused box. The keys are LazyGit's (`j`/`k`, `space` to stage, `c` to commit, `d` to discard, `enter` to go into a box, `?` for the key list), so a LazyGit user needs no new habits.
- Not a terminal: the panel is drawn by 5ed, the way the agent pane is. A pane is a buffer `*git*` with no text. `default_render_caller` draws the boxes in its place and `default_view_input_handler` sends the keys to the panel. This keeps the editor's fonts, theme colours, mouse and clipboard. (Running the real `lazygit` is already possible: put it in `agents` in `config.5ed`.)
- Decision: 5ed runs the `git` program and reads its machine formats (`status --porcelain=v2 -z`, `for-each-ref`, `log` with a format string, `stash list`, `diff`). It does not link libgit2: git's own behaviour (hooks, config, attributes, signing, worktrees, rebase) is then the same as in the user's shell, and there is no dependency to build. Every command that changes something is shown in a command log at the bottom, as LazyGit does.
- Decision: git runs with `LC_ALL=C`, `GIT_TERMINAL_PROMPT=0` and no standard input, so a command can never wait for a prompt. Read commands also set `GIT_OPTIONAL_LOCKS=0`, so the panel does not fight a build or a second git over `index.lock`. Output is bounded. A command that needs a password or an editor (push over https, `commit` without `-m`) reports the failure in the command log. 5ed never stores a credential.
- The runner is `system_run_capture` in `src/platform/linux/linux_5ed_run.cpp` (fork, exec, a pipe, `poll` with a timeout, kill on timeout), tested alone. The first version runs a command in the main thread with a short time limit; a command that is slow (a big status, a fetch) moves to a worker with the async task system in a later stage, so the panel never blocks the editor.
- The parts: `src/custom/5ed_git.cpp` (the model and the parsers, no drawing, tested against real repositories in a temporary directory), `src/custom/5ed_git_ui.cpp` (drawing and keys), the `git_*` commands and a `keys_git` map. The state is rebuilt from git after every command, and when the files change on disk (the file-change thread), so the panel never shows state it made up.
- Stage 1, read only: the runner, the parsers, the layout, focus (`tab`, `1` to `5`, `[` and `]`), the cursor in each box, and the main box with the coloured diff of the selected file, the log of the selected branch, or the diff of the selected commit and stash. `r` refreshes. `q` or `Escape` closes the panel. `enter` on a file opens it in the editor.
- Stage 2, files and commits (done): stage and unstage (`space`, `a` for all), discard with a confirmation (`d`), ignore (`i`), commit with a summary and description box (`c`; the message goes in on standard input), amend (`A`), `e` to open a file, the list of files in a commit (`Enter` on a commit), a command log under the main box, and a yes or no box for the commands that cannot be undone. Not done from LazyGit's file box: the file tree, `o` (open with the system), and a commit with an editor (`C`). They can come with stage 5.
- Stage 3, branches and remotes **(done)**: checkout (`space`), new branch (`n`), rename (`R`), delete (`d`), merge (`M`), rebase onto (`r`), the ahead and behind counts, fetch (`f`), pull (`p`), push (`P`), set upstream, remote branches, tags, and a conflict view (the files with conflicts are marked, `enter` opens the file at the first marker). Fetch, pull and push run on a thread (`system_run_start`), one at a time. `[` and `]` change the list in the branches box (branches, remotes, tags), so they no longer move between boxes there. `m` continues, aborts or skips an unfinished merge, rebase, cherry-pick or revert. Not done: delete of a remote tag, upstream change (`u`), and the force push of a branch other than the current one.
- Stage 4, history **(done)**: reset (soft, mixed, hard), revert, cherry-pick (copy `C`, paste `V`), checkout a commit, reword, edit, squash, fixup, drop and move through an interactive rebase (`GIT_SEQUENCE_EDITOR` is a small script written for the run, so no editor opens), stash push, apply, pop and drop, `z` to undo with the reflog, and the commit graph in the log. Not done: the graph in the commits box itself (the branch log on the right has it), `ctrl+j` and `ctrl+k` for several commits at once, and a rebase through merge commits.
- Stage 5, the rest of LazyGit that matters **(done)**: stage by hunk and by line (a staging view on `enter` in a file, applied with `git apply --cached`), a menu of the commands of a box (`x`), and `Enter` on a file opens the staging view (it opened the file before; `e` opens it). The last pieces are in: a real `/` filter that hides the lines that do not match (a filter is kept per box and Escape clears it), the branch graph in the Commits box, the config keys `git_panel_commit_count`, `git_panel_graph` and `git_panel_width_percent`, a Worktrees list in the Branches box (go in, add, remove) and a Submodules list in the Files box (go in, init and update, `-` back up).
- Tests: the parsers and the runner against real repositories in a temporary directory (`git` is on the CI image; the test skips when it is not), golden files for the rendered layout in a fixed size (`scripts/test-golden.sh`), and `gui-smoke` steps that open the panel in a test repository, stage a file with `space` and read the result with `git status`.
- Each stage is its own PR, merged when the six CI jobs are green. Docs go in a new `docs/git.md`, with the key list.

## 13. Performance pass (planned)

- Comes after the git panel (12) and the other open items (the rest of 8 and 10, and Wayland in 6).
- Goal: measure the speed of each feature, then make 5ed faster across the board. Measure first, change second: no change without a number before and after.
- Measure: start up to the first frame, open a large file, scroll, type and undo in a large file, search and the search list, the code index on a large tree, the lexer, the lister filter, a reload from disk, the file-change poll, the agent pane under heavy output (a `cat` of a large file), the git panel on a large repository (status, log, diff), and the draw time of a frame (CPU and GPU). A `scripts/bench.sh` runs them headless where it can and under `xvfb-run` where it cannot, and writes one table, so a run can be compared with the last one.
- Targets are set from the first table: for each feature, what a user can notice (a frame over 16 ms, a key that waits, a start over a second) comes first.
- Known candidates: git commands in the main loop (move them to a worker), the per-frame text layout, the whole-buffer relex, the file-change poll (it stats every open file), the agent pane redraw of unchanged cells.
- Each change stays its own PR with the table in its body. A change that cannot show a gain is dropped.

## 14. Cosmetic improvements: a theming engine (planned)

- Comes after the performance pass (13).
- Goal: a real theming engine. A theme is more than a table of colors: it can set the fonts and their sizes, the box and panel style (borders, padding, rounding, shadows), the look of the cursor, the selection and the scope highlight, the tab and file bars, and the icons, and it can carry shaders.
- Shaders: a theme can name a GLSL fragment shader for a post effect on the finished frame (a CRT scanline, a glow, a blur behind a lister, a vignette) and one for the text and rectangle pass. Shaders are compiled at load. A shader that fails to compile falls back to the plain one and a message names the line. The OpenGL context stays 3.3 core.
- Themes load from the config directory like the present themes, so `.5ed` files stay the format for the color table. The theme gets a version and the old themes keep loading.
- Live reload: a changed theme file or shader is applied without a restart, so a theme can be written while looking at it.
- Animation: eased transitions for the panel focus, the cursor and the fade ranges, driven by the theme.
- Tests: golden files for the theme parse, a compile check of the shipped shaders (`check-opengl` extends to them), screenshot comparison (`scripts/compare-screens.sh`) for the shipped themes.

