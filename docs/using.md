# Using 5ed

This page explains the ideas behind the default keys. The keys themselves are in [Default keys](keys.md). Every command it names is in [Commands](commands.md).

## Commands and the command lister

Every action is a command. `Alt+X` (`command_lister`) lists all commands. Type to filter the list and press `Return` to run the chosen one. A command that has no key is still reachable this way. `Alt+Shift+X` (`project_command_lister`) does the same for the commands of the loaded [project](projects.md).

A **lister** is a list you filter by typing. 5ed uses one for commands, buffers (`Control+I`), files (`Control+O`), themes (`theme_lister`), snippets (`Control+J`), and the results of a search over all buffers. `Up`, `Down` and `PageUp` move in it, `Return` or `Tab` picks, `Escape` leaves.

## Cursor and mark

The default mode, `5ed`, works with a cursor and a mark. The range between them is the selection that `copy`, `cut` and `delete_range` act on.

The mark is drawn as an outline box only after you set it. A buffer you just opened shows the cursor alone.

- `Control+Space` (`set_mark`) puts the mark where the cursor is.
- `Control+C` copies the range. `Control+X` cuts it. `Control+D` deletes it. `Control+V` pastes.
- `Control+M` (`cursor_mark_swap`) swaps the cursor and the mark.
- `Control+Shift+V` (`paste_next_and_indent`) replaces the text you just pasted with the next older clipboard entry. 5ed keeps a history of the clipboard.
- A left click puts the cursor and the mark at the pointer. Dragging with the left button moves the cursor only.

The other mode, `notepad-like` (`mode` in [config](config.md)), has one thin cursor and selection ranges, as in most editors. See [Notepad-like mode](notepad-mode.md).

## Moving

`Control+Left` and `Control+Right` move by words in code. `Control+Up` and `Control+Down` jump to the next blank line. `Alt+Left` and `Alt+Right` move by camelCase parts in code. `Home` and `End` go to the ends of the line, `Control+PageUp` and `Control+PageDown` to the ends of the file. `Control+G` goes to a line number. `Alt+Up` and `Alt+Down` move the current line.

## Panels and buffers

The window is split into **panels**. Each shows one **view** of a buffer. `Control+Comma` makes the next panel active. `Control+1` shows the current buffer in the other panel, `Control+2` swaps the two, and `Alt+O` opens a file in the other panel. `close_panel` closes the active panel and has no default key; run it from the command lister. `Alt+\` returns to the previously used buffer in the same panel.

`Control+N` creates a file, `Control+O` opens or creates one, `Control+K` closes a buffer, `Control+Shift+O` reloads it from disk, `Control+S` saves it (and creates the file when it does not exist yet) and `Control+Shift+S` saves all changed buffers.

## Search and replace

- `Control+F` searches forward incrementally in the buffer. `Control+R` searches backward. `Control+T` searches for the word under the cursor.
- `Control+Shift+F` asks for a string and lists every exact match in all open buffers. `Alt+F` does the same without case. `Control+Shift+T` lists the matches of the word under the cursor. In such a list, `Return` jumps to the match.
- `Control+Q` asks for two strings and replaces one by the other step by step. `Control+Shift+Q` replaces the identifier under the cursor. `Alt+Q` replaces the selection. `Control+A` replaces inside the range between cursor and mark.

## The build panel and jumps

`Alt+M` (`build_in_build_panel`) looks for a `build.sh` or a `Makefile` in the directory of the current buffer and its parents, runs the first one it finds, and prints the output to `*compilation*` in a panel at the bottom. It does not run a script that another user owns or can change; see [Projects](projects.md). If the loaded [project](projects.md) defines commands, `F1` to `F16` run them instead of this search.

Lines of compiler output that look like `file:line` are **jumps**. `Alt+N` goes to the next one and `Alt+Shift+N` to the previous one. `Alt+Shift+M` goes to the first. The buffer gets highlights on the lines with errors (`use_error_highlight`). `Alt+.` makes the build panel active and `Alt+,` closes it. In a result list, or the build panel, `Return` goes to the jump under the cursor.

`Control+P` (`jump_to_last_point`) walks back through the places you jumped from. [Special buffers and jumps](buffers-and-jumps.md) lists the buffers 5ed makes (`*messages*`, `*compilation*`, `*search*` and more), the formats of a jump, and a worked build-and-jump example.

## Code

In code buffers (a file with the extension `.cpp`, `.h`, `.c`, `.hpp` or `.cc`, and the extension is in `treat_as_code`):

- `Tab` completes the word to the left from other words in open buffers. `Control+Shift+Tab` shows the choices in a menu. `Shift+Tab` and `Control+Tab` indent the line or the range.
- `Control+W` jumps to the definition of the identifier under the cursor (see [Code index](code-index.md)). `Control+Shift+I` lists the functions of the buffer.
- `Alt+[`, `Alt+]` and `Alt+'` select scopes (the text between `{` and `}`). `place_in_scope` and `delete_current_scope` change them. `Control+;` comments a line or uncomments it.
- `Alt+2` opens the `.h` file of a `.cpp` file in the other panel, and the reverse.
- Virtual whitespace and code wrapping (see `enable_virtual_whitespace` and `enable_code_wrapping` in [config](config.md)) wrap long lines at the indentation of the code.

## Undo

`Control+Z` undoes and `Control+Y` redoes. 5ed shows undone and redone text in a short fade (`enable_undo_fade_out`). `undo_all_buffers` and `redo_all_buffers` (no default key) step backward or forward through the undo history of the buffer that has the most recent edit.

## Keyboard macros

`Control+U` starts recording, `Control+Shift+U` stops, `Alt+U` replays the last recording.

## Running other programs

`Alt+Z` (`execute_any_cli`) asks for an output buffer name and a shell command and prints the output of the command to that buffer. `Alt+Shift+Z` runs the previous one again.
