# Roadmap

Status: 5ed 0.1.0 builds and runs on x86-64 Linux (X11/GLX, GCC, CMake). Done: items 1 to 5, 7 and 9, and most of 8. Open: Wayland (6), the rest of quality (8), documentation (10), agent panes (11). See `git log`.

Items are roughly in the order intended. Each should leave the tree building and the editor launching.

## 1. Finish the Linux-only cleanup (done)

## 2. Unify the base layer (done)


## 3. Remove the `.so` split (done)

- The build writes one executable, `build/5ed`. It does not write `5ed_app.so` or `custom_5ed.so`.
- Core and custom stay two translation units. CMake links both object libraries into `5ed`. (changed in shrink 4c-1: `src/5ed.cpp` includes base, platform, core and custom, so `5ed` is one translation unit)
- The `custom_api` vtable stays. Item 4 decides about the API generators. (removed in item 4)
- The `system_api` vtable is gone. Platform functions have external linkage. Callers use them directly.
- The `font_api` and `graphics_api` vtables stay. Item 4 or item 6 may remove them. (removed in item 4)
- Customisation is an edit of `src/custom/` and a rebuild. There is no plugin path.
- `app_get_functions` stays. The platform calls it directly. (removed in shrink phase 4b: the platform calls `app_read_command_line`, `app_init` and `app_step`)
- `system_load_library`, `system_get_proc`, and `system_release_library` stay unused. Item 4 decides. (removed in item 4)
- IPO stays off. The Release IPO link printed 57 warnings and still produced `main`.
- Each warning has this form: `warning: type of symbol 'glAttachShader' changed from 2 to 1`.
- The other symbols are the `gl*` names loaded by `GL_FUNC` in `src/platform/opengl/5ed_opengl_funcs.h`.
- Old Release build time was 22.2 s. The three files were 1524888, 2938320 and 3869152 bytes.
- New Release build time with no IPO was 20.1 s. `build/5ed` was 5586040 bytes. `size` text was 1171119.
- Release IPO build time was 11.5 s. The file was 5923504 bytes. `size` text was 1072402. Warnings: 57.
- No display was available, so launch time was not measured.
- `CMAKE_POSITION_INDEPENDENT_CODE` stays on.

## 4. Simplify generated code (done)

