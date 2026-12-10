# 5ed

A personal fork of [4coder](https://github.com/4coder-archive/4coder), the programmable text editor written by Allen Webster (2014-2022, with contributions from Casey Muratori, Alex "insofaras" Baines, Yuval Dolev and Ryan Fleury). Upstream was frozen and open sourced on 2022-05-31; this fork starts from its final commit `c38c7384` (4.1.8). Upstream's changelog is in `UPSTREAM_CHANGES.txt`.

Linux (x86-64, Wayland) only. There is no X11 backend.

Documentation for users is in [docs/](docs/README.md): getting started, using the editor, config, key bindings, themes, projects, and the full list of default keys and commands.

# Build

Requires GCC (g++), CMake 3.20+, and the Wayland (client, cursor, egl, scanner), EGL, OpenGL (libOpenGL), xkbcommon and FreeType development packages. The Wayland protocol files 5ed uses are in `src/platform/linux/protocol/` (copied from wayland-protocols 1.45), so the wayland-protocols package is not needed. The oldest base the release packages are built on is Ubuntu 22.04 (libwayland 1.20, CMake 3.22, GCC 11).

    cmake -S . -B build                          # Debug by default; add -DCMAKE_BUILD_TYPE=Release for -O3
    cmake --build build -j
    ./build/5ed

Release uses IPO. The OpenGL entry points are static pointers. A pointer name is not the OpenGL name. See ROADMAP item 6.

The build writes one executable, `build/5ed`. It also copies `ship_files/` beside that executable. The copy holds fonts, themes, default config and bindings. The build does not write a core library or a custom library. The executable is one translation unit: `src/5ed.cpp` includes base, platform, core and custom. The configure step removes these old libraries from an old build folder. The command table is the list `src/custom/5ed_command_list.h`.

The command line options `-d` and `-D` are gone. 5ed ignores each of them and the path after it. Files after that path open as usual. After any other unknown option, 5ed ignores all remaining arguments.

Fatal startup errors (no Wayland compositor, no OpenGL 3.3 core, no fallback font and the like) print `Fatal Error: <text>` to stderr and end with status 1. There is no error dialog. The UI scale is the scale of the output that the compositor reports for the window (whole or fractional).
The self profiler is gone. The commands `profile_clear`, `profile_disable`, `profile_enable` and `profile_inspect` no longer exist. No default binding used them. A `bindings.5ed` that names one of them gets the "Invalid command" error from the bindings loader.

Source layout: `src/base`, `src/core`, `src/custom`, `src/platform`. The compile line uses one include root, `-I src`.

Config, bindings, themes and projects are `*.5ed` files. 5ed looks in this order. First, the loaded project's directory. Next, the config directory. Next, the data directory. Last, the directory that holds the binary. The config directory is `$XDG_CONFIG_HOME/5ed` when that variable is set and starts with `/`. Otherwise it is `~/.config/5ed`. The data directory is `$XDG_DATA_HOME/5ed` when that variable is set and starts with `/`. Otherwise it is `~/.local/share/5ed`. 5ed uses `$HOME` only when it starts with `/`. 5ed does not read `~/.5ed/`. Move files from that folder. The option `-U <dir>` replaces the config directory.

All `.5ed` files use one parser and one grammar. The grammar is in `src/custom/5ed_config.h`. A `project.5ed` file needs `version(2);`. A compound can be 64 levels deep. 5ed loads at most 65536 values from one file.

These commands are gone: `show_the_log_graph`, `setup_new_project`, `setup_build_sh`, the six `miblo_*` number and time stamp commands, and the example commands `double_backspace`, `play_with_a_counter`, `display_key_codes`, `display_text_input` and `string_repeat`. A `bindings.5ed` line that names one of them shows the "Invalid command" error. The default bindings did not use them.

# Customising 5ed

Edit the files in `src/custom/` and rebuild with `cmake --build build -j`. There is no plugin path and no custom library option. User config, bindings, and themes (`*.5ed` files) need no rebuild. A new command needs a function with `CUSTOM_COMMAND_SIG(name)`. Use `CUSTOM_UI_COMMAND_SIG` for a user-interface command. Commands that differ only in their arguments can share a family macro, such as `MOVE_LINES_COMMAND(move_up, -1)`: a `#define` whose first parameter is the command name and whose body starts with `CUSTOM_COMMAND_SIG(name){`. Add one `COMMAND` line in `src/custom/5ed_command_list.h`. Run `check-commands` to check the list.

Developer targets are not built by default. `check-structure` checks the source layout, that every `.cpp` of the product is included once, and that `5ed` is one object file. `check-security` checks that the check scripts use no fixed name in `/tmp` and that 5ed loads no library from `~/.5ed/` or from `-d` and `-D`. `check-commands` checks the command list against the command definitions. `check-docs` checks `docs/`: the pages `docs/keys.md` and `docs/commands.md` are generated by `scripts/gen-docs.sh` (run `scripts/gen-docs.sh .` after you change `ship_files/bindings.5ed` or the command list), every key of `ship_files/config.5ed` must be in `docs/config.md`, every command or setting name in the hand-written pages must exist, and every relative link must resolve. `scripts/test-check-docs.sh` tests the `check-docs` script.

`check-project-file` parses this repo's `project.5ed` and `ship_files/config.5ed`. It checks `prj_shell_quote` and a `version(1)` file. It checks that an escaped string with a newline, a tab or a NUL parses back to the same bytes. It checks the nesting limit and a compound that refers to itself. `check-command-line` parses sample command lines with the real core parser. `scripts/test-check-structure.sh` tests the `check-structure` script. `scripts/test-check-commands.sh` tests the `check-commands` script. The `check-commands` target runs it. `scripts/test-check-security.sh <source-root> <build-dir>` tests the `check-security` script.


Tests: `cmake --build build --target build-tests` then `ctest --test-dir build --output-on-failure`. ctest runs the check scripts, the project-file and command-line tests, a buffer and undo test (`test_buffer_undo`), a lexer test (`test_lexer`), a golden test of the shipped `.5ed` files (`scripts/test-golden.sh`, see SHRINK_PLAN.md), a golden lexer test (`test_lexer_golden`: token digests of a frozen corpus and seeded fuzz inputs, from the old generated lexer), tests that compare rewritten base code with a copy of the old code (`test_table`, `test_date_time`, `test_escapes`), a check of the generated icon array (`test_icon`) app tests (`app-*`, from `test_app`: the real `app_step` and the custom layer in one process with no window, driven by synthetic key events; see ROADMAP.md, item 15) and a GUI smoke test (`scripts/smoke-gui.sh`). The smoke tests start 5ed in a headless sway and send keys with a virtual keyboard (`wl_keys`) and a virtual pointer (`wlpointer`). They are skipped when `sway` is missing. `scripts/bench.sh <build-dir>` runs the benchmark scenes in the same way (see ROADMAP.md, item 13). `-DFIVEED_SANITIZE=ON` builds with AddressSanitizer and UndefinedBehaviorSanitizer. `-DFIVEED_GUI=OFF` configures without Wayland, OpenGL and FreeType and builds only the headless tests. CI (`.github/workflows/ci.yml`) builds Debug and Release, runs ctest, and runs ctest again with the sanitizers. `cmake --install build --prefix <dir>` writes `lib/5ed/` (the executable and the runtime files; `lib64/` or the multiarch folder where the distribution uses one), `bin/5ed` (a link), `share/applications/io.github.colorlesspilgrimage.FiveEd.desktop`, `share/metainfo/io.github.colorlesspilgrimage.FiveEd.metainfo.xml`, the icon at 48, 128 and 256 pixels under `share/icons/hicolor/`, and `share/doc/5ed/` (license, this file, and the protocol files, whose licenses ask for their notices). The window icon is `packaging/5ed.png` (48x48 RGBA, saved with uncompressed pixels). CMake turns it into the icon array at configure time. `scripts/make-icon.py [out-dir]` draws the icon (Pillow) and writes `packaging/5ed.png` in that format, plus `packaging/icon-128.png` and `packaging/icon-256.png`; the output is the same on every run. `test_icon` checks a hash of the generated icon array, so change its expected value with the icon.

# Packaging

The version (`MAJOR`, `MINOR`, `PATCH`) and the application ID (`APP_ID`) are in `src/base/5ed_version.h`. CMake reads both from there, `5ed --version` prints the version, and the window uses the ID as its Wayland app ID.

`scripts/package.sh deb|rpm|tar <out-dir> [build-dir]` configures a Release build and writes `5ed_<version>_amd64.deb` or `5ed-<version>-1.x86_64.rpm` (CPack, settings at the end of the install section of `CMakeLists.txt`; dependencies come from `dpkg-shlibdeps` and rpm's automatic requirements) or `5ed-<version>-linux-x86_64.tar.gz` (the install tree under one top folder). `scripts/check-package.sh [--install] <file>` checks the name, version, dependencies and file list of a package; with `--install` it also installs it (as root, in a throwaway container) or extracts it and runs `5ed --version`. `scripts/smoke-package.sh <5ed>` starts an installed 5ed in a headless sway and checks that its window appears and stays up (5ed exits at once when its runtime files are missing).

`packaging/flatpak/io.github.colorlesspilgrimage.FiveEd.yml` is the Flatpak manifest (Freedesktop 25.08 runtime; Wayland, the GPU, the host file system, and `org.freedesktop.Flatpak` so that commands can run on the host). In a Flatpak, or when `FIVEED_HOST_COMMANDS=1`, the platform layer wraps every program it starts (`system_cli_call`, `system_pty_open`, `system_run_capture`) as `flatpak-spawn --host --watch-bus --directory=<dir> --env=...`, and a terminal also through `setsid --ctty --wait`; `FIVEED_HOST_COMMANDS=0` turns this off. The run, pty and app tests check the wrapping with a fake `flatpak-spawn` (`src/platform/linux/tests/5ed_fake_flatpak_spawn.h`).

`.github/workflows/packages.yml` runs on every push: it validates the desktop entry and the AppStream file, builds the deb and the tarball in Ubuntu 22.04 and the rpm in AlmaLinux 9, installs the deb on Ubuntu 22.04 and 24.04 and Debian 12 and 13, the rpm on AlmaLinux 9, Fedora and openSUSE Tumbleweed, runs the tarball on Ubuntu 22.04, Fedora and Arch, opens a window from the installed deb and tarball, and builds the Flatpak bundle with `flatpak-builder`, installs it and runs `5ed --version` in it.

To make a release: set the version in `src/base/5ed_version.h`, add a `<release version="X.Y.Z" date="YYYY-MM-DD">` entry at the top of `<releases>` in `packaging/io.github.colorlesspilgrimage.FiveEd.metainfo.xml`, merge that, then tag the merge commit `vX.Y.Z` and push the tag. `.github/workflows/release.yml` checks that the tag matches the version and that the metainfo has the entry, runs the packages workflow, renames the Flatpak bundle to `5ed-X.Y.Z-x86_64.flatpak`, writes `SHA256SUMS`, and creates a draft GitHub release with the five files and install notes (or replaces the files of the existing draft for that tag). Review the draft and publish it by hand. On a pull request that changes the packaging or the version, the same workflow runs as a dry run and uploads the files it would release as the `release-preview` artifact.


# License

MIT. See `LICENSE`.
