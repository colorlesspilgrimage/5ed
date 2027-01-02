# Using 5ed

This page explains the ideas behind the default keys. The keys themselves are in [Default keys](keys.md). Every command it names is in [Commands](commands.md).

## Commands and the Space leader

Every action is a command. In command mode `Space` opens the **leader**: a keycap panel shows the first level, a group letter for each family of commands. Press a group letter and the panel shows the second level, the keys of that group. `Space f` is files, `Space e` edit, `Space s` search, `Space n` navigate, `Space v` view, `Space c` code, `Space g` git, `Space p` project, `Space a` agent, `Space m` macros, `Space r` run. Two keys act at the first level: `Space x` (`command_lister`) lists all commands, and `Space q` (`exit_5ed`) quits. `Space p p` (`project_command_lister`) lists the commands of the loaded [project](projects.md). `Escape`, or a key that is bound to nothing, closes the leader.

The shipped bindings use no `Control` or `Alt` chords and no function keys. What stays outside the leader is plain keys: the arrows, `Home`, `End`, `PageUp`, `PageDown`, `Backspace`, `Delete`, `Tab`, `Shift+Tab`, `Return`, `Escape`, and letters inside a lister or prompt.

A **lister** is a list you filter by typing. 5ed uses one for commands (`Space x`), buffers (`Space f b`), files (`Space f o`), snippets (`Space m s`), and the results of a search over all buffers. `Up`, `Down` and `PageUp` move in it, `Return` or `Tab` picks, `Escape` leaves.

## Motion

Nothing pops in. A frame that changes is drawn in over a few stepped frames (the steps are discrete, not eased) and the clock that drives them is the same one the ambience uses, so an idle window does nothing. That clock ticks at 120 frames a second, and a reveal takes 24 steps of it.

- A **wipe** opens a large pane: when a pane splits open, or a pane switches to another buffer, the pane fills from left to right. The columns right of the edge are left blank and the edge column is lit.
- A **curtain** drops a small overlay open: the command and buffer listers and the prompts start as one row under their top edge and grow downward, one row at a time, until the whole box is there. The list inside is clipped to the open rows.
- A **bloom** opens the application: the first frame is revealed outward from the centre columns, with the same lit edge, until the whole window is drawn.

The three shapes share one step count (24). A wipe takes about a quarter of a second, a curtain about an eighth, and the opening bloom about two fifths.

The edge fades as well as moves. It lights up over the first sixth of the reveal and dims over the last third, and a trail of cells behind it steps down to the background (an eighth of the span, at most 24 cells), so the content comes out of the trail rather than appearing at a hard line and a coarse frame cadence reads as one sweep.

### Shader edges

At startup 5ed asks the terminal whether it can display images (the graphics protocol, `a=q`). Any terminal that answers OK gets the lit edge drawn by an OpenGL shader instead of by cell masks: the edge is a small RGBA band rendered offscreen with EGL + GLES2, uploaded once per cell size, and placed under the text at the reveal front, so it is smooth instead of one cell wide. Terminals that do not answer keep the cell-mask edge, and 5ed starts either way — EGL and GLES are loaded at run time, not linked.

Which terminal it is does not matter: the only thing consulted is the answer to that query.

## Modes

The editor has three modes.

- **Command** is the default. Printable keys do not type.
- **Insert** is for typing text. `Return` in command mode enters it and `Escape` leaves it.
- **Visual** is for selecting text, as in vim. `v` in command mode enters it: the cursor is the mark and every motion extends the selection. `v` again or `Escape` leaves it. While the selection is active `Space` opens the visual leader: `Space c` (`copy`) copies, `Space x` (`cut`) cuts, `Space p` (`paste_and_indent`) pastes over it. Each of them leaves visual mode.

## Cursor and mark

The default mode, `5ed`, works with a cursor and a mark. The range between them is the selection that `copy`, `cut` and `delete_range` act on.

The mark is drawn as an outline box only after you set it. A buffer you just opened shows the cursor alone.

- `Space e m` (`set_mark`) puts the mark where the cursor is.
- `Space e a` (`select_all`) selects the whole buffer.
- `Space e M` (`cursor_mark_swap`) swaps the cursor and the mark.
- `Space e r` (`replace_in_range`) asks for two strings and replaces inside the range between cursor and mark.
- In visual mode, `Space c` copies and `Space x` cuts. `paste_next_and_indent` replaces the text you just pasted with the next older clipboard entry; 5ed keeps a history of the clipboard.
- A left click puts the cursor and the mark at the pointer. Dragging with the left button moves the cursor only.

The other mode, `notepad-like` (`mode` in [config](config.md)), has one thin cursor and selection ranges, as in most editors. See [Notepad-like mode](notepad-mode.md).

## Moving

