# Getting started

## Build

5ed is written in Blood. Install the Blood toolchain pinned in `blood/workspace.blood` (0.0.30) from [blood-lang.org](https://blood-lang.org/). No C or graphics development packages are needed.

From the source directory:

    cd blood
    blood check
    blood test
    blood build fiveed.app.main -o 5ed

The `blood build` command produces the `5ed` editor binary.

## Checks

    cd blood
    blood check
    BLOOD_NO_VERDICT_CACHE=1 blood test
    blood build fiveed.app.main -o /tmp/5ed
    cd ..
    python3 blood/scripts/gen_commands.py --check
    bash scripts/check-docs.sh "$PWD"
    bash scripts/test-check-docs.sh "$PWD"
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
