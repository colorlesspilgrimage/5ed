# Agents

An agent is a program such as Claude Code or Codex that you send messages to. It runs in the background, on a terminal of its own, while you keep editing. 5ed does not know what the program is. Any program that runs in a terminal works.

The agent's output goes to a read-only buffer named `*agent*`, and the status bar shows whether it is working. There is no agent pane: nothing takes a panel from your editor.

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

## Message the agent

`Space a m` (`agent_message`) opens a one-line prompt titled **Message agent**. Type your message and press `Return`. 5ed writes the text and a new line to the agent's input. If no agent is running, 5ed starts the first agent of the file first, so the first message also starts the program.

`Space a l` (`agent_open`) lists the agents of `config.5ed`. Pick one and 5ed makes it the active agent, starts it in the background, and opens the Message agent prompt. Use it when the file has more than one agent and you want a specific one.

`agent_open_1` to `agent_open_4` select the first to fourth agent of the file without the list and ask for a message. They have no key. Bind them in `bindings.5ed` if you want one (see [Key bindings](bindings.md)).

There is one agent session at a time. Starting or choosing another agent ends the previous one.

`Space a k` (`agent_close`) ends the program. It gets a hangup, which is the normal way to ask a terminal program to quit. A program that ignores it is killed after a fifth of a second. Quitting 5ed ends the agent the same way.

## Read the output

What the agent prints is mirrored into the buffer `*agent*`. It is a read-only buffer: you cannot type into it, and it is never saved. It appears in the buffer list (`Space f b`), and you open it like any other buffer: pick `*agent*` and the active panel shows it. Picking your file again swaps it back.

The buffer holds the text of the agent's terminal as plain text, without escape codes: the lines the program drew, including its scrollback, up to the last 5000 rows. It is replaced as new output arrives, so the newest text is always at the bottom. The terminal is 240 columns wide, so a wider line is wrapped at 240 columns in the terminal and in `*agent*`.

## The status bar

While the agent is printing, the status bar shows a small pixel orbit comet beside the agent's name and the word `working` shimmers. When the agent has printed nothing for a second and a half, the comet gives way to a dim dot in the agent's color: orange for Claude, light for Codex, blue for the others. So you can see the agent is busy without looking at its output.

The name and dot sit in the status bar of every panel while the session runs. A status bar that is too narrow keeps the comet and drops `working`, then the focused surface and file, rather than cutting the line.

## When the program ends

The agent's segment leaves the status bar, and the message line notes `agent NAME exited (CODE)`. The last output stays in `*agent*`. Sending another message starts the program again with the same settings.

If the program cannot be run (it is not installed, or the directory is wrong), the message line names the agent, and the next message tries again.

## Watch the agent work

The agent edits your files on disk. 5ed checks the open files four times a second. When a file changed on disk and its buffer has no unsaved changes, 5ed reloads the buffer:

- The reload changes only the part of the text that differs. A cursor before the change stays where it is, and the lines after the change move with it.
- The changed lines fade in a highlight for a second and a half.
- The reload is one edit.
- The buffer is marked as saved, because it has the text of the file.

A buffer that has unsaved changes is never touched. 5ed prints "Modified externally, and it has unsaved changes" to `*messages*` and leaves the text and the `!` mark on the buffer. You choose what happens:

- Keep your text: save it, and your version replaces the agent's.
- Take the agent's version: `reload_from_disk` replaces the buffer with the file as one edit.

The reload is on by default. Set `reload_changed_files = false;` in `config.5ed` to go back to the old behaviour, where 5ed only prints a message. See [Configuration](config.md). Files that are not open are not opened by 5ed when an agent changes them, unless you ask for it (next section).

### Open the files the agent makes

Set `agent_open_touched_files = true;` in `config.5ed` and 5ed opens a text file that the agent writes and that is not open yet. It is off by default. 5ed watches the directory the agent runs in (its `cwd`) and the directories below it. It opens a file when the program has finished writing it or has moved it into place. The file opens as a buffer. It does not take a panel, so it does not move you. With [follow mode](#follow-mode) on, the editor panel shows it. A message in `*messages*` names each file it opened.

- Only text files are opened: not larger than 2 MB, with no NUL byte in the first 8 KB. Names that start with `.` and names that end with `~` are left out.
- Directories that start with `.` (such as `.git`) are not watched, nor are the dependency and cache directories that Node and Python create.
- 5ed opens at most 32 files. A file it opened once is not opened again after you close it.
- At most 4096 directories are watched. A message says when a tree is larger.
- It sees files that the agent writes. It cannot see files the agent only reads. A file that is open is not affected: the reload above handles it.

### Follow mode

With follow on, the editor panel jumps to the file the agent changed last and plays the change as if the agent were typing it. Text the agent removed stays on screen struck through, and the agent erases it from the end. Then the new text appears and the cursor moves through it to the end. Each new character fades in over about a sixth of a second. New text comes in at 80 characters a second and removed text goes at 120, faster for a long change. New text never takes longer than 3 seconds, and removed text never longer than 2. The panel scrolls to keep the cursor in view. A change that only removes or only adds whole lines plays line by line. A file that the agent newly created is not animated. If another change arrives, or you press a key or click, the change finishes at once. Follow is off by default. `Space a f` (`agent_follow_toggle`) turns it on, and `agent_follow_edits = true;` in `config.5ed` starts 5ed with it on.

While the change plays, a tag with the name of the agent that made it sits right of the cursor (above it, near the right edge), and the cursor is a small pixel figure for that agent. It is the orange Claude mascot when the agent's name contains `claude`, and a light blob with a `>_` when it contains `codex`. When the name contains neither, its command decides. Other agents keep the normal cursor. 5ed cannot see which program wrote a file, so it guesses. It picks the agent whose directory holds the file. If there is still a tie, it picks the agent that printed last.

While follow is on, the status bar of every panel shows a dot and the word `Follow` after the focused surface, so you can tell it is on.

Follow is for watching. When you press a key or click in an editor panel, follow turns itself off and 5ed prints a message, so it never moves the file you are working in. The editor panel it moves is the one you used last.

## What the terminal does and does not do

The agent runs on a terminal of its own, 240 columns by 200 rows, with scrollback. It behaves like `xterm` for the programs that matter here. It does 16, 256 and true colors, bold, dim, underline, inverse and strike-through, the alternate screen, scroll regions, line-drawing characters, wide characters (CJK, emoji), bracketed paste and the usual status replies. It is tested against recorded output of `vim`, `less`, `nano`, `top` and `ls`, and against `tmux` as a second implementation.

It does not do these:

- Italic and blinking text are drawn as plain text. Accents and other combining characters are dropped.
- Images (sixel and the like) and hyperlinks are not shown.
- A program that draws its own screen (the alternate screen, as `vim` and `less` do) is mirrored as the screen it last drew, not as a scrolling log.