- Command metadata is a checked-in list, `src/custom/5ed_command_list.h`, with 264 commands.
- No build step makes the list.
- `scripts/check-commands.sh` (`check-commands`) checks the list against the command definitions.
- `CUSTOM_DOC` and `CUSTOM_ID` are gone.
- Managed IDs are in `src/custom/5ed_managed_ids.h`.
- The API generators are removed.
- The vtable APIs did not need generating once item 3 landed.
- Core defines the custom API with external linkage.
- The declarations are in `src/base/5ed_custom_api.h`. (removed in shrink 4c-1: core is before custom in the one translation unit)
- System functions are in `src/base/5ed_system_api.h`. (removed in shrink 4c-1: the platform layer is before core and custom)
- `font_make_face` and the two `graphics_*` functions are declared in `src/core/5ed_font_interface.h`.
- The platform defines those three functions.
- `app_get_functions` has no `load_vtables`.
- `system_load_library`, `system_get_proc` and `system_release_library` are removed.
- Item 3 left those three unused.
- The lexer generator stayed as a developer tool (`regen-lexer`). Shrink phase 3 removed it (see below).
- `main()` seeded the random generator with `time(0)`.
- The keyword table layout changed on every run.
- The checked-in header had a hand edit (`static` on `token_cpp_kind_names`).
- The seed is fixed and the generator prints `static`.
- The checked-in output is regenerated.
- `regen-lexer` now gave no diff.
- Shrink phase 3: the generated lexer (`src/base/generated/lexer_cpp.*`), the generator (`src/custom/lexer_generator/`), its C++ spec and old harness (`src/custom/languages/`) and `regen-lexer` are gone.
- Shrink 4a: undefined operator prototypes and their vector types, the keycode generator (`regen`, `check-tools`), the four copied hash tables (now `Table<K, V>`), the hook switches (now `Models::hooks`), the `date_time_format` interpreter, the `char` string width, the config iteration helpers, 48 forward declarations and the icon hex header (now `packaging/5ed.png`) are gone. New tests: `test_table`, `test_date_time`, `test_escapes`, `test_icon`, and a hook check in `test_golden`.
- Shrink 4c-1: one translation unit. `src/5ed.cpp` is the only source of `5ed`. It includes `base/5ed_base.cpp` (the base headers, then the base definitions), the platform layer (`linux_5ed.cpp`, which defines the `system_*` functions), `core/5ed_app_target.cpp` and `custom/5ed_default_bindings.cpp`, in that order. Each layer defines before the next one uses, so the prototype headers `5ed_base_functions.h` (510 lines), `5ed_custom_api.h`, `5ed_system_api.h`, `5ed_base.h` and the prototypes in the other base headers are gone, as are the empty base headers they left and the unused `5ed_profile_static_disable.cpp`. What stays: the three `app_*` prototypes in `core/5ed.h` (the platform main loop is before core), the three `font_make_face` and `graphics_*` prototypes in `core/5ed_font_interface.h`, `font_set_face_from_id` (the OpenGL renderer calls it before core), `custom_layer_init` (core calls it before custom), `get_thread_context`, `get_core_profile_list` and `print_message` (three core files call them before `5ed_api_implementation.cpp`), four `system_*` prototypes in `base/5ed_system_*.cpp` (the platform needs the base first), and the prototypes in core and custom headers. `make_arena_malloc` and `make_arena_system` keep their default arguments on the definitions. `-fno-threadsafe-statics` is gone: it was set for the platform file only, and the one unit now keeps the thread-safe statics that base, core and custom had. The test programs are one unit each as well: they include `base/5ed_base.cpp`, the stubs (`src/custom/tests/5ed_project_file_stubs.cpp`, the platform for tests), then core and custom as they need. `check-structure` has `cpp-included-once` (every `.cpp` of the product is included by exactly one product file) in place of `base-cpp-not-included`, and `define-once` looks at the `5ed` binary and the one object file of the `5ed` target.
- Shrink 4c-2: the core to custom API layer is thinner. 22 forwarder functions in `5ed_api_implementation.cpp` are removed (`buffer_exists`, `view_exists`, `create_child_process`, `enqueue_virtual_event`, `global_set_setting`, `get_custom_hook`, `set_custom_hook_memory_size`, `get_largest_face_id`, `send_exit_signal`, `hard_exit`, the three `managed_id_*`, the two `global_history_edit_group_*`, the `log_string(app, ...)` overload, `acquire_global_frame_mutex`, `release_global_frame_mutex`, `get_current_input`, `set_hot_directory`, `get_view_prev`, `text_layout_free`). Custom calls the core function or reads the `Models` field. The functions that map an ID to an object and return a default for an invalid ID stay: custom still holds IDs, and removing them would put the check at every call site. The `api` test keeps its golden lines for every function that stays; the lines of cases that no longer exist (a `Global_Setting_ID` other than altgr, an event of kind none, a `Hook_ID` other than the delta rule, a hook id out of range) are removed.
- Shrink 4d-A: the self profiler is removed (`profile_clear`, `profile_disable`, `profile_enable`, `profile_inspect`; the core profile list and `get_core_profile_list`; every `ProfileScope` and `ProfileBlock` site). No default binding or setting used it. The details and the line counts are in `SHRINK_PLAN.md`.
- The C++ lexer is hand-written: `src/base/5ed_lexer_cpp.cpp` (749 lines) and `5ed_lexer_cpp.h` (kind list, state, API). Same API, kinds, names, tokens and resumable behaviour.
- A differential test matched it with the old lexer on every file in `src/` and `ship_files/` and 12M seeded fuzz inputs (1M under ASan/UBSan), each lexed whole and in random chunks. No mismatch.
- Kept quirks of the old lexer: literal flags survive a `max` break, so chunked lexing can differ from one call (about 0.16% of fuzz inputs). A line comment ending in `\` at the end of the input gives no token and no EOF in that call.
- `test_lexer_golden` (ctest `lexer-golden`) checks digests of the old lexer's tokens on a frozen corpus (`src/base/tests/lexer_data/`) and seeded fuzz inputs (`src/base/tests/lexer_golden.txt`).
- The docs system is removed (`src/core/docs/`, `5ed_doc_*`, `check-api-docs`).
- It was 4000+ lines of Custom API text for a plugin path that no longer exists.
- It served two commands only (`custom_api_documentation`, `command_documentation`).
- It was out of date (6 missing items, many dead-call warnings).
- Command descriptions stay in the command list and show in the `command_lister`.
- A user `bindings.5ed` that names the two removed commands shows an unknown-command error.
- `check-api-docs` is dropped with the docs system.
- The 6 undocumented functions are no longer a finding.
- `git diff --shortstat master` shows 86 files changed, 2694 insertions, 13840 deletions.
- Files in `src/base/generated/` went from 18 to 3.
- The command-metadata generator run is gone.
- A clean Debug configure and build took 10.2 s before and 6.4 s after.
- Debug `build/5ed` was 3553776 bytes before and 3087584 bytes after.

## 5. Configuration (done)

- One parser path: `def_config_from_text`.
- `def_config_parse` is gone.
- The v1 project reader is gone.
- The removed files are `5ed_prj_v1.cpp`, `5ed_prj_v1.h` and `5ed_config_grammar.txt`.
- Those three files are 500 lines removed.
- This fork has no v1 project files and never wrote them.
- A project with `version(0)`, `version(1)` or no version prints an error.
- That project loads nothing. It needs `version(2);`.
- Unused typed accessors are removed.
- The theme loader and the bindings loader keep the accessors they call.
- The grammar is in `src/custom/5ed_config.h`.
- `config.5ed`, `bindings.5ed`, themes and `project.5ed` use that grammar.
- Config directory: `$XDG_CONFIG_HOME/5ed` when that value starts with `/`.
- Otherwise the config directory is `$HOME/.config/5ed`.
- Data directory: `$XDG_DATA_HOME/5ed` when that value starts with `/`.
- Otherwise the data directory is `$HOME/.local/share/5ed`.
- 5ed uses `$HOME` only when it starts with `/`.
- Search order: project dir, config dir, data dir, binary dir.
- 5ed does not read `~/.5ed/`. Move files from that folder.
- `-U <dir>` replaces the config directory only. 5ed adds a `/` at the end.
- Typed text in `build.sh` is wrapped in POSIX single quotes.
- A `'` in typed text becomes `'\''`.
- `"$code"` and `"$PWD"` are quoted.
- `build.sh` uses `cd --`. An output dir that starts with `-` is not a `cd` option.
- `.5ed` string values escape `\`, `"`, newline, tab and NUL.
- `project_reprint` uses the same escapes. A value then parses back to the same bytes.
- A shell command is shell-quoted, then escaped for the string literal.
- A control character is refused. No file is written.
- A script name that holds `/` is refused.
- `build.sh` uses `cd --`. An output dir `-` becomes `./-`.
- A compound can be 64 levels deep. A deeper compound is a parse error.
- 5ed loads at most 65536 values from one file.
- These limits stop a hostile `project.5ed` (for example `a = { a };`).
- Before, such a file made 5ed crash with a stack overflow.
- `default_flags_sh` and `default_compiler_sh` stay raw.
- They come from `config.5ed`. They are not typed text.
- An existing `build.sh` or `project.5ed` is not changed.
- The message names the file.
- It says to delete the file and run the command again.
- Reason: the hot directory can be an untrusted checkout.
- `O_EXCL|O_NOFOLLOW` is the guard that `check-security` tests.
- `fkey_command` keeps `,` between `.F1` and `.F2`.
- Reason: the grammar needs `,` between compound elements.
- With `;`, every generated project printed `Project errors:`.
- `git diff --shortstat` shows 19 files changed, 650 insertions, 919 deletions.

