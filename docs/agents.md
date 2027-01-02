# Agent panes

An agent pane runs a program on a terminal inside a 5ed panel. The program is a coding agent such as Claude Code or Codex. You talk to it in the pane, and you keep the editor beside it. 5ed does not know what the program is. Any program that runs in a terminal works.

## Set up the agents

Agents are listed in `config.5ed`, in the key `agents`. The shipped file has two:

```
agents = {
    .claude = { .command = "claude" },
    .codex  = { .command = "codex" },
};
```

Each agent has a name (`.claude`) and these fields:

| Field | Meaning |
| --- | --- |
| `.command` | The program to run. It is looked up in `PATH`. Required. |
| `.args` | Its arguments, as a list of strings: `.args = { "--model", "x" }`. |
| `.cwd` | The directory to run in. A relative name is relative to the project directory. Without it the program runs in the project directory, or in the current directory of the editor when no project is loaded. |
| `.env` | Environment variables, as `.NAME = "value"`. They are added to the environment of 5ed. |

The program also gets `TERM=xterm-256color` and `COLORTERM=truecolor`.

Only the `config.5ed` of the user counts. A `project.5ed` cannot add an agent, because opening a project must not start a program.

5ed reads the file at startup. A change of the agents needs a restart, like every other key.

## Open and close a pane

`Alt+A` (`agent_open`) lists the agents. Pick one. 5ed splits the active panel, shows the agent on the right and moves the focus to it. The program starts when the pane is first drawn, so it knows the size of the pane from its first line of output. An agent that is already open is shown again. It is not started a second time.

`agent_open_1` to `agent_open_4` open the first to fourth agent of the file without the list. They have no key. Bind them in `bindings.5ed` if you want one (see [Key bindings](bindings.md)).

`Control+Shift+W` (`agent_close`) ends the program, then closes the panel and the buffer. Killing the buffer (`kill_buffer`) does the same. The program gets a hangup, which is the normal way to ask a terminal program to quit. A program that ignores it is killed after a fifth of a second. Quitting 5ed ends every agent the same way.

At most 8 agent panes are open at once.

The buffer of a pane is named `*agent: NAME*`. It has no text. You cannot edit it. It appears in the buffer list, and you can show it in any panel.

## Work in the pane

The pane sends every key to the program: letters, `Control` and `Alt` combinations, the arrow keys, `F1` to `F20`, `Escape`, `Tab`. A few chords belong to 5ed. They are the map `keys_agent` in `bindings.5ed`:

