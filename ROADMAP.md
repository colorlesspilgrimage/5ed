# Roadmap

Status: 5ed 0.1.0 builds and runs on x86-64 Linux (X11/GLX, GCC, CMake). Done: items 1 to 5, 7 and 9, most of 8 and of 10. Open: Wayland (6), the rest of quality (8) and documentation (10), agent panes (11). See `git log`. `SHRINK_PLAN.md` has the numbers and the history of the code size cut.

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
- The config keys `default_flags_sh` and `default_compiler_sh` stay in `ship_files/config.5ed`. Nothing reads them. Removing them changes the golden `config.txt` assignment count.

## 6. Platform and rendering (partly done)

- The context is OpenGL 3.3 core (`src/platform/opengl/5ed_opengl_context.h`). The loader is `src/platform/opengl/5ed_opengl_load.h`. Each pointer name starts with `fiveed_`, so it is not the OpenGL name.
- Link libraries: libX11, libXfixes (clipboard change event), libGL, libfreetype, libm, libstdc++, libgcc_s, libc. There is no librt, no fontconfig, no libdl and no ALSA.
- Wayland is a design only. See `WAYLAND_PLAN.md`. No Wayland code is in the tree.
- A seam exists: `main` calls `window_has_pending_events`, `window_handle_events`, `window_clipboard_needs_poll`, `window_request_clipboard`, `window_set_title`, `window_set_cursor` and `window_swap_buffers`, defined above `main` in `linux_5ed.cpp`. They hold the only Xlib and GLX calls left in the main loop. Window init, keycode init, epoll init and the `system_*` window functions still call Xlib directly.
- Remaining: plan stage 1 (finish the seam, move X11 into its own file), then stage 2 (keysym-based input).
- Remaining: plan stages 3 to 5 (Wayland window, EGL, text-input, clipboard). They need a real Wayland display to test.

## 7. Remove audio (done)

- All audio code is removed (no ALSA, no `dlopen`, no audio API, no audio thread). A user `bindings.5ed` that names one of the removed example music commands shows the "Invalid command" error.

## 8. Quality (mostly done)

