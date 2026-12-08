# Getting started

## Build

You need GCC (`g++`), CMake 3.20 or newer, and the development packages for X11, Xfixes, OpenGL (GLX) and FreeType. On Debian or Ubuntu:

    sudo apt-get install -y g++ cmake pkg-config libgl-dev mesa-common-dev libx11-dev libxfixes-dev libfreetype-dev

Then, from the source directory:

    cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
    cmake --build build -j
    ./build/5ed

Without `-DCMAKE_BUILD_TYPE` you get a Debug build. The build copies `ship_files/` (fonts, themes, `config.5ed`, `bindings.5ed`) beside the executable, so `./build/5ed` runs from the build folder.

To build the Wayland window backend too, add `-DFIVEED_WAYLAND=ON` and install `libwayland-dev wayland-protocols libxkbcommon-dev libegl-dev`. It is off by default and the default build is X11 only. A build with it chooses at start: Wayland when `WAYLAND_DISPLAY` is set, else X11. Set `FIVEED_BACKEND=x11` or `FIVEED_BACKEND=wayland` to force one. The Wayland backend has the window, keyboard (with dead keys and the compose key), mouse, clipboard, cursor shapes, fractional scaling and input methods (text-input v3). Window decorations come from the compositor when it has them, and 5ed draws its own title bar and resize border when it does not (GNOME); `FIVEED_DECORATIONS=client` or `server` forces one. The window icon comes from the desktop entry, and also from the compositor protocol when the build has it.

5ed needs an X server with GLX and OpenGL 3.3 core. When it cannot start (no GLX, no X Input, no fallback font) it prints `Fatal Error: <text>` to standard error and exits with status 1. There is no error dialog.

## Install

    cmake --install build --prefix ~/.local

This writes `lib/5ed/` (the executable and its runtime files), `bin/5ed` (a link to it), a desktop entry and an icon under the prefix.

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