| Key | Command | Does |
| --- | --- | --- |
| `Control+,` | `change_active_panel` | Moves the focus to the next panel. This is how you leave the pane. |
| `Control+Shift+,` | `change_active_panel_backwards` | Moves the focus to the previous panel. |
| `Control+Shift+V`, `Shift+Insert` | `agent_paste` | Pastes the clipboard. |
| `Control+Shift+C` | `agent_copy_screen` | Copies the selected text. With nothing selected, it copies the text of the screen. |
| `Control+Shift+F` | `agent_follow_toggle` | Turns follow mode on or off (see below). |
| `Shift+PageUp`, `Shift+PageDown` | `agent_scroll_page_up`, `agent_scroll_page_down` | Scroll through the output the program already wrote. |
| `Control+Shift+W` | `agent_close` | Closes the pane. |
| `Alt+A` | `agent_open` | Opens an agent. |
| `Alt+G` | `git_open` | Opens the git panel. |
| `Alt+X` | `command_lister` | Lists every command, so any command works while the pane has the focus. |
| `Alt+Shift+X` | `project_command_lister` | Lists the commands of the project. |
| `Alt+O` | `open_in_other` | Opens a file in another panel. |
| `Alt+\` | `quick_swap_buffer` | Swaps to the last buffer. |
| `Alt+F4` | `exit_5ed` | Quits 5ed. |

The map has no other keys. In particular, `Control+K`, `Control+U`, `Control+R` and the other keys that a shell or an agent uses go to the program. The `Alt` chords above are the ones a shell or an agent does not use. Use `Alt+X` to run any other command from the pane, or `Control+,` to get back to your files, and the usual keys work there. A command that acts on the active buffer acts on the pane's buffer, so run it from an editor panel. To give a chord to 5ed or to the program, edit `keys_agent` in `bindings.5ed`.

The mouse wheel scrolls the output back. A line shows how many lines back you are. Typing a key takes you to the end. When the program draws a full screen of its own (an editor, a pager), there is no history to scroll, and the wheel sends the arrow keys to the program instead. A program that asked for the mouse gets the wheel instead (see below).

### The mouse

A program can ask the terminal to report the mouse: `vim`, `htop`, `tmux` and many agent screens do. When it has, a click, a drag, a release and a wheel step in the pane go to the program, at the cell where they happened, with `Shift`, `Alt` and `Control` as the program sees them. All three buttons are reported. 5ed speaks the common encodings (the classic bytes, UTF-8, urxvt and SGR) and the modes of the program: buttons only, buttons with a drag, or all motion. All motion is reported only while the pane has the focus.

Hold `Shift` while you click to ignore the program's request and select text instead, as in `xterm`. `Control` with the wheel still changes the text size.

When the program has not asked for the mouse, the mouse selects text:

- Press the left button and drag to select. The text is highlighted in the highlight color of the theme. Dragging above or below the pane scrolls the output.
- A double click selects a word: letters, digits and `_ - . / ~`. Drag after it to extend by words.
- A triple click selects a line. Drag after it to extend by lines.
- A click without a drag removes the selection, and so does typing a key into the program or a change of screen (the program started or left a full screen).
- `Control+Shift+C` (`agent_copy_screen`) copies the selection to the clipboard. The selection is not copied when you release the button, so it does not replace the clipboard unless you ask. With no selection, the command copies the screen.

The selection follows the text when new output scrolls the picture, and it can reach into the scrollback. The text is copied line by line, without the spaces at the end of a line. A long line that the program wrapped at the edge of the pane is copied as one line, with no break where it wrapped.

A paste reaches the program as a paste when it asked for that (most agents do), so a multi-line text does not run line by line. Otherwise a new line in the text is sent as `Enter`.

The text size of the pane is the size of the face of its buffer, like every panel. `Control` with the mouse wheel changes it. The program is told the new size in cells. Use a monospaced font.

## Watch the agent work

The agent edits your files on disk. 5ed checks the open files four times a second. When a file changed on disk and its buffer has no unsaved changes, 5ed reloads the buffer:

- The reload changes only the part of the text that differs. A cursor before the change stays where it is, and the lines after the change move with it.
- The changed lines fade in a highlight for a second and a half.
- The reload is one edit. `Control+Z` (undo) takes it back, and redo brings it again.
- The buffer is marked as saved, because it has the text of the file.

A buffer that has unsaved changes is never touched. 5ed prints "Modified externally, and it has unsaved changes" to `*messages*` and leaves the text and the `!` mark on the buffer. You choose what happens:

- Keep your text: save it, and your version replaces the agent's.
- Take the agent's version: `reload_from_disk` replaces the buffer with the file as one edit. Undo brings your unsaved text back.

The reload is on by default. Set `reload_changed_files = false;` in `config.5ed` to go back to the old behaviour, where 5ed only prints a message. See [Configuration](config.md). Files that are not open are not opened by 5ed when an agent changes them, unless you ask for it (next section).

### Open the files the agent makes

Set `agent_open_touched_files = true;` in `config.5ed` and 5ed opens a text file that the agent writes and that is not open yet. It is off by default. 5ed watches the directory the agent runs in (its `cwd`) and the directories below it. It opens a file when the program has finished writing it or has moved it into place. The file opens as a buffer. It does not take a panel, so it does not move you. With [follow mode](#follow-mode) on, the editor panel shows it. A message in `*messages*` names each file it opened.

- Only text files are opened: not larger than 2 MB, with no NUL byte in the first 8 KB. Names that start with `.` and names that end with `~` are left out.
- Directories that start with `.` (such as `.git`) are not watched, nor are the dependency and cache directories that Node and Python create.
- A pane opens at most 32 files. A file it opened once is not opened again after you close it.
- At most 4096 directories are watched. A message says when a tree is larger.
- It sees files that the agent writes. It cannot see files the agent only reads. A file that is open is not affected: the reload above handles it.

### Follow mode

With follow on, the editor panel jumps to the file the agent changed last and plays the change as if the agent were typing it. Text the agent removed stays on screen struck through, and the agent erases it from the end. Then the new text appears and the cursor moves through it to the end. Each new character fades in over about a sixth of a second. New text comes in at 80 characters a second and removed text goes at 120, faster for a long change. New text never takes longer than 3 seconds, and removed text never longer than 2. The panel scrolls to keep the cursor in view. A change that only removes or only adds whole lines plays line by line. A file that the agent newly created is not animated. If another change arrives, or you press a key or click, the change finishes at once. Follow is off by default. `Control+Shift+F` (`agent_follow_toggle`) turns it on, and `agent_follow_edits = true;` in `config.5ed` starts 5ed with it on.

While the change plays, a tag with the name of the agent that made it sits right of the cursor (above it, near the right edge), and the cursor is a small pixel figure for that agent. It is the orange Claude mascot when the agent's name contains `claude`, and a light blob with a `>_` when it contains `codex`. When the name contains neither, its command decides. Other agents keep the normal cursor. 5ed cannot see which program wrote a file, so it guesses. It picks the agent whose pane shows the name of the file (Claude Code prints `Update(demo.c)`, and Codex names the files it patches). If that does not settle it, it picks an agent whose directory holds the file. If there is still a tie, it picks the agent that printed last.

While follow is on, the status bar of every panel shows a dot and the word `Follow` after the focused surface, so you can tell it is on.

Every running agent is listed after that. While the agent's pane is printing, a small pixel orbit comet spins beside its name and the word `working` shimmers, and the agent pane's footer shows a larger orbit with the pane status under it. When the agent has printed nothing for a second and a half, the comet gives way to a dim dot in the agent's color: orange for Claude, light for Codex, blue for the others. So you can see which agents are busy when several work at once. A status bar that is too narrow keeps the comet and drops `working`, then the focus name and file, rather than cutting the line.

Follow is for watching. When you press a key or click in an editor panel, follow turns itself off and 5ed prints a message, so it never moves the file you are working in. Keys in the agent pane do not turn it off. The editor panel it moves is the one you used last.

## When the program ends

The pane stays, with the last output and a line saying the exit code. `Enter` starts the program again with the same settings. `Control+Shift+W` closes the pane.

If the program cannot be run (it is not installed, or the directory is wrong), the pane says so in the same way.

## What the terminal does and does not do

It behaves like `xterm` for the programs that matter here. It does 16, 256 and true colors, bold, dim, underline, inverse and strike-through, the alternate screen, scroll regions, line-drawing characters, wide characters (CJK, emoji), bracketed paste and the usual status replies. It is tested against recorded output of `vim`, `less`, `nano`, `top` and `ls`, and against `tmux` as a second implementation.

It does not do these:

- Mouse reports are sent for the focused pane only (a program that asks for all motion gets no hover reports while another panel has the focus).
- The screen is reflowed when the pane gets another width: a line that the program wrapped is laid out again at the new width, in the screen and in the scrollback, and the cursor stays on its character. A program that draws its own screen (it uses the alternate screen, as `vim` and `less` do) is not reflowed. It redraws when it gets the new size. A program that draws on the main screen with cursor movement can look wrong for a moment after a resize, until it redraws. The selection is cleared when the width changes.
- Italic and blinking text are drawn as plain text. Accents and other combining characters are dropped.
- Images (sixel and the like) and hyperlinks are not shown.
