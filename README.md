# 5ed

A personal fork of [4coder](https://github.com/4coder-archive/4coder), the programmable text editor written by Allen Webster (2014-2022, with contributions from Casey Muratori, Alex "insofaras" Baines, Yuval Dolev and Ryan Fleury). Upstream was frozen and open sourced on 2022-05-31; this fork starts from its final commit `c38c7384` (4.1.8). Upstream's changelog is in `UPSTREAM_CHANGES.txt`.

Linux (x86-64, X11/GLX) only.

# Build

Requires GCC (g++), CMake 3.20+, and the X11, Xfixes, OpenGL (GLX) and FreeType development packages.

    cmake -S . -B build                          # Debug by default; add -DCMAKE_BUILD_TYPE=Release for -O3
    cmake --build build -j
    ./build/5ed

Release uses IPO. The OpenGL entry points are static pointers. A pointer name is not the OpenGL name. See ROADMAP item 6.

The build writes one executable, `build/5ed`. It also copies `ship_files/` beside that executable. The copy holds fonts, themes, default config and bindings. The build does not write a core library or a custom library. The executable is one translation unit: `src/5ed.cpp` includes base, platform, core and custom. The configure step removes these old libraries from an old build folder. The command table is the list `src/custom/5ed_command_list.h`.

The command line options `-d` and `-D` are gone. 5ed ignores each of them and the path after it. Files after that path open as usual. After any other unknown option, 5ed ignores all remaining arguments.

Fatal startup errors (no GLX, no X Input, no fallback font and the like) print `Fatal Error: <text>` to stderr and end with status 1. There is no error dialog. 5ed does not read the XSETTINGS DPI (`Xft/DPI`) of the desktop any more. The UI scale comes from the X server's screen size and its size in millimetres, divided by 96, so automatic HiDPI scaling from desktop settings is gone.
The self profiler is gone. The commands `profile_clear`, `profile_disable`, `profile_enable` and `profile_inspect` no longer exist. No default binding used them. A `bindings.5ed` that names one of them gets the "Invalid command" error from the bindings loader.

Source layout: `src/base`, `src/core`, `src/custom`, `src/platform`. The compile line uses one include root, `-I src`.

Config, bindings, themes and projects are `*.5ed` files. 5ed looks in this order. First, the loaded project's directory. Next, the config directory. Next, the data directory. Last, the directory that holds the binary. The config directory is `$XDG_CONFIG_HOME/5ed` when that variable is set and starts with `/`. Otherwise it is `~/.config/5ed`. The data directory is `$XDG_DATA_HOME/5ed` when that variable is set and starts with `/`. Otherwise it is `~/.local/share/5ed`. 5ed uses `$HOME` only when it starts with `/`. 5ed does not read `~/.5ed/`. Move files from that folder. The option `-U <dir>` replaces the config directory.

All `.5ed` files use one parser and one grammar. The grammar is in `src/custom/5ed_config.h`. A `project.5ed` file needs `version(2);`. A compound can be 64 levels deep. 5ed loads at most 65536 values from one file.

`setup_new_project` and `setup_build_sh` quote typed text. They refuse a control character. They do not change a file that exists. Delete the file and run the command again. Flags and the compiler come from `config.5ed` (`default_flags_sh`, `default_compiler_sh`). Those values are written raw. They are not typed text.

# Customising 5ed

Edit the files in `src/custom/` and rebuild with `cmake --build build -j`. There is no plugin path and no custom library option. User config, bindings, and themes (`*.5ed` files) need no rebuild. A new command needs a function with `CUSTOM_COMMAND_SIG(name)`. Use `CUSTOM_UI_COMMAND_SIG` for a user-interface command. Commands that differ only in their arguments can share a family macro, such as `MOVE_LINES_COMMAND(move_up, -1)`: a `#define` whose first parameter is the command name and whose body starts with `CUSTOM_COMMAND_SIG(name){`. Add one `COMMAND` line in `src/custom/5ed_command_list.h`. Run `check-commands` to check the list.

Developer targets are not built by default. `check-structure` checks the source layout, that every `.cpp` of the product is included once, and that `5ed` is one object file. `check-security` checks that setup does not write through a symlink. It also checks that setup does not change a file that exists. It also checks that setup quotes typed text. It also checks that an output dir that starts with `-` is not a `cd` option. `check-commands` checks the command list against the command definitions.

`check-project-file` writes a new project and parses it. It also parses this repo's `project.5ed` and `ship_files/config.5ed`. It checks quoted hostile text and a `version(1)` file. It checks that an escaped string with a newline, a tab or a NUL parses back to the same bytes. It checks the nesting limit and a compound that refers to itself. `check-command-line` parses sample command lines with the real core parser. `scripts/test-check-structure.sh` tests the `check-structure` script. `scripts/test-check-commands.sh` tests the `check-commands` script. The `check-commands` target runs it. `scripts/test-check-security.sh <source-root> <build-dir>` tests the `check-security` script.


Tests: `cmake --build build --target build-tests` then `ctest --test-dir build --output-on-failure`. ctest runs the check scripts, the project-file and command-line tests, a buffer and undo test (`test_buffer_undo`), a lexer test (`test_lexer`), a golden test of the shipped `.5ed` files (`scripts/test-golden.sh`, see SHRINK_PLAN.md), a golden lexer test (`test_lexer_golden`: token digests of a frozen corpus and seeded fuzz inputs, from the old generated lexer), tests that compare rewritten base code with a copy of the old code (`test_table`, `test_date_time`, `test_escapes`), a check of the generated icon array (`test_icon`) and a GUI smoke test (`scripts/smoke-gui.sh`). The smoke test starts 5ed in `xvfb-run` and sends keys with XTEST (`xtest_keys`, needs libxtst). It is skipped when `xvfb-run` is missing. `-DFIVEED_SANITIZE=ON` builds with AddressSanitizer and UndefinedBehaviorSanitizer. `-DFIVEED_GUI=OFF` configures without X11, OpenGL and FreeType and builds only the headless tests. CI (`.github/workflows/ci.yml`) builds Debug and Release, runs ctest, and runs ctest again with the sanitizers. `cmake --install build --prefix <dir>` writes `lib/5ed/` (the executable and the runtime files), `bin/5ed` (a link), `share/applications/5ed.desktop` and `share/icons/hicolor/48x48/apps/5ed.png`. The window icon is `packaging/5ed.png` (48x48 RGBA, saved with uncompressed pixels). CMake turns it into the icon array at configure time.


# License

MIT. See `LICENSE`.
