# Roadmap

Status: 5ed 0.1.0 builds and runs on x86-64 Linux (X11/GLX, GCC, CMake). Done so far: upstream import, Linux-only, rebrand, CMake port, Linux-only cleanup (item 1), base layer and source layout (item 2), one executable (item 3), generated code (item 4), config (item 5), audio removal (item 7). See `git log`.

Items are roughly in the order intended. Each should leave the tree building and the editor launching.

## 1. Finish the Linux-only cleanup (done)

## 2. Unify the base layer (done)


## 3. Remove the `.so` split (done)

- The build writes one executable, `build/5ed`. It does not write `5ed_app.so` or `custom_5ed.so`.
- Core and custom stay two translation units. CMake links both object libraries into `5ed`.
- The `custom_api` vtable stays. Item 4 decides about the API generators. (removed in item 4)
- The `system_api` vtable is gone. Platform functions have external linkage. Callers use them directly.
- The `font_api` and `graphics_api` vtables stay. Item 4 or item 6 may remove them. (removed in item 4)
- Customisation is an edit of `src/custom/` and a rebuild. There is no plugin path.
- `app_get_functions` stays. The platform calls it directly.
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
- The declarations are in `src/base/5ed_custom_api.h`.
- System functions are in `src/base/5ed_system_api.h`.
- `font_make_face` and the two `graphics_*` functions are declared in `src/core/5ed_font_interface.h`.
- The platform defines those three functions.
- `app_get_functions` has no `load_vtables`.
- `system_load_library`, `system_get_proc` and `system_release_library` are removed.
- Item 3 left those three unused.
- The lexer generator stays as a developer tool (`regen-lexer`).
- `main()` seeded the random generator with `time(0)`.
- The keyword table layout changed on every run.
- The checked-in header had a hand edit (`static` on `token_cpp_kind_names`).
- The seed is fixed and the generator prints `static`.
- The checked-in output is regenerated.
- `regen-lexer` now gives no diff.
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
- Window init, keycode init, epoll init, `system_*` window functions and `system_error_box` still call Xlib directly. Plan stage 1 moves them.
- No Wayland display was available. The seam was tested only under Xvfb.
- Next: plan stage 1 (finish the seam and move X11 into its own file), then stage 2 (keysym-based input).
- Audio is removed (item 7).

## 7. Remove audio (done)

- All audio code is removed. No ALSA. No `dlopen` of `libasound.so.2`. No audio API.
- Startup no longer launches an audio thread. `def_audio_init` is gone from `default_startup`.
- Deleted files: `src/platform/linux/linux_5ed_audio.cpp`, `src/platform/linux/alsa_funcs.txt`, `src/custom/5ed_audio.h`, `src/custom/5ed_audio.cpp`.
- `Linux_Vars` lost `audio_mutex`, `audio_cond`, `audio_ctx`, `audio_src_func`, `audio_dst_func` and `audio_thread`.
- `main` lost the two audio inits and the `linux_audio_main` launch.
- `system_set_source_mixer` and `system_set_destination_mixer` are gone (platform, test stubs, `5ed_system_api.h`).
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
- CI has not run yet. It is verified only by the same commands run by hand here.
- `ctest` runs: `check-commands`, `test-check-commands`, `check-opengl`, `test-check-opengl`, `opengl-context`, `glx-fail`, `check-structure`, `test-check-structure`, `check-security`, `test-check-security`, `project-file`, `command-line`, `buffer-undo`, `lexer`, `gui-smoke`.
- Build the test programs first: `cmake --build build --target build-tests`.
- `-DFIVEED_GUI=OFF` configures without X11, OpenGL and FreeType. It builds the headless tests only.
- The build uses `-Wall -Wextra`. The old `-Wno-comment`, `-Wno-switch`, `-Wno-null-dereference`, `-Wno-unused-result` and `-Wno-missing-declarations` are gone. The tree builds with no other warning in Debug and Release (the audio code still has 2 `unused variable` warnings; item 7 deletes it).
- Four `-Wno` flags remain in `CMakeLists.txt`. Each is bulk noise in inherited code.
- `-Wno-write-strings`: 1672 unique sites. String literals go to `char*` parameters. Fix: make those parameters `const char*`.
- `-Wno-unused-parameter`: 206 sites. These are callback signatures and `CUSTOM_COMMAND_SIG`. Fix: unnamed parameters or a macro.
- `-Wno-unused-function`: 237 dead `static` functions. Most are in `5ed_helper.cpp` (46), `5ed_fancy.cpp` (38) and the lexer generator (31). Fix: delete them.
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
- The smoke test sets `ALSA_CONFIG_PATH` to a null PCM. Without it the audio thread aborts (item 7). Remove that line when item 7 lands.
- `install()`: `cmake --install build --prefix <dir>` writes `lib/5ed/` (executable plus `ship_files`), `bin/5ed` (symbolic link) and `share/applications/5ed.desktop` (`packaging/5ed.desktop`). 5ed finds its runtime files beside the real path of the binary (`/proc/self/exe`), so the binary stays in `lib/5ed/`. DESTDIR works. There is no icon and no MIME install.
- Remaining: remove the four `-Wno` flags (see the counts above).
- Remaining: a `View` in the buffer test, so the test covers cursor and marker fixing after an edit.
- Remaining: tests for `buffer_remeasure_starts` with batch edits (`edit_batch`) and for the layout and view code.
- Remaining: the leak check for the editor itself.
- Remaining: add an icon, then `Icon=` in the desktop file.