## 6. Platform and rendering (partly done)

- The context is OpenGL 3.3 core. The attribute list is in `src/platform/opengl/5ed_opengl_context.h`.
- The loader is `src/platform/opengl/5ed_opengl_load.h`. Each pointer name starts with `fiveed_`.
- The 57 link warnings are gone. Release uses IPO.
- Dependency trim: `rt` is gone from the `5ed` link line. `clock_gettime` is in libc. Nothing else needs librt.
- `m` stays. The binary calls `sinf` and `cosf`.
- Xfixes stays. It gives the clipboard change event.
- `fontconfig` was dropped earlier.
- `readelf -d build/5ed` Release lists libX11, libXfixes, libGL, libfreetype, libstdc++, libgcc_s and libc. Debug adds libm.
- Dead code is deleted: `src/platform/unix/` (4 files, 545 lines) and `src/platform/linux/linux_release_compat.c`.
- Nothing included or built them. `unix_library_wrapper.h` held a second `dlopen` wrapper.
- Wayland is a design only. See `WAYLAND_PLAN.md`. No Wayland code is in the tree.
- The plan lists every X11, GLX and XIM touchpoint in `src/platform/`, the Wayland replacement for each, and six stages.
- A seam exists: `main` calls `window_has_pending_events`, `window_handle_events`, `window_clipboard_needs_poll`, `window_request_clipboard`, `window_set_title`, `window_set_cursor` and `window_swap_buffers`.
- Those seven functions are defined above `main` in `linux_5ed.cpp`. They hold the only Xlib and GLX calls left in the main loop.
- Window init, keycode init, epoll init, and `system_*` window functions still call Xlib directly. Plan stage 1 moves them.
- No Wayland display was available. The seam was tested only under Xvfb.
- Remaining: plan stage 1 (finish the seam, move X11 into its own file), then stage 2 (keysym-based input).
- Remaining: plan stages 3 to 5 (Wayland window, EGL, text-input, clipboard). They need a real Wayland display to test.