`Space n w` and `Space n W` move by words in code. `Space n e` and `Space n E` move by camelCase parts. `Space n t` and `Space n T` move by whitespace. `Space n u` and `Space n d` jump to the next blank line. `Space n b` deletes a word to the left and `Space n x` to the right. `Space n y` and `Space n Y` move the current line. `Home` and `End` go to the ends of the line, `PageUp` and `PageDown` page through the buffer, `Space v u` and `Space v d` do the same from any mode. `Space n g` and `Space n G` go to the first and the last line, `Space n l` goes to a line number.

## Panels and buffers

The window is split into **panels**. Each shows one **view** of a buffer. `Space v v` splits vertically and `Space v h` horizontally. `Space v w` makes the next panel active and `Space v W` the previous one. `Space f v` shows the current buffer in the other panel, `Space f w` swaps the two, and `Space f t` opens a file in the other panel. `close_panel` closes the active panel and has no default key; run it from the command lister. `Space f q` returns to the previously used buffer in the same panel.

`Space f n` creates a file, `Space f o` opens or creates one, `Space f O` does both in one prompt, `Space f k` closes a buffer, `Space f r` reloads it from disk, `Space f s` saves it (and creates the file when it does not exist yet) and `Space f a` saves all changed buffers.

## Search and replace

- `Space s s` searches forward incrementally in the buffer. `Space s S` searches backward. `Space s i` searches for the identifier under the cursor.
- `Space s l` asks for a string and lists every exact match in all open buffers. `Space s L` does the same without case. `Space s o` lists the matches of the selection, `Space s d` the matches of the identifier under the cursor, `Space s t` the places a type is defined. In such a list, `Return` jumps to the match.
- `Space s r` asks for two strings and replaces one by the other step by step. `Space s R` replaces the identifier under the cursor. `Space s q` replaces the selection.
- `Space s j` shows the jump list in a lister.

## The build panel and jumps

`Space p p` lists the commands of the loaded [project](projects.md); picking one runs it. Without a project, `build_in_build_panel` looks for a `build.sh` or a `Makefile` in the directory of the current buffer and its parents, runs the first one it finds, and prints the output to `*compilation*` in a panel at the bottom. It does not run a script that another user owns or can change; see [Projects](projects.md). When the build starts, the `*compilation*` panel appears on its own.

Lines of compiler output that look like `file:line` are **jumps**. `Space n j` goes to the next one, `Space n k` to the previous one, and `Space n h` to the first. The buffer gets highlights on the lines with errors (`use_error_highlight`). In the build panel, `Return` goes to the jump under the cursor, `k` and `j` scroll, and `q` or `Escape` closes the panel and returns to the editor. There is no key to open or close the panel by hand: it opens with the build and closes with `q`.

`Space n p` (`jump_to_last_point`) walks back through the places you jumped from. [Special buffers and jumps](buffers-and-jumps.md) lists the buffers 5ed makes (`*messages*`, `*compilation*`, `*search*` and more), the formats of a jump, and a worked build-and-jump example.

## Code

In code buffers (a file with the extension `.cpp`, `.h`, `.c`, `.hpp` or `.cc`, and the extension is in `treat_as_code`):

- `Tab` completes the word to the left from other words in open buffers. `Space e t` shows the choices in a menu. `Shift+Tab` and `Space e I` indent the line, `Space e I` with Shift the range.
- `Space c g` jumps to the definition of the identifier under the cursor (see [Code index](code-index.md)). `Space s F` lists the functions of the buffer.
- `Space c s`, `Space c S`, `Space c p` and `Space c n` select scopes (the text between `{` and `}`). `Space c f` (`place_in_scope`) and `Space c d` (`delete_current_scope`) change them. `Space e /` (`comment_line_toggle`) comments a line or uncomments it. `Space c b`, `Space c l`, `Space c L` and `Space c B` write a block or a pair of braces.
- `Space c m` opens the `.h` file of a `.cpp` file in the other panel, and the reverse.
- Virtual whitespace and code wrapping (see `enable_virtual_whitespace` and `enable_code_wrapping` in [config](config.md)) wrap long lines at the indentation of the code.

## Undo

Undo and redo have no default key: `undo` and `redo` are in the command lister (`Space x`). 5ed shows undone and redone text in a short fade (`enable_undo_fade_out`). `undo_all_buffers` and `redo_all_buffers` step backward or forward through the undo history of the buffer that has the most recent edit.

## Keyboard macros

`Space m r` starts recording, `Space m f` stops, `Space m p` replays the last recording. The recording holds command names, not keys: the leader presses that pick a command are not recorded.

## Running other programs

`Space r r` (`execute_any_cli`) asks for an output buffer name and a shell command and prints the output of the command to that buffer. `Space r R` runs the previous one again.
