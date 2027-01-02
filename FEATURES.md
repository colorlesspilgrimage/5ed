# Features

5ed is a keyboard-driven text editor for Linux. The editor is written in
Blood, in the packages under `blood/pkg/` (`fiveed.core`, `fiveed.config`,
`fiveed.git`, `fiveed.project`, `fiveed.syntax`, `fiveed.agentterm`,
`fiveed.proc`, `fiveed.app`). The Rust crates used as the reference during the
port and the legacy C++ editor were retired at the cutover.

## Highlights

- **Command-driven editing.** Every action is a command, reachable by name from
  the command lister (`Space x`) or through the two-level Space leader (`Space`
  then a group letter then the command key), and rebindable in `bindings.5ed`.
  No Control, Alt or function-key chords. See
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
- **Agents.** Run Claude Code, Codex or another tool in the background, message
  it from a prompt, and read its output in the `*agent*` buffer. See
  [Agents](docs/agents.md).
- **Editing modes.** The cursor-and-mark mode and a notepad-like edit mode. See
  [Notepad-like mode](docs/notepad-mode.md).

## Build and test

Install the Blood toolchain pinned in `blood/workspace.blood` (0.0.30) from
[blood-lang.org](https://blood-lang.org/). No C or graphics development
packages are needed.

    cd blood
    blood check
    blood test
    blood build fiveed.app.main -o 5ed

Run the checks:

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

See [Getting started](docs/getting-started.md) for build details and where
files live, and [Documentation](docs/README.md) for the full user guide.