## 7. Remove audio (done)

- All audio code is removed. No ALSA. No `dlopen` of `libasound.so.2`. No audio API.
- Startup no longer launches an audio thread. `def_audio_init` is gone from `default_startup`.
- Deleted files: `src/platform/linux/linux_5ed_audio.cpp`, `src/platform/linux/alsa_funcs.txt`, `src/custom/5ed_audio.h`, `src/custom/5ed_audio.cpp`.
- `Linux_Vars` lost `audio_mutex`, `audio_cond`, `audio_ctx`, `audio_src_func`, `audio_dst_func` and `audio_thread`.
- `main` lost the two audio inits and the `linux_audio_main` launch.
- `system_set_source_mixer` and `system_set_destination_mixer` are gone (platform, test stubs, and `5ed_system_api.h` at the time).
- `Audio_Mix_Sources_Function` and `Audio_Mix_Destination_Function` are gone from `5ed_types.h`.
- `Audio_Control`, `Audio_Clip`, `Audio_System` and all `def_audio_*` functions are gone.
- `the_music_control`, `music_start`, `music_stop` and `hit_sfx` are gone from `5ed_examples.cpp`.
- Their three `COMMAND` lines are gone from `5ed_command_list.h`. The list has 261 commands.
- A user `bindings.5ed` that names one of the three commands shows an unknown-command error.
- `#include <dlfcn.h>` and `${CMAKE_DL_LIBS}` are gone. The audio thread was the only `dlopen` user in the build.
- `FEATURES.md` no longer lists `libasound2-dev` or the null pcm step.
- Without `ROADMAP.md`, `git diff --shortstat` shows 15 files changed, 3 insertions, 580 deletions.
- Debug `build/5ed` was 3091264 bytes before and 3028744 after.
- Release `build/5ed` was 4854776 bytes before and 4788512 after.
- Checked: clean Debug and Release builds, all `scripts/check-*` and `scripts/test-*`, and `check-release-link`.
- Smoke check: under Xvfb with a private HOME, 5ed ran 25 s until `timeout` stopped it.