- CI: `.github/workflows/ci.yml` builds Debug and Release with the system GCC on Ubuntu 24.04 and runs `ctest` in both. Release also runs `scripts/check-release-link.sh`. A third job builds Debug with `-DFIVEED_SANITIZE=ON` and runs `ctest`.
- `ctest -N` lists the tests: the check scripts and their tests (`check-commands`, `check-docs`, `check-structure`, `check-security`, `check-opengl`), `project-file`, `command-line`, `buffer-undo`, `api`, `code-index`, `lexer`, `lexer-golden`, `layout-lookup`, `table`, `date-time`, `escapes`, `icon`, `opengl-context`, `glx-fail`, `golden` and `gui-smoke`.
- `golden` (`scripts/test-golden.sh`) compares headless dumps of the shipped bindings, config, themes and `project.5ed` with `src/custom/tests/golden/`.
- `gui-smoke` (`scripts/smoke-gui.sh <build-dir>`) runs the real `5ed` in `xvfb-run` and sends keys with `xtest_keys` (XTEST, no `xdotool`). It opens a file, types and saves, runs `duplicate_line` from the command lister, loads this repo's `project.5ed`, ends with `Alt+F4` (status 0), and checks the fatal error line and status 1 for a binary without fonts. It needs `xvfb-run`, `libxtst-dev` and Mesa software GL, and exits 77 (skipped) without `xvfb-run` or `xtest_keys`.
- The build uses `-Wall -Wextra` and `-Wunused-function` is on. Three `-Wno` flags remain, each bulk noise in inherited code: `-Wno-write-strings` (string literals passed to `char*` parameters, about 1,700 sites; fix: `const char*` parameters), `-Wno-unused-parameter` (callback and `CUSTOM_COMMAND_SIG` signatures, about 200 sites; fix: unnamed parameters or a macro) and `-Wno-missing-field-initializers` (23 sites of `{value}` on a struct with an anonymous union; fix: `{}` then assign).
- The sanitizer build (`-DFIVEED_SANITIZE=ON`) passes ctest, `check-security` and the GUI smoke test. The test programs leak their arenas, so ctest sets `detect_leaks=0` for them. The leak check on `5ed` itself was not run (the editor never frees its models at exit).
- `cmake --install build --prefix <dir>` writes `lib/5ed/` (executable plus `ship_files`), `bin/5ed` (symbolic link), `share/applications/5ed.desktop` and `share/icons/hicolor/48x48/apps/5ed.png`. 5ed finds its runtime files beside the real path of the binary (`/proc/self/exe`), so the binary stays in `lib/5ed/`. DESTDIR works. There is no MIME install. The window icon is `packaging/5ed.png` (48x48 RGBA, saved with uncompressed pixels); CMake writes the icon array from it.
- The buffer test (`test_buffer_undo`) has no `View`. The edit path fixes no cursors or markers there, so cursor and marker tracking has no test yet.
- Remaining: remove the three `-Wno` flags. `-Wno-write-strings` is the largest and can be its own change.
- Remaining: a `View` in the buffer test, so the test covers cursor and marker fixing after an edit.
- Remaining: tests for `buffer_remeasure_starts` with batch edits (`edit_batch`) and for the layout and view code.
- Remaining: the leak check for the editor itself.
- Known, not fixed (each needs the owner's say, because the fix changes what a user sees): the shipped `config.5ed` spells the key `use_comment_keywords`, but the code reads `use_comment_keyword`, so `NOTE` and `TODO` in comments are never highlighted. `-L` on the command line sets a flag that nothing reads. `default_compiler_sh` and `default_flags_sh` in `config.5ed` are read by nothing; removing them changes the golden `config.txt` (`assignments 36` becomes 34).

## 9. Housekeeping (done)

- `FCODER_*` include guards are `FIVEED_*`. `FCODER_TRANSITION_TO` stays in `scripts/check-structure.sh` (a removed-macro check) and in `UPSTREAM_CHANGES.txt` (history, the 4coder changelog linked from `README.md`).
- The tutorial is removed. Documentation replaces it (item 10).
- `ship_files/themes` stays. The `LICENSE` file has a `Copyright (c) 2026 5ed contributors` line and keeps the line for Allen Webster, as MIT requires.

## 10. Documentation (mostly done)

- `docs/` holds the user documentation: `README.md` (index), `getting-started.md`, `using.md`, `config.md`, `bindings.md`, `themes.md`, `projects.md`, and the generated `keys.md` and `commands.md`. The tutorial it replaces is gone. The root `README.md` links to it.
- `scripts/gen-docs.sh` writes `keys.md` (from `ship_files/bindings.5ed`) and `commands.md` (from `src/custom/5ed_command_list.h`). The test `check-docs` regenerates both and fails on a difference. It also checks that every key of `ship_files/config.5ed` is in `docs/config.md`, that every command or setting name in the hand-written pages exists, and that relative links resolve. `scripts/test-check-docs.sh` tests that script. `check-structure` no longer forbids a top-level `docs/`.
- Remaining: the descriptions in `commands.md` are the upstream one-line texts and some are wrong or terse (for example `auto_indent_whole_file` says "Audo-indents"). Rewrite them in `5ed_command_list.h`; `commands.md` follows.
- Remaining: a page for the `*messages*` and `*compilation*` buffers and the jump list, with a worked build-and-jump example; a page for the notepad-like mode; a page on the code index and `jump_to_definition_at_cursor`.
- `agents.md` documents the agent panes as built. It needs a section for the reload and follow behaviour when stages 2 and 3 land.

## 11. Agent panes (stage 1 done)

- Done, stage 1 and the wiring of stage 4: `Alt+A` (`agent_open`) lists the agents of `config.5ed` and opens one in a pane; `agent_open_1` to `agent_open_4` skip the list. The pane is documented in `docs/agents.md`.
- The parts: `src/base/5ed_term.cpp` (the emulator, no I/O), `src/platform/linux/linux_5ed_pty.cpp` (`system_pty_*`: pty, fork, epoll, pidfd), `src/custom/5ed_agent.cpp` (sessions, config, drawing, input, commands). A pane is a buffer `*agent: NAME*` with no text: `default_render_caller` draws the screen in its place and `default_view_input_handler` sends the keys to the program. `keys_agent` holds the chords that stay with 5ed.
- Tests: `term` (68 golden cases fed whole and byte by byte, key encoding, replies, a seeded fuzz with invariants, and 8 recorded streams of vim, less, nano, top and ls whose expected screens come from tmux, in `src/base/tests/term_streams/`), `pty` (`src/platform/linux/tests/5ed_pty_test.cpp`), and a fake agent in `scripts/smoke-gui.sh`.
- Not done: stage 2 (live reload of files the agent edits), stage 3 (marking changed lines, follow mode), mouse reporting and mouse selection in the pane, reflow on resize.

- Goal: a user opens a pane that runs their agent tool (Codex, Claude Code, or any command) and watches it edit their code in the editor pane as it works.
- The tool runs as an ordinary child process. 5ed does not speak an agent protocol. A structured protocol is a later question.
- Agents are configured in `config.5ed` only. `project.5ed` is not read for them: the hot directory can be an untrusted checkout, so it must not start a program.
- One entry has a name, a command, arguments, a working directory (default: the project directory) and extra environment values. It uses the existing `.5ed` grammar.
- `agent_open` lists the configured agents in a lister and opens the chosen one in a pane. A binding can name one agent directly. Both go through `bindings.5ed`.
- Stage 1 (done), terminal pane: run a command on a pty (`openpty`, `fork`, `TIOCSWINSZ` on resize) and draw it in a pane.
- Codex and Claude Code are full-screen programs. The emulator must cover cursor movement, SGR colours, the alternate screen, scroll regions, scrollback, key encoding, bracketed paste and resize.
- This stage is a plain terminal pane. It is useful without any agent.
- Keys go to the pane while it has focus. One binding moves focus back to the editor.
- Stage 2, live files: watch open buffers with `inotify` and reload a changed file.
- A buffer with no unsaved edits reloads and keeps its cursor and scroll as far as the change allows.
- A buffer with unsaved edits is never overwritten. The user picks: keep mine, take disk, or diff.
- Undo covers a reload as one step.
- Stage 3, watching: show what changed. Mark the changed lines for a short time after a reload.
- Optional follow mode jumps the editor pane to the file the agent last wrote. It is off by default and any user input in the editor pane stops it.
- Opening files the agent creates or touches is a separate option, off by default.
- Stage 4, wiring (done for the pane: agent config entries, `agent_open`, bindings, `docs/agents.md`; the rest follows stages 2 and 3).
- Tests: feed recorded byte streams to the emulator headless and compare the screen grid. Reload tests go in `test_buffer_undo`.
- Smoke test: a fake agent (`sh -c` that edits a file) runs in the pane under `xvfb-run`, and the editor buffer shows the edit.
- The agent runs with the user's permissions, as any terminal program would. 5ed does not sandbox it and does not grant it extra access.
- Open questions: pane layout (split next to the editor or a tab), whether to share the emulator code with a later general terminal command, and how an external edit interacts with 5ed's undo history.