## 9. Housekeeping (partly done)

- Done: include guards. `FCODER_*` is now `FIVEED_*` in `src/` (55 files, 111 lines, including `src/base/generated/lexer_cpp.*`).
- The guard text is the old name with the prefix changed. No guard collides with another. `regen-lexer` gives no diff.
- The comment after the last `#endif` in `5ed_default_bindings.cpp` now names its real guard.
- Not renamed, on purpose: `FCODER_AUDIO_H` and `FCODER_SKIP_WAV` in `5ed_audio.h` and `5ed_audio.cpp`. Item 7 deletes both files. `FCODER_SKIP_WAV` is a feature switch, not a guard.
- `FCODER_TRANSITION_TO` stays in `scripts/check-structure.sh` (a removed-macro check) and in `UPSTREAM_CHANGES.txt` (history). No code uses it.
- Awaiting a decision: the tutorial.
- `src/custom/5ed_tutorial.cpp` (896 lines) and `.h` are the Handmade Seattle demo. Nothing else calls them.
- Wiring: four `COMMAND` lines in `src/custom/5ed_command_list.h` (`hms_demo_tutorial`, `kill_tutorial`, `tutorial_maximize`, `tutorial_minimize`).
- Wiring: two includes in `src/custom/5ed_default_include.cpp`. Wiring: the startup message in `default_5ed_initialize` (`5ed_default_framework.cpp`) tells the user to run `hms_demo_tutorial`.
- No key binding, no hook. The tutorial sets its own `render_caller` on a passive view.
- Remove: delete the two files. Drop the two includes, the four `COMMAND` lines (264 becomes 260) and the three tutorial lines of the startup message. Run `check-commands`.
- A user `bindings.5ed` that names one of the four commands shows an unknown-command error.
- Replace: do the removal, then add a small `5ed_tutorial.cpp` with one `CUSTOM_COMMAND_SIG(5ed_tutorial)` and one slide. The slide text is a few lines of 5ed keys, taken from `ship_files/bindings.5ed`.
- The replacement reuses `Tutorial_State`, `run_tutorial` and `tutorial_render`, and keeps the four commands and the two includes. It rewrites only slides 1 to 11, `hms_title` and the startup message.
- Slides 1 to 11 are the Handmade Seattle demo (`hms_title`, welcome text). Check every key and command name in them against `ship_files/bindings.5ed` first.
- Awaiting a decision: `ship_files/themes` is 11 files, 21 KB. `ship_files` is 264 KB, fonts 196 KB.
- Themes: `5ed` (the default in `config.5ed`), `fleury`, `handmade-hero`, `hjortshoej`, `midnight`, `stb`, `stb-dark`, `strange`, `sunlight`, `twilight`, `wombat`. Each is about 1.6 KB. `fleury` is 3.3 KB.
- Recommendation: keep all. The size is small. No code names a theme but `5ed`. If a trim is wanted, keep `5ed`, one dark, one light (`sunlight`), and move the rest to a docs folder.
- Awaiting a decision: `UPSTREAM_CHANGES.txt` is 22.8 KB, 389 lines. It is the 4coder changelog up to 4.1.8. `README.md` links to it.
- Recommendation: keep. It is history and the fork notice points to it. Delete it only with the README sentence.
- Awaiting a decision: `LICENSE` is the MIT text with one line, `Copyright (c) 2022 Allen Webster`.
- Recommendation: add a second line above it, `Copyright (c) 2026 5ed contributors`. Keep Allen Webster's line. MIT requires it.

## 10. Open an OMP session from a hotkey

- Support binding a hotkey that opens an OMP session in a pane.
- The hotkey is user-bindable with the other key bindings (`.5ed` bindings, `ship_files/bindings.5ed`).
- Pressing the bound hotkey opens the OMP session in a pane.
