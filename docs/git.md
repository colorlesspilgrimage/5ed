# The git panel

`Alt+G` (`git_open`) opens a git panel next to the editor. It is modelled on [LazyGit](https://github.com/jesseduffield/lazygit): boxes for the status, the changed files, the branches, the commits and the stashes on the left, and on the right a box that shows the diff or the log of the selected line. The keys are LazyGit's, so `j` and `k` move, `Tab` changes box, and `q` closes the panel.

5ed draws the panel itself, so it uses your font, your theme and your mouse. It reads the repository by running the `git` program, so what you see is what `git` reports, with your own git configuration, hooks and attributes. `git` must be installed. Two settings in the repository's configuration are not used, because they run programs when the panel only reads: `core.fsmonitor` is turned off, and diffs are shown without external diff programs or `textconv` drivers. Hooks still run on commit and the other commands that change the repository, and clean and smudge filters (such as Git LFS) still run. Like `git`, the panel refuses a repository that another user owns unless `safe.directory` allows it.

The panel shows the repository, stages and unstages files, discards changes, commits and amends, and works with branches, remotes and tags: checkout, new, rename, delete, merge, rebase, fetch, pull and push. It also changes history (reset, revert, cherry-pick, reword, drop, squash, fixup, move) and keeps stashes. It stages by hunk and by line, filters the lists, draws the commit graph, lists worktrees and submodules, and has a menu of the commands of each box. [Three keys in `config.5ed`](config.md#git-panel) set the number of commits, the graph and the width.

## Open and close

- `Alt+G` opens the panel for the repository of the file you are editing. With no file, it uses the project directory. With the framed chrome (`style_workspace_chrome = 2`, the default) the panel fills the work area like a pane, so nothing shows beneath it; other themes draw it at `git_panel_width_percent` of the window.
- `Alt+G` in the panel closes it. So does `q`.
- Not in a repository: the panel says so and shows the error from `git`.
- The panel reads the repository again each time you come back to it from another panel, so a commit made in a terminal shows up. `R` reads it again at any time.

## The boxes

| Box | Key | Shows |
| --- | --- | --- |
| Status | `1` | The repository, the branch, and how far it is ahead of or behind its upstream |
| Files | `2` | Every changed file: staged changes in green, changes in the work tree in red, new files as `??`, conflicts in yellow, renames as `old -> new`. `[` and `]` change the list to the [submodules](#worktrees-and-submodules) |
| Branches | `3` | The local branches, the current one first and in green, with how far each is from its upstream. `[` and `]` change the list to the remote branches, the tags and the [worktrees](#worktrees-and-submodules) |
| Commits | `4` | The last 300 commits of the current branch (`git_panel_commit_count`): the branch graph (`git_panel_graph`), the short hash, the branches and tags that point at it, and the first line of the message. Merges have a red hash |
| Stash | `5` | The stashes |

The box on the right shows the diff of the selected file (the changes in the work tree, then the staged ones), the log of the selected branch, the commit with its changed files and diff, or the stash. A new file is shown as all added.

The two letters in front of a file are the same as in `git status --short`: the first is the state in the index (what is staged), the second the state in the work tree. `M` is modified, `A` added, `D` deleted, `R` renamed, `?` new, `U` conflict.

## Keys

| Key | Does |
| --- | --- |
| `j`, `k`, `Down`, `Up` | Move in the box |
| `<`, `>`, `Home`, `End` | First and last line |
| `Tab`, `l`, `Right` | Next box |
| `Shift+Tab`, `h`, `Left` | Previous box |
| `[`, `]` | Previous and next box. In the branches box: the previous and next list (branches, remotes, tags, worktrees). In the files box: files and submodules |
| `1` to `5` | Go to a box |
| `PageDown`, `PageUp` | Scroll the box on the right |
| `Enter` | In the files box: stage by hunk and by line. In the commits box: show the files of the commit |
| `Escape` | Leave the files of a commit or the staging view; cancel a question or the commit message |
| `/` | Filter the box. A box asks for the text; `Enter` keeps only the lines that have it (the case does not matter), and the title of the box shows the filter. `Escape` clears the filter of the box. Each box keeps its own filter. While a filter hides lines, the stage-all key (`a`), moving a commit and cherry-pick ask you to clear it first, because they act on the whole list. The graph is not drawn in a filtered list. |
| `-` | Go back to the repository above, when the panel is in a submodule. |
| `x` | A menu of the commands of the box: `j` and `k` choose, `Enter` does it |
| `Ctrl+R`, `R` | Read the repository again (`R` in the branches box renames the branch) |
| `?` | Show the key list in the box on the right |
| `q` | Close the panel |
| `Ctrl+,` | Move to the next panel (the panel passes this and `Alt+A` and `Alt+F4` on to 5ed) |

## Changing files and committing

These keys work in the files box (`2`). Every command that changes something is shown in the command log, in the box at the bottom right, so you can see exactly what `git` ran: `git --literal-pathspecs add -- main.cpp`.

| Key | Does |
| --- | --- |
| `space` | Stage the file. A file that is fully staged is unstaged instead. A file with both staged and unstaged changes (`MM`) is staged first. |
| `a` | Stage everything. When everything is staged already, unstage everything. |
| `c` | Commit what is staged. A box asks for the summary line; `Tab` goes to the description, where `Enter` starts a new line. `Enter` in the summary, or `Ctrl+Enter` in either field, commits. `Ctrl+V` pastes. `Escape` cancels. |
| `A` | Amend: put what is staged into the last commit and keep its message (asks first). |
| `d` | Discard the changes of the file, staged and in the work tree. A new file is deleted. It asks first, and it cannot be undone. |
| `i` | Add a new file to `.gitignore` at the top of the repository. |
| `e` | Open the file in the editor panel. |
| `Enter` | Stage by hunk and by line (below). |
| `s` | Stash all changes, new files too (a box asks for a message). |

If the commit fails (no `user.name` set, a hook that says no), the box stays open with your text and the command log shows why. The message goes to `git commit -F -` on its standard input, so quotes, `$` and backticks in it are just text.

The commit command and the others run in the main loop, like the reads. A hook that waits for input is cut off after 60 seconds.

## Branches, remotes and tags

These keys work in the branches box (`3`). `[` and `]` choose the list: the local branches, the remote branches (`origin/main`), or the tags. Each list keeps its own cursor.

| Key | Does |
| --- | --- |
| `space` | Check out the branch. On a remote branch it makes a local branch that tracks it, or checks out the local branch of that name if there is one. On a tag it checks out the commit (the head is detached). |
| `n` | New branch, started from the selected branch or tag, and checked out. A box asks for the name. |
| `R` | Rename the local branch. |
| `d` | Delete the branch or the tag (asks first). A branch that is not merged asks a second time before it is deleted with `-D`. On a remote branch it deletes the branch on the remote. The checked out branch cannot be deleted. |
| `M` | Merge the selected branch into the current one (asks first). |
| `r` | Rebase the current branch onto the selected one (asks first). |

Everywhere in the panel:

| Key | Does |
| --- | --- |
| `f` | Fetch all remotes and prune the branches that are gone from them (in the commits box `f` is fixup). |
| `p` | Pull: fetch and merge the upstream branch. |
| `P` | Push the current branch. A branch with no upstream asks first, then pushes with `--set-upstream` so it has one. If the remote has commits you do not have, the push is refused and the panel asks if you want to force push. A force push uses `--force-with-lease`, which stops if the remote changed since your last fetch. |
| `m` | A merge, rebase, cherry-pick or revert that stopped is in progress: choose `c` to continue, `a` to abort, or `s` to skip (not for a merge). |

Fetch, pull, push and the delete of a remote branch run in the background and say `Running: ...` in the bar, so the editor and the panel stay responsive. They stop after 2 minutes. One runs at a time. Everything else runs at once.

When a merge or a rebase stops on a conflict, the status box says `IN PROGRESS: merge`, and the files with conflicts are in yellow, marked `UU` (both changed), `AA` (both added), `DU` and so on. `Enter` opens one in the editor, at the first `<<<<<<<` marker. Edit the file, stage it with `space`, and press `m` then `c` to continue. `git` is given `GIT_EDITOR=true`, so continuing a merge takes the message that `git` proposes.

## Worktrees and submodules

The branches box has a fourth list, **Worktrees** (`[` and `]` choose it): the folders that `git worktree list` shows, with the branch of each. The worktree that the panel is in is green. These keys work there:

| Key | Does |
| --- | --- |
| `space`, `Enter` | Go into the worktree: the panel reads that folder from now on (its files, branches and commits), and the list shows where you are. The editor does not move. |
| `n` | Add a worktree. A box asks for the folder, which starts with `../` so it is next to the repository; `git worktree add` makes a new branch with the name of the folder. If that branch exists, `git` says so in the command log and the box stays open. |
| `d` | Remove the worktree and its folder (asks first). `git` refuses when the worktree has changes that are not committed, or is locked, and the command log says why. |
| `D` | Remove it with `--force` (asks first). |

The files box has a second list, **Submodules** (`[` and `]` choose it), from `git submodule status`. A line has the path, the short hash, the description and the state: `not initialized`, `modified` (another commit than the one that the repository records) or `conflict`. The box on the right shows the status of the submodule.

| Key | Does |
| --- | --- |
| `space`, `Enter` | Go into the submodule: the panel works in it, as in a worktree. A submodule that is not initialized says so. |
| `u` | Initialize and update the submodule (`git submodule update --init`). It runs in the background, as fetch does. |
| `-` | Go back to the repository above (works in any box). |

The two lists are read only when they are shown, so the panel runs no extra command when you do not use them.

## History

These keys work in the commits box (`4`). Commits are named by their hash, so a key acts on the commit under the cursor even when the list was read again.

| Key | Does |
| --- | --- |
| `space` | Check out the commit. The head is detached; make a branch with `n` to keep working there. |
| `n` | New branch that starts at the commit. |
| `r` | Reword: a box with the summary and the description of the commit; `Enter` or `Ctrl+Enter` saves. |
| `d` | Drop the commit from the branch (asks first). |
| `s` | Squash the commit into the commit before it (older). The two messages are joined (asks first). |
| `f` | Fix up: the same, and the message of the older commit stays (asks first). |
| `e` | Edit: the rebase stops at the commit. Change it (amend with `A` in the files box, or make more commits), then press `m` and `c` to continue. |
| `Ctrl+K`, `Ctrl+J` | Move the commit up (newer) or down (older) by one place. |
| `F` | Commit what is staged as `fixup! ...` of this commit. Later `git rebase -i --autosquash` folds it in. |
| `g` | Reset the branch to the commit: `s` soft (the changes stay staged), `m` mixed (the changes stay in the work tree), `h` hard (asks again, because uncommitted changes are lost). |
| `t` | Revert the commit: a new commit that undoes it (asks first). |
| `C` | Mark the commit for a cherry-pick (its hash turns blue). `C` again unmarks it. |
| `V` | Cherry-pick the marked commits onto the current branch, oldest first. |

Reword, drop, squash, fixup, edit and move run `git rebase -i --autostash`. The todo list is changed by a one-line `sed` command that 5ed gives to `git` (`GIT_SEQUENCE_EDITOR`), so no editor opens. Your uncommitted changes are stashed for the rebase and put back. The panel refuses these when a merge commit is among the commits it would rewrite, because a rebase would flatten the merge; use the shell for that. A conflict stops the rebase like any other: the status box says `IN PROGRESS`, and `m` continues or aborts.

The stash box (`5`): `space` applies the stash, `g` pops it (applies and drops), `d` drops it (asks first). In the files box, `s` stashes all changes, new files too, with an optional message.

`z` (in any box) undoes the last move of the branch, using the reflog: after a commit, the commit goes and its changes stay staged; after a checkout, you go back to the branch you left; after anything else (a reset, a merge, a rebase) the branch goes back with `git reset --keep`, which stops instead of losing uncommitted changes. It asks first. `z` again undoes the undo.

### Staging by hunk and by line

`Enter` on a file in the files box shows its diff in the box on the right, with a cursor. It shows the changes that are not staged; `Tab` shows the staged ones instead.

| Key | Does |
| --- | --- |
| `j`, `k`, `Down`, `Up` | Move one line |
| `[`, `]` | Previous and next hunk |
| `a` | Choose the whole hunk (the cursor is the hunk; `j` and `k` move by hunk). `a` again goes back to lines. |
| `v` | Start a range at this line; move to choose the lines in between. `v` again ends it. |
| `space` | Stage the chosen lines. When the staged changes are shown, unstage them. |
| `Tab` | Show the staged or the unstaged changes of the file |
| `Escape`, `Enter`, `q` | Back to the file list |

Only the lines that start with `+` or `-` can be chosen. The panel makes a patch of the chosen lines and runs `git apply --cached --recount` on it (with `--reverse` to unstage), and the command log shows that. A removed line that you do not choose stays in the file as it was; an added line that you do not choose is left out. That means that staging only `+new` of a pair of `-old` and `+new` adds the new line and keeps the old one. A new (untracked) file has no hunks: stage it whole with `space`. A conflicted file is resolved in the editor first.

In the commits box, `Enter` lists the files that the commit changed (`A` added, `M` modified, `D` deleted, `R` renamed), and the box on the right shows the diff of the selected one. `Escape` goes back to the commits.

The mouse works too: a click selects a line and its box, and the wheel moves in a box or scrolls the box on the right.

In a narrow panel (under 80 columns) the panel shows the selected box on top and the box on the right below it.

## Limits

- The panel refreshes the repository in the background. You can switch panels or close the Git panel while it loads. Commands that use the selection wait for the refresh to finish.
- Showing a diff, checking out a branch, merging, or committing can briefly pause the editor. The time limits are 10 seconds for status, 5 seconds for other reads, and 60 seconds for local changes. Fetch, pull, and push run in the background.
- The files box is a flat list; LazyGit's default is a tree.
- `git` is never given a terminal, a password prompt or an editor (`GIT_EDITOR` is `true`). A command that needs one fails and says so; 5ed never stores a credential.
- The commits box shows 300 commits (`git_panel_commit_count` changes it, up to 5000) and the diff box 2 MB of text.