## 8. Quality (mostly done)

- CI: `.github/workflows/ci.yml` builds Debug and Release with the system GCC on Ubuntu 24.04.
- CI runs `ctest` in both. Release goes through `scripts/check-release-link.sh` (no IPO symbol warning).
- A third CI job builds Debug with `-DFIVEED_SANITIZE=ON` and runs `ctest`.
- CI has not run on GitHub yet. It is verified only by the same commands run by hand here.
- `ctest` runs: `check-commands`, `test-check-commands`, `check-opengl`, `test-check-opengl`, `opengl-context`, `glx-fail`, `check-structure`, `test-check-structure`, `check-security`, `test-check-security`, `project-file`, `command-line`, `buffer-undo`, `api`, `code-index`, `lexer`, `layout-lookup`, `lexer-golden`, `golden`, `gui-smoke`.
- `golden` (`scripts/test-golden.sh`) compares headless dumps of the shipped bindings, config, themes and `project.5ed` with `src/custom/tests/golden/`. `scripts/compare-screens.sh` compares screenshots of two builds (local only). See SHRINK_PLAN.md, Safety net.
- Build the test programs first: `cmake --build build --target build-tests`.
- `-DFIVEED_GUI=OFF` configures without X11, OpenGL and FreeType. It builds the headless tests only.
- The build uses `-Wall -Wextra`. The old `-Wno-comment`, `-Wno-switch`, `-Wno-null-dereference`, `-Wno-unused-result` and `-Wno-missing-declarations` are gone. The tree builds with no other warning in Debug and Release.
- Three `-Wno` flags remain in `CMakeLists.txt`. Each is bulk noise in inherited code.
- `-Wno-write-strings`: 1672 unique sites. String literals go to `char*` parameters. Fix: make those parameters `const char*`.
- `-Wno-unused-parameter`: 206 sites. These are callback signatures and `CUSTOM_COMMAND_SIG`. Fix: unnamed parameters or a macro.
- `-Wunused-function` is on (SHRINK_PLAN.md phase 1). The dead functions are deleted. Only `tool_lexer_gen` keeps `-Wno-unused-function`: the lexer generator has 32 unused debug functions, and phase 3 replaces it.
- `-Wno-missing-field-initializers`: 23 sites of `{value}` on a struct with an anonymous union. Fix: `{}` then assign.
- Real bugs found and fixed by this item:
- `sll_stack_pop_` was `h=h=h->next` (sequence-point UB).
- The code index tested `peek != 0 && A || B` and read `peek` when it was null (3 sites).
- The lexer generator merged pins with `pin->flag == pin->flag`. It now compares `b_pin` with `pin`. `regen-lexer` output is the same.
- `vars_erase` looped on `vars_is_nil(node)` instead of `!vars_is_nil(node)`. It has no caller.
- The platform layer cast `Plat_Handle` to pointers through `*(Linux_Object**)&x`. This broke strict aliasing in Release. It now uses `memcpy`.
- `fread` results were ignored in 3 places. A short read now sets the size.
- `ArrayCount` is now `i32`. It was `size_t` and made about 50 sign-compare warnings.
- `check-structure` expected one copy of 3 base symbols in the Release `5ed`. IPO inlines them. It now fails only for more than one copy.
- ASan and UBSan: `-DFIVEED_SANITIZE=ON`. ctest, `check-security` and the GUI smoke test pass with it.
- Found by UBSan: `linalloc_push(Arena*)` returned a misaligned pointer after a pop (`string_interpret_escapes` pops its unused tail). It aligns first now.
- Found by UBSan: `block_copy` with size 0 and `dst > src` formed `src - 1` on a null pointer (startup, empty buffer).
- The test programs leak their arenas. ctest sets `detect_leaks=0` for them. The leak check on `5ed` itself was not run (the editor never frees its models at exit).
- Headless tests: `test_buffer_undo` (`src/core/tests/5ed_buffer_undo_test.cpp`) includes the core translation unit. It drives file creation, `edit_single`, undo, redo and history merge against a `std::string` (fixed and seeded random edits, line and column mapping). `test_lexer` (`src/base/tests/5ed_lexer_test.cpp`) checks token kinds, ranges, the resumable lexer, hostile input and random input.
- Found by `test_buffer_undo`: `history__merge_record_ptr_range_to_one_ptr` passed an element count to `block_copy` where bytes were needed. A merged history range corrupted a record pointer and undo crashed. The fix multiplies by `sizeof(Record*)`.
- The buffer test has no `View`. The edit path fixes no cursors or markers. Cursor and marker tracking has no test yet.
- GUI smoke test: `scripts/smoke-gui.sh <build-dir>` (ctest `gui-smoke`). It runs the real `5ed` in `xvfb-run` and sends keys with `xtest_keys` (`src/platform/linux/tests/5ed_xtest_keys.cpp`, XTEST, no `xdotool`).
- It checks: open a file, type `Z`, `Ctrl+S` writes `Zabc`. `Alt+x setup_new_project` in an empty folder writes `project.5ed` (`version(2)`) and `build.sh`. `Alt+x load_project` on this repo's `project.5ed` leaves 5ed running. `Alt+F4` ends with status 0 each time.
- That covers steps D and E of the item 1/2 plan. The test cannot read the `*messages*` buffer, so it does not check for `Project errors:`. `check-project-file` parses the same file.
- It needs `xvfb-run`, `libxtst-dev` (the library; the header is not used) and Mesa software GL. It exits 77 (skipped) without `xvfb-run` or `xtest_keys`.
- `install()`: `cmake --install build --prefix <dir>` writes `lib/5ed/` (executable plus `ship_files`), `bin/5ed` (symbolic link) and `share/applications/5ed.desktop` (`packaging/5ed.desktop`). 5ed finds its runtime files beside the real path of the binary (`/proc/self/exe`), so the binary stays in `lib/5ed/`. DESTDIR works. There is no MIME install.
- Remaining: confirm CI is green on GitHub. Xvfb, software GL and `libxtst-dev` on a runner are unchecked.
- Remaining: remove the three `-Wno` flags (see the counts above). `-Wno-write-strings` is the largest and can be its own change.
- Shrink phases 1 and 2 (SHRINK_PLAN.md): dead code proved by `--gc-sections` and `-Wunused-function` over the editor, every test and tool and the `check-security` harness, then declarations, macros, types, enums and globals that nothing names, then 18 `#if 0` blocks and 36 commented-out code lines. 11,154 physical and 10,469 code lines removed. The 257 commands stay.
- Shrink phase 4b (SHRINK_PLAN.md): the core API lookups through helpers, one argument macro for the view layout calls, no `App_Functions`, near-duplicate functions merged (open/new dialogs, undo/redo all buffers, scope/paren parsing, jump commands, cursor lean, keycode tables, layouts, layout lookup, overload families), 102 short commands through family macros (`check-commands` reads them) and short single-caller helpers inlined. 1,628 physical and 1,491 code lines removed. New tests: `api`, `code-index`, `layout-lookup`, cursor lean checks in `buffer-undo`, bound keys in both key modes in `gui-smoke`, and ten `compare-screens` scenes.
- Shrink phase 4d-C (SHRINK_PLAN.md): the custom X11 error box and the XSETTINGS DPI probe are removed by owner decision. A fatal error now prints `Fatal Error: <text>` to stderr and exits with status 1 (`system_fatal_error` in `linux_5ed.cpp`; the old function printed the same line, then opened a dialog, then exited with 1). User-visible change: 5ed no longer reads the XSETTINGS manager (`Xft/DPI`), so the automatic HiDPI scale from desktop settings is lost. The UI scale is always the X server's screen size over its physical size in millimetres (the old fallback, unchanged), divided by 96. A desktop that sets a DPI different from what the X server reports gets the server's value. 290 physical and 213 code lines removed. `gui-smoke` has a new last step that starts a copy of the binary without fonts and checks the stderr line and exit status 1.
- Remaining: a `View` in the buffer test, so the test covers cursor and marker fixing after an edit.
- Remaining: tests for `buffer_remeasure_starts` with batch edits (`edit_batch`) and for the layout and view code.
- Remaining: the leak check for the editor itself.
- The icon is `packaging/5ed.png`. It installs to `share/icons/hicolor/48x48/apps/` and the desktop file has `Icon=5ed`. CMake writes the window icon array from it (shrink 4a).

