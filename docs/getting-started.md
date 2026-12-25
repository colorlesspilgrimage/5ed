# Getting started

## Install a package

Each release on the [releases page](https://github.com/colorlesspilgrimage/5ed/releases) has these downloads for x86-64:

- `5ed_<version>_amd64.deb` for Debian 12 or newer and Ubuntu 22.04 or newer: `sudo apt install ./5ed_<version>_amd64.deb`
- `5ed-<version>-1.x86_64.rpm` for Fedora, RHEL/AlmaLinux/Rocky 9 or newer and openSUSE Tumbleweed: `sudo dnf install ./5ed-<version>-1.x86_64.rpm` (or `zypper install`)
- `5ed-<version>-linux-x86_64.tar.gz`, which runs from any folder: extract it and start `bin/5ed`. It needs glibc 2.34 or newer and the system's Wayland, EGL and xkbcommon libraries.
- `5ed-<version>-x86_64.flatpak`, a Flatpak bundle: `flatpak install --user 5ed-<version>-x86_64.flatpak`, then `flatpak run io.github.colorlesspilgrimage.FiveEd` or the desktop menu. It needs the Freedesktop 25.08 runtime from Flathub, which `flatpak install` fetches.

`5ed --version` prints the version. The packages put the program and its runtime files in `/usr/lib/5ed/` (or the distribution's library folder), with `/usr/bin/5ed` as a link to it.

### The Flatpak

By default the Flatpak is confined: it can open Wayland windows and use the GPU, but it cannot read or write arbitrary host files. Commands it starts (the build, project commands, shell and agent panes and Git) run inside the sandbox, where only the runtime's tools exist. The release package does not request host filesystem access or the host-execution bus permission.

Host command execution is opt-in. To run commands on the host, grant the permissions in a local Flatpak build or with `flatpak override --user --filesystem=host --talk-name=org.freedesktop.Flatpak io.github.colorlesspilgrimage.FiveEd`, and start 5ed with `FIVEED_HOST_COMMANDS=1` (for example `flatpak run --env=FIVEED_HOST_COMMANDS=1 io.github.colorlesspilgrimage.FiveEd`). With host execution on, build/project commands, shells, agent panes and Git use `flatpak-spawn --host` and see the host's compilers, shells, `git` and `PATH`; a terminal pane gets a controlling terminal through the host's `setsid --ctty` (util-linux). Set `FIVEED_HOST_COMMANDS=0` (for example `flatpak run --env=FIVEED_HOST_COMMANDS=0 io.github.colorlesspilgrimage.FiveEd`) to force confined execution.

Inside the Flatpak the config directory is `~/.var/app/io.github.colorlesspilgrimage.FiveEd/config/5ed`, not `~/.config/5ed`. To share one config with an installed 5ed, start it with `-U ~/.config/5ed`.

## Build

5ed is written in Rust. You need a Rust toolchain from [rustup](https://rustup.rs), which installs the version that `rust-toolchain.toml` pins, and the development package for FreeType 2.13.2 or newer. The packages and the wl_keys test helper also need GCC (`g++`), CMake 3.20 or newer, and the development packages for Wayland, EGL, OpenGL and xkbcommon. On Debian or Ubuntu:

    sudo apt-get install -y g++ cmake pkg-config libfreetype-dev libwayland-dev libxkbcommon-dev libegl-dev libopengl-dev

Then, from the source directory:

    cargo build --release --locked
    ./target/release/5ed-rs

The editor finds `ship_files/` (fonts, themes, `config.5ed`, `bindings.5ed`) in the source directory when it is not beside the executable. On a distribution with an older FreeType, build with `cargo build --release --locked -p fiveed-app --features bundled-freetype`, which builds FreeType from source.

5ed runs on Wayland only; there is no X11 backend. It needs a Wayland compositor (`WAYLAND_DISPLAY` set) and OpenGL 3.3 core through EGL. When it cannot start (no compositor, no OpenGL 3.3 core, no fallback font) it prints `Fatal Error: <text>` to standard error and exits with status 1. There is no error dialog.

The Wayland backend has the window, keyboard (with dead keys and the compose key), mouse, clipboard, cursor shapes, fractional scaling and input methods (text-input v3). Window decorations come from the compositor when it has them, and 5ed draws its own title bar and resize border when it does not (GNOME); `FIVEED_DECORATIONS=client` or `server` forces one. The window icon comes from the desktop entry, and also from the compositor through the `xdg-toplevel-icon` protocol where the compositor has it. The window's Wayland app ID is `io.github.colorlesspilgrimage.FiveEd`, the name of the desktop entry.

## Install

    cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
    cmake --build build -j
    cmake --install build --prefix ~/.local

This builds the Rust editor with cargo and writes `lib/5ed/` (the executable and its runtime files), `bin/5ed` (a link to it), the desktop entry, the AppStream metadata, icons and the license under the prefix.

## First launch

5ed opens with two panels side by side. The left one shows the first file you named on the command line, or the `*scratch*` buffer. The right one shows the second file, or `*messages*`, the log of the editor, which also prints the config it loaded. If a config, bindings or theme file has an error, the error is printed to `*messages*`.

Try these:

- `Alt+X` opens the command lister. Type part of a command name and press `Return`. This reaches every command, bound or not.
- `Control+O` opens or creates a file. `Control+I` switches buffer. `Control+S` saves.
- `Control+F` searches. `Control+Z` undoes, `Control+Y` redoes.
- `Alt+F4` quits. It asks first when a buffer has unsaved changes.

All shipped keys are in [Default keys](keys.md). [Using 5ed](using.md) explains the model behind them.

## Command line

    5ed [options] [file ...]

| Option | Meaning |
| --- | --- |
| `-w <width> <height>` | Window size in pixels |
| `-p <x> <y>` | Window position |
| `-W` | Start maximized |
| `-F` | Start fullscreen |
| `-f <size>` | Font size in points. It overrides `default_font_size` |
| `-h` | Use font hinting |
| `-U <dir>` | Use `<dir>` as the config directory |
| `-L` | Accepted and ignored |
| `-d <path>`, `-D <path>` | Removed. 5ed ignores the option and the path after it |

Arguments that do not start with `-` are files to open. After any other unknown option, 5ed ignores the remaining arguments.

## Where files live

5ed reads `config.5ed`, `bindings.5ed`, the `themes/` folder and `fonts/` from these places, in this order:

1. The directory of the loaded project, if a project is loaded.
2. The config directory: `$XDG_CONFIG_HOME/5ed` when that variable is set and starts with `/`, otherwise `~/.config/5ed`. `-U <dir>` replaces it.
3. The data directory: `$XDG_DATA_HOME/5ed` when that variable is set and starts with `/`, otherwise `~/.local/share/5ed`.
4. The directory that holds the executable. This is where the build copies `ship_files/`.

To change a setting, copy the shipped file into the config directory and edit the copy. `~/.5ed/` is not read.

All `.5ed` files (config, bindings, themes, projects) use one syntax. Strings accept the escapes `\\`, `\"`, `\n`, `\t` and `\0`. Comments start with `//`.

    // This is a comment.
    name = "text";          // a string
    count = 4;              // an integer
    enabled = true;         // a boolean
    colors = { 0xFF00FF00, 0xFFFF0000 };           // a list
    entry = { .path = ".", .recursive = true, };   // a record

An error in one of these files is printed to `*messages*` with its line and column.
