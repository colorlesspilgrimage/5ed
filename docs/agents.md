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
| `Control+Shift+C` | `agent_copy_screen` | Copies the text of the screen to the clipboard. |
| `Control+Shift+F` | `agent_follow_toggle` | Turns follow mode on or off (see below). |
| `Shift+PageUp`, `Shift+PageDown` | `agent_scroll_page_up`, `agent_scroll_page_down` | Scroll through the output the program already wrote. |
| `Control+Shift+W` | `agent_close` | Closes the pane. |
| `Alt+A` | `agent_open` | Opens an agent. |
| `Alt+F4` | `exit_5ed` | Quits 5ed. |

The map has no other keys. In particular, `Control+K`, `Control+U`, `Control+R` and the other keys that a shell or an agent uses go to the program. Use `Control+,` to get back to your files, and the usual keys work there.

The mouse wheel scrolls the output back. A line shows how many lines back you are. Typing a key takes you to the end. When the program draws a full screen of its own (an editor, a pager), there is no history to scroll, and the wheel sends the arrow keys to the program instead.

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

The reload is on by default. Set `reload_changed_files = false;` in `config.5ed` to go back to the old behaviour, where 5ed only prints a message. See [Configuration](config.md). Files that are not open are not opened by 5ed when an agent changes them. Open them with the usual commands.

### Follow mode

With follow on, the editor panel jumps to the file the agent changed last, at the first changed line, so you watch the edits as they come. It is off by default. `Control+Shift+F` (`agent_follow_toggle`) turns it on, and `agent_follow_edits = true;` in `config.5ed` starts 5ed with it on.

Follow is for watching. When you press a key or click in an editor panel, follow turns itself off and 5ed prints a message, so it never moves the file you are working in. Keys in the agent pane do not turn it off. The editor panel it moves is the one you used last.

## When the program ends

The pane stays, with the last output and a line saying the exit code. `Enter` starts the program again with the same settings. `Control+Shift+W` closes the pane.

If the program cannot be run (it is not installed, or the directory is wrong), the pane says so in the same way.

## What the terminal does and does not do

It behaves like `xterm` for the programs that matter here. It does 16, 256 and true colors, bold, dim, underline, inverse and strike-through, the alternate screen, scroll regions, line-drawing characters, wide characters (CJK, emoji), bracketed paste and the usual status replies. It is tested against recorded output of `vim`, `less`, `nano`, `top` and `ls`, and against `tmux` as a second implementation.

It does not do these:

- The mouse is not sent to the program, and there is no selection with the mouse. Use `agent_copy_screen`.
- Text is not reflowed when you resize the pane. Lines keep their place at the top left.
- Italic and blinking text are drawn as plain text. Accents and other combining characters are dropped.
- Images (sixel and the like) and hyperlinks are not shown.