## 9. Housekeeping (done)

- `FCODER_*` include guards are now `FIVEED_*` in `src/` (55 files, 111 lines, including `src/base/generated/lexer_cpp.*`).
- The guard text is the old name with the prefix changed. No guard collides with another. `regen-lexer` gives no diff.
- `FCODER_TRANSITION_TO` stays in `scripts/check-structure.sh` (a removed-macro check) and in `UPSTREAM_CHANGES.txt` (history). No code uses it.
- The tutorial is removed. Documentation replaces it (item 10).
- Deleted: `src/custom/5ed_tutorial.cpp` and `.h`, their two includes, and the startup message lines that named `hms_demo_tutorial`.
- Removed commands: `hms_demo_tutorial`, `kill_tutorial`, `tutorial_maximize`, `tutorial_minimize`. The list has 257 commands.
- A user `bindings.5ed` that names one of the four commands shows an unknown-command error.
- `ship_files/themes` stays (11 files, 21 KB). `UPSTREAM_CHANGES.txt` stays (4coder changelog, linked from `README.md`).
- `LICENSE` has a new first line, `Copyright (c) 2026 5ed contributors`. The line for Allen Webster stays, as MIT requires.

## 10. Documentation

- Write user documentation. It replaces the tutorial.
- Cover: build and install, first launch, the default key bindings, the command lister, projects and `build.sh`, `config.5ed`, `bindings.5ed`, themes, the config and data directories.
- Generate the key list and the command list from `ship_files/bindings.5ed` and `src/custom/5ed_command_list.h`, or add a check that they match the text. A hand-written list goes stale.
- `scripts/check-structure.sh` forbids a top-level `docs` directory. Pick a location and change that rule if needed.
- Document the agent panes (item 11) when they land.

