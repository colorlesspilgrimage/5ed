# 5ed

A keyboard-driven code editor for Linux with split panes, built-in Git, and terminals for shells and coding agents.

[Download 5ed](https://github.com/colorlesspilgrimage/5ed/releases/latest) · [Getting started](docs/getting-started.md) · [Documentation](docs/README.md)

![5ed editing two C++ files side by side in the command deck theme](docs/screenshots/split-editor.png)

## Features

- **Edit in split panes.** Keep related files in view, jump to definitions, and search across open buffers.
- **Build and fix errors.** Run a project build and jump from compiler errors to the relevant line.
- **Work with Git.** Review diffs, stage individual hunks, commit, and switch branches in the [Git panel](docs/git.md).
- **Run tools beside your code.** Open a shell, Claude Code, or Codex in a [terminal pane](docs/agents.md). Open files without unsaved edits reload when a tool changes them on disk.
- **Make it yours.** Set your own [key bindings](docs/bindings.md) and switch [themes](docs/themes.md) from the editor.

## Screenshots

![The Git panel showing changed files, branches, recent commits, and a diff beside the source](docs/screenshots/git-panel.png)

*Review a diff and see recent commits with the Git panel.*

![An agent pane showing a session's output beside two source files](docs/screenshots/agent-pane.png)

*Run a build or an agent while keeping the source in view.*

![The command lister showing command ids, key-chord badges and the selected command's description](docs/screenshots/command-lister.png)

*Find any command by name, with its key chord beside it.*

![The theme picker with palette swatches per row and a live preview of the selected theme](docs/screenshots/theme-picker.png)

*Preview a theme's chrome and syntax colours before choosing it.*

![A failed build: the verdict line over the compiler output, and the lines it names marked in the code](docs/screenshots/build-failure.png)

*Jump from a failed build to the lines it names.*

![The start screen with recent projects, primary actions and recent commits](docs/screenshots/start-screen.png)

*Open a recent project or a file from the start screen.*

## Install

5ed runs on Linux (x86-64) with Wayland. [GitHub Releases](https://github.com/colorlesspilgrimage/5ed/releases/latest) has DEB, RPM, Flatpak, and standalone tarball downloads. See [Getting started](docs/getting-started.md) for install instructions or [build from source](docs/getting-started.md#build) with Cargo. 5ed 2.0 is written in Rust. The last C++ release, 1.1.0, remains on the [releases page](https://github.com/colorlesspilgrimage/5ed/releases) as the rollback point.

5ed is an [MIT-licensed](LICENSE) fork of [4coder](https://github.com/4coder-archive/4coder) by Allen Webster, with contributions to 4coder from Casey Muratori, Alex “insofaras” Baines, Yuval Dolev, and Ryan Fleury.
