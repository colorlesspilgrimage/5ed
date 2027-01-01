# 5ed

A keyboard-driven code editor for Linux with split panes, built-in Git, and terminals for shells and coding agents.

5ed is pivoting to a terminal UI. The graphical editor crates (`fiveed-ui`, `fiveed-render`, `fiveed-platform`, `fiveed-app`), their fonts, shaders, themes, packaging and design records were removed in the TUI pivot; the reusable core crates remain and the TUI itself is a later wave.

[Getting started](docs/getting-started.md) · [Documentation](docs/README.md)

## Core crates

| Crate | What it holds |
| --- | --- |
| `fiveed-core` | Buffers, file loading, sessions and editing primitives |
| `fiveed-config` | The `.5ed` parser, settings, bindings and command metadata |
| `fiveed-git` | Git command execution and parsing |
| `fiveed-project` | Project files, build commands and diagnostics |
| `fiveed-syntax` | C/C++ lexer and code index |
| `fiveed-terminal` | Terminal emulator and PTY handling |

## Features

- **Command-driven editing.** Every action is a command, reachable by name and rebindable in `bindings.5ed`. See [Default keys](docs/keys.md) and [Commands](docs/commands.md).
- **Split panes and jumps.** Edit several files side by side, follow compiler diagnostics from the build panel to source, and keep a sticky jump list. See [Using 5ed](docs/using.md) and [Special buffers and jumps](docs/buffers-and-jumps.md).
- **Code tools.** Syntax highlighting, code indexing, definition jumps, search/replace and auto-indentation. See [Code index](docs/code-index.md).
- **Projects and builds.** Command-driven project files (`project.5ed`), discovered `build.sh` or builds, compiler output captured in `*compilation*`, and build commands that open diagnostics. See [Projects](docs/projects.md).
- **Git panel.** Status, diffs, staging, branches, commits and stashes without leaving the editor. See [Git panel](docs/git.md).
- **Terminal and agent panes.** Run a shell, Claude Code, Codex or another tool in a pane next to the editor. See [Agent panes](docs/agents.md).

## Build and test

Install Rust from [rustup](https://rustup.rs); rustup installs the toolchain pinned in `rust-toolchain.toml`. Then, from the source directory:

    cargo build --workspace --locked
    cargo test --workspace --locked

The checks are:

    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
    scripts/check-docs.sh "$PWD"
    scripts/test-check-docs.sh "$PWD"
    python3 tests/test_scripts.py
    python3 tests/test_workflows.py

See [Getting started](docs/getting-started.md) for build details and where files live, and [Documentation](docs/README.md) for the user guide.

5ed is an [MIT-licensed](LICENSE) fork of [4coder](https://github.com/4coder-archive/4coder) by Allen Webster, with contributions to 4coder from Casey Muratori, Alex “insofaras” Baines, Yuval Dolev, and Ryan Fleury.
