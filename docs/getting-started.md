# Getting started

## Build

5ed is written in Rust. You need a Rust toolchain from [rustup](https://rustup.rs), which installs the version that `rust-toolchain.toml` pins. The core crates need no C or graphics development packages.

From the source directory:

    cargo build --workspace --locked
    cargo test --workspace --locked

The graphical editor binary and its packaging were removed in the TUI pivot; this tree contains the core crates only, and the terminal UI is a later wave.

## Checks

    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
    scripts/check-docs.sh "$PWD"
    scripts/test-check-docs.sh "$PWD"
    python3 tests/test_scripts.py
    python3 tests/test_workflows.py

## Where files live

5ed reads `config.5ed` and `bindings.5ed` from these places, in this order:

1. The directory of the loaded project, if a project is loaded.
2. The config directory: `$XDG_CONFIG_HOME/5ed` when that variable is set and starts with `/`, otherwise `~/.config/5ed`.
3. The data directory: `$XDG_DATA_HOME/5ed` when that variable is set and starts with `/`, otherwise `~/.local/share/5ed`.
4. The directory that holds the executable.

To change a setting, copy the shipped file from `ship_files/` into the config directory and edit the copy. `~/.5ed/` is not read.

All `.5ed` files (config, bindings, projects) use one syntax. Strings accept the escapes `\\`, `\"`, `\n`, `\t` and `\0`. Comments start with `//`.

    // This is a comment.
    name = "text";          // a string
    count = 4;              // an integer
    enabled = true;         // a boolean
    colors = { 0xFF00FF00, 0xFFFF0000 };           // a list
    entry = { .path = ".", .recursive = true, };   // a record

An error in one of these files is reported with its line and column. See [Configuration](config.md), [Key bindings](bindings.md) and [Default keys](keys.md) for the shipped settings and keys.
