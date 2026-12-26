# Features

5ed is a keyboard-driven text editor for Linux on Wayland, with OpenGL 3.3
core rendering through EGL. The editor is written in Rust; the binary is
`5ed-rs`, installed as `5ed`. The legacy C++ editor was retired after release
1.1.0.

## Highlights

- **Command-driven editing.** Every action is a command, reachable by name from
  the command lister (`Alt+X`) and rebindable in `bindings.5ed`. See
  [Default keys](docs/keys.md) and [Commands](docs/commands.md).
- **Split panes and jumps.** Edit several files side by side, follow compiler
  diagnostics from the build panel to source, and keep a sticky jump list. See
  [Using 5ed](docs/using.md) and [Special buffers and jumps](docs/buffers-and-jumps.md).
- **Code tools.** Syntax highlighting, code indexing, definition jumps,
  search/replace and auto-indentation. See [Code index](docs/code-index.md).
- **Projects and builds.** Command-driven project files (`project.5ed`),
  discovered `build.sh` or builds, compiler output captured in `*compilation*`,
  and build commands that open diagnostics. See [Projects](docs/projects.md).
- **Git panel.** Status, diffs, staging, branches, commits and stashes without
  leaving the editor. See [Git panel](docs/git.md).
- **Terminal and agent panes.** Run a shell, Claude Code, Codex or another tool
  in a pane next to the editor. See [Agent panes](docs/agents.md).
- **Themes and modes.** Shipped color themes with optional shader post
  processing, plus a notepad-like edit mode. See [Themes](docs/themes.md) and
  [Notepad-like mode](docs/notepad-mode.md).

## Build and run

Install Rust from [rustup](https://rustup.rs); rustup installs the toolchain
pinned in `rust-toolchain.toml`. You also need GCC (`g++`), CMake 3.20 or newer,
pkg-config, FreeType 2.13.2 or newer, Wayland, EGL/OpenGL and xkbcommon
development packages. On Debian or Ubuntu:

    sudo apt-get install -y g++ cmake pkg-config libfreetype-dev libwayland-dev wayland-protocols libxkbcommon-dev libegl-dev libopengl-dev

Build and run from the source directory:

    cargo build --release --locked
    ./target/release/5ed-rs

Or build and install with CMake:

    cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
    cmake --build build -j
    cmake --install build --prefix ~/.local

Run the checks:

    cargo test --workspace --locked
    scripts/check-docs.sh "$PWD"
    scripts/test-check-docs.sh "$PWD"
    python3 tests/test_bench.py
    python3 tests/test_scripts.py
    python3 tests/test_workflows.py

See [Getting started](docs/getting-started.md) for install packages, Flatpak
permissions, command-line options and where files live, and [Documentation](docs/README.md)
for the full user guide.
