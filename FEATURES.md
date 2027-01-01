# Features

5ed is a keyboard-driven text editor for Linux. The editor is written in Rust;
the graphical editor crates were removed in the TUI pivot, leaving the core
crates (`fiveed-core`, `fiveed-config`, `fiveed-git`, `fiveed-project`,
`fiveed-syntax`, `fiveed-terminal`). The legacy C++ editor was retired after
release 1.1.0.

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
- **Editing modes.** The cursor-and-mark mode and a notepad-like edit mode. See
  [Notepad-like mode](docs/notepad-mode.md).

## Build and test

Install Rust from [rustup](https://rustup.rs); rustup installs the toolchain
pinned in `rust-toolchain.toml`. No C or graphics development packages are
needed for the core crates.

    cargo build --workspace --locked
    cargo test --workspace --locked

Run the checks:

    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
    scripts/check-docs.sh "$PWD"
    scripts/test-check-docs.sh "$PWD"
    python3 tests/test_scripts.py
    python3 tests/test_workflows.py

See [Getting started](docs/getting-started.md) for build details and where
files live, and [Documentation](docs/README.md) for the full user guide.
