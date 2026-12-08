# The git panel

`Alt+G` (`git_open`) opens a git panel next to the editor. It is modelled on [LazyGit](https://github.com/jesseduffield/lazygit): boxes for the status, the changed files, the branches, the commits and the stashes on the left, and on the right a box that shows the diff or the log of the selected line. The keys are LazyGit's, so `j` and `k` move, `Tab` changes box, and `q` closes the panel.

5ed draws the panel itself, so it uses your font, your theme and your mouse. It reads the repository by running the `git` program, so what you see is what `git` reports, with your own git configuration, hooks and attributes. `git` must be installed.

This is the first stage. The panel shows the repository and opens files; it does not change the repository yet. Staging, committing, branches, remotes and history come in the next stages (see item 12 of the [roadmap](../ROADMAP.md)). Until then, use the shell or an [agent pane](agents.md) for those.

## Open and close

- `Alt+G` opens the panel for the repository of the file you are editing. With no file, it uses the project directory. The panel takes most of the width of the window.
- `Alt+G` in the panel closes it. So does `q`.
- Not in a repository: the panel says so and shows the error from `git`.
- The panel reads the repository again each time you come back to it from another panel, so a commit made in a terminal shows up. `R` reads it again at any time.

## The boxes

| Box | Key | Shows |
| --- | --- | --- |
| Status | `1` | The repository, the branch, and how far it is ahead of or behind its upstream |
| Files | `2` | Every changed file: staged changes in green, changes in the work tree in red, new files as `??`, conflicts in yellow, renames as `old -> new` |
| Branches | `3` | The local branches, the current one first and in green, with how far each is from its upstream |
| Commits | `4` | The last 300 commits of the current branch: the short hash, the branches and tags that point at it, and the first line of the message. Merges have a red hash |
| Stash | `5` | The stashes |

The box on the right shows the diff of the selected file (the changes in the work tree, then the staged ones), the log of the selected branch, the commit with its changed files and diff, or the stash. A new file is shown as all added.

The two letters in front of a file are the same as in `git status --short`: the first is the state in the index (what is staged), the second the state in the work tree. `M` is modified, `A` added, `D` deleted, `R` renamed, `?` new, `U` conflict.

## Keys

| Key | Does |
| --- | --- |
| `j`, `k`, `Down`, `Up` | Move in the box |
| `<`, `>`, `Home`, `End` | First and last line |
| `Tab`, `l`, `]`, `Right` | Next box |
| `Shift+Tab`, `h`, `[`, `Left` | Previous box |
| `1` to `5` | Go to a box |
| `PageDown`, `PageUp` | Scroll the box on the right |
| `Enter` | In the files box: open the file in the editor panel |
| `R` | Read the repository again |
| `?` | Show the key list in the box on the right |
| `q` | Close the panel |
| `Ctrl+,` | Move to the next panel (the panel passes this and `Alt+A` and `Alt+F4` on to 5ed) |

The mouse works too: a click selects a line and its box, and the wheel moves in a box or scrolls the box on the right.

In a narrow panel (under 80 columns) the panel shows the selected box on top and the box on the right below it.

## Limits

- `git` runs in the editor's main loop with a time limit (10 s for the status, 5 s for the rest), so a very large repository can make the editor wait for a moment. A later stage moves the slow commands to a worker.
- The files box is a flat list; LazyGit's default is a tree. The commit box has no graph yet.
- `git` is never given a terminal, a password prompt or an editor. A command that needs one fails and says so; 5ed never stores a credential.
- The commit box shows 300 commits and the diff box 2 MB of text.
