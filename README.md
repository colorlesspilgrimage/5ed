# 5ed

A keyboard-driven code editor for Linux with split panes, built-in Git, and terminals for shells and coding agents.

5ed is written in Blood. The Rust crates that served as the reference implementation during the port were retired at the cutover; the editor now lives in the `blood/` workspace.

[Getting started](docs/getting-started.md) · [Documentation](docs/README.md)

## Packages

| Package | What it holds |
| --- | --- |
| `fiveed.core` | Buffers, file loading, sessions and editing primitives |
| `fiveed.config` | The `.5ed` parser, settings, bindings and command metadata |
| `fiveed.git` | Git command execution and parsing |
| `fiveed.project` | Project files, build commands and diagnostics |
| `fiveed.syntax` | C/C++ lexer and code index |
| `fiveed.agentterm` | Terminal emulator and PTY handling for the background agent |
| `fiveed.proc` | Process-group and signal helpers |
| `fiveed.app` | Terminal UI shell and the `5ed` binary |

## Features

- **Command-driven editing.** Every action is a command, reachable by name and rebindable in `bindings.5ed`. See [Default keys](docs/keys.md) and [Commands](docs/commands.md).
- **Split panes and jumps.** Edit several files side by side, follow compiler diagnostics from the build panel to source, and keep a sticky jump list. See [Using 5ed](docs/using.md) and [Special buffers and jumps](docs/buffers-and-jumps.md).
- **Code tools.** Syntax highlighting, code indexing, definition jumps, search/replace and auto-indentation. See [Code index](docs/code-index.md).
- **Projects and builds.** Command-driven project files (`project.5ed`), discovered `build.sh` or builds, compiler output captured in `*compilation*`, and build commands that open diagnostics. See [Projects](docs/projects.md).
- **Git panel.** Status, diffs, staging, branches, commits and stashes without leaving the editor. See [Git panel](docs/git.md).
- **Agents.** Run Claude Code, Codex or another tool in the background, message it from a prompt, and read its output in the `*agent*` buffer. See [Agents](docs/agents.md).

## Build and test

Install the Blood toolchain pinned in `blood/workspace.blood` (0.0.30) from [blood-lang.org](https://blood-lang.org/). Then, from the source directory:

    cd blood
    blood check
    blood test
    blood build fiveed.app.main -o 5ed

The checks are:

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

See [Getting started](docs/getting-started.md) for build details and where files live, and [Documentation](docs/README.md) for the user guide.

5ed is an [MIT-licensed](LICENSE) fork of [4coder](https://github.com/4coder-archive/4coder) by Allen Webster, with contributions to 4coder from Casey Muratori, Alex “insofaras” Baines, Yuval Dolev, and Ryan Fleury.