## 11. Agent panes

- Goal: a user opens a pane that runs their agent tool (Codex, Claude Code, or any command) and watches it edit their code in the editor pane as it works.
- The tool runs as an ordinary child process. 5ed does not speak an agent protocol. A structured protocol is a later question.
- Agents are configured in `config.5ed` only. `project.5ed` is not read for them: the hot directory can be an untrusted checkout, so it must not start a program.
- One entry has a name, a command, arguments, a working directory (default: the project directory) and extra environment values. It uses the existing `.5ed` grammar.
- `agent_open` lists the configured agents in a lister and opens the chosen one in a pane. A binding can name one agent directly. Both go through `bindings.5ed`.
- Stage 1, terminal pane: run a command on a pty (`openpty`, `fork`, `TIOCSWINSZ` on resize) and draw it in a pane.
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
- Stage 4, wiring: agent config entries, `agent_open`, bindings, and the docs in item 10.
- Tests: feed recorded byte streams to the emulator headless and compare the screen grid. Reload tests go in `test_buffer_undo`.
- Smoke test: a fake agent (`sh -c` that edits a file) runs in the pane under `xvfb-run`, and the editor buffer shows the edit.
- The agent runs with the user's permissions, as any terminal program would. 5ed does not sandbox it and does not grant it extra access.
- Open questions: pane layout (split next to the editor or a tab), whether to share the emulator code with a later general terminal command, and how an external edit interacts with 5ed's undo history.
