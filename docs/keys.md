# Default key bindings

This file is generated from `ship_files/bindings.5ed` by `scripts/gen-docs.sh`. Do not edit it.
The test `check-docs` fails when it is out of date.

A key is written as the modifiers and then the key name, for example `Control+Shift+S`.
The names are the ones `bindings.5ed` uses (see [bindings](bindings.md)).

## Global map (`keys_global`)

Works in every view, also in a lister or the build panel.

| Key | Command | What it does |
| --- | --- | --- |
| `Control+U` | `keyboard_macro_start_recording` | Start macro recording, do nothing if macro recording is already started |
| `Control+Shift+U` | `keyboard_macro_finish_recording` | Stop macro recording, do nothing if macro recording is not already started |
| `Alt+U` | `keyboard_macro_replay` | Replay the most recently recorded keyboard macro |
| `Control+Comma` | `change_active_panel` | Change the currently active panel, moving to the panel with the next highest view_id. |
| `Control+Shift+Comma` | `change_active_panel_backwards` | Change the currently active panel, moving to the panel with the next lowest view_id. |
| `Control+N` | `interactive_new` | Interactively creates a new file. |
| `Control+O` | `interactive_open_or_new` | Interactively open a file out of the file system. |
| `Alt+O` | `open_in_other` | Interactively opens a file in the other panel. |
| `Control+K` | `interactive_kill_buffer` | Interactively kill an open buffer. |
| `Control+I` | `interactive_switch_buffer` | Interactively switch to an open buffer. |
| `Control+H` | `project_go_to_root_directory` | Changes 5ed's hot directory to the root directory of the currently loaded project. With no loaded project nothing happens. |
| `Control+Shift+S` | `save_all_dirty_buffers` | Saves all buffers marked dirty (showing the '*' indicator). |
| `Alt+Period` | `change_to_build_panel` | If the special build panel is open, makes the build panel the active panel. |
| `Alt+Comma` | `close_build_panel` | If the special build panel is open, closes it. |
| `Alt+N` | `goto_next_jump` | If a buffer containing jump locations has been locked in, goes to the next jump in the buffer, skipping sub jump locations. |
| `Alt+Shift+N` | `goto_prev_jump` | If a buffer containing jump locations has been locked in, goes to the previous jump in the buffer, skipping sub jump locations. |
| `Alt+M` | `build_in_build_panel` | Looks for a build.sh or makefile in the current and parent directories.  Runs the first that it finds and prints the output to *compilation*.  Puts the *compilation* buffer in a panel at the footer of the current view. |
| `Alt+Shift+M` | `goto_first_jump` | If a buffer containing jump locations has been locked in, goes to the first jump in the buffer. |
| `Alt+Z` | `execute_any_cli` | Queries for an output buffer name and system command, runs the system command as a CLI and prints the output to the specified buffer. |
| `Alt+Shift+Z` | `execute_previous_cli` | If the command execute_any_cli has already been used, this will execute a CLI reusing the most recent buffer name and command. |
| `Alt+A` | `agent_open` | Opens an interactive list of the agents in config.5ed. The one you choose becomes the active agent, starts in the background and asks for a message to send it. |
| `Alt+G` | `git_open` | Opens the git panel for the repository that holds the file you are editing (or the project directory), in a panel on the right: boxes for the status, files, branches, commits and stashes, and the diff or log of the selected line. j and k move, Tab and 1 to 5 change box, Enter opens a file, R reads the repository again, ? lists the keys and q closes it. Used in the panel, it closes it. |
| `Alt+X` | `command_lister` | Opens an interactive list of all registered commands. |
| `Alt+Shift+X` | `project_command_lister` | Open a lister of all commands in the currently loaded project. |
| `Alt+BackwardSlash` | `quick_swap_buffer` | Change to the most recently used buffer in this view - or to the top of the buffer stack if the most recent doesn't exist anymore |
| `Control+P` | `jump_to_last_point` | Jumps back to the place you jumped from last. Repeating it goes back through the places before that. |
| `Control+Shift+I` | `list_all_functions_current_buffer_lister` | Creates a lister of locations that look like function definitions and declarations in the buffer. |
| `Alt+F4` | `exit_5ed` | Attempts to close 5ed. |
| `F1` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F2` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F3` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F4` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F5` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F6` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F7` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F8` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F9` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F10` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F11` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F12` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F13` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F14` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F15` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `F16` | `project_fkey_command` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |

## File map (`keys_file`)

Works in a text view. It also has everything in the global map.

| Key | Command | What it does |
| --- | --- | --- |
| `Delete` | `delete_char` | Deletes the character to the right of the cursor. |
| `Backspace` | `backspace_char` | Deletes the character to the left of the cursor. |
| `Up` | `move_up` | Moves the cursor up one line. |
| `Down` | `move_down` | Moves the cursor down one line. |
| `Left` | `move_left` | Moves the cursor one character to the left. |
| `Right` | `move_right` | Moves the cursor one character to the right. |
| `End` | `seek_end_of_line` | Seeks the cursor to the end of the visual line. |
| `Home` | `seek_beginning_of_line` | Seeks the cursor to the beginning of the visual line. |
| `PageUp` | `page_up` | Scrolls the view up one view height and moves the cursor up one view height. |
| `PageDown` | `page_down` | Scrolls the view down one view height and moves the cursor down one view height. |
| `Control+PageUp` | `goto_beginning_of_file` | Sets the cursor to the beginning of the file. |
| `Control+PageDown` | `goto_end_of_file` | Sets the cursor to the end of the file. |
| `Control+Up` | `move_up_to_blank_line_end` | Seeks the cursor up to the next blank line and places it at the end of the line. |
| `Control+Down` | `move_down_to_blank_line_end` | Seeks the cursor down to the next blank line and places it at the end of the line. |
| `Control+Left` | `move_left_whitespace_boundary` | Seek left for the next boundary between whitespace and non-whitespace. |
| `Control+Right` | `move_right_whitespace_boundary` | Seek right for the next boundary between whitespace and non-whitespace. |
| `Alt+Up` | `move_line_up` | Swaps the line under the cursor with the line above it, and moves the cursor up with it. |
| `Alt+Down` | `move_line_down` | Swaps the line under the cursor with the line below it, and moves the cursor down with it. |
| `Control+Backspace` | `backspace_alpha_numeric_boundary` | Delete characters between the cursor position and the first alphanumeric boundary to the left. |
| `Control+Delete` | `delete_alpha_numeric_boundary` | Delete characters between the cursor position and the first alphanumeric boundary to the right. |
| `Alt+Backspace` | `snipe_backward_whitespace_or_token_boundary` | Delete a single, whole token on or to the left of the cursor and post it to the clipboard. |
| `Alt+Delete` | `snipe_forward_whitespace_or_token_boundary` | Delete a single, whole token on or to the right of the cursor and post it to the clipboard. |
| `Control+Space` | `set_mark` | Sets the mark to the current position of the cursor. |
| `Control+A` | `replace_in_range` | Queries the user for a needle and string. Replaces all occurrences of needle with string in the range between cursor and the mark in the active buffer. |
| `Control+C` | `copy` | Copy the text in the range from the cursor to the mark onto the clipboard. |
| `Control+D` | `delete_range` | Deletes the text in the range between the cursor and the mark. |
| `Control+Shift+D` | `delete_line` | Delete the line the on which the cursor sits. |
| `Control+E` | `center_view` | Centers the view vertically on the line on which the cursor sits. |
| `Control+Shift+E` | `left_adjust_view` | Sets the left size of the view near the x position of the cursor. |
| `Control+F` | `search` | Begins an incremental search down through the current buffer for a user specified string. |
| `Control+Shift+F` | `list_all_locations` | Queries the user for a string and lists all exact case-sensitive matches found in all open buffers. |
| `Alt+F` | `list_all_substring_locations_case_insensitive` | Queries the user for a string and lists all case-insensitive substring matches found in all open buffers. |
| `Control+G` | `goto_line` | Queries the user for a number, and jumps the cursor to the corresponding line. |
| `Control+Shift+G` | `list_all_locations_of_selection` | Reads the string in the selected range and lists all exact case-sensitive matches in all open buffers. |
| `Control+J` | `snippet_lister` | Opens a snippet lister for inserting whole pre-written snippets of text. |
| `Control+Shift+K` | `kill_buffer` | Kills the current buffer. |
| `Control+L` | `duplicate_line` | Create a copy of the line on which the cursor sits. |
| `Control+M` | `cursor_mark_swap` | Swaps the position of the cursor and the mark. |
| `Control+Shift+O` | `reopen` | Reopen the current buffer from the hard drive. |
| `Control+Q` | `query_replace` | Queries the user for two strings, and incrementally replaces every occurrence of the first string with the second string. |
| `Control+Shift+Q` | `query_replace_identifier` | Queries the user for a string, and incrementally replace every occurrence of the word or token found at the cursor with the specified string. |
| `Alt+Q` | `query_replace_selection` | Queries the user for a string, and incrementally replace every occurrence of the string found in the selected range with the specified string. |
| `Control+R` | `reverse_search` | Begins an incremental search up through the current buffer for a user specified string. |
| `Control+S` | `save` | Saves the current buffer. |
| `Control+Shift+S` | `save_all_dirty_buffers` | Saves all buffers marked dirty (showing the '*' indicator). |
| `Control+T` | `search_identifier` | Begins an incremental search down through the current buffer for the word or token under the cursor. |
| `Control+Shift+T` | `list_all_locations_of_identifier` | Reads a token or word under the cursor and lists all exact case-sensitive matches in all open buffers. |
| `Control+V` | `paste_and_indent` | Paste from the top of clipboard and run auto-indent on the newly pasted text. |
| `Control+Shift+V` | `paste_next_and_indent` | Paste the next item on the clipboard and run auto-indent on the newly pasted text. |
| `Control+X` | `cut` | Cut the text in the range from the cursor to the mark onto the clipboard. |
| `Control+Y` | `redo` | Advances forwards through the undo history of the current buffer. |
| `Control+Z` | `undo` | Advances backwards through the undo history of the current buffer. |
| `Control+1` | `view_buffer_other_panel` | Set the other non-active panel to view the buffer that the active panel views, and switch to that panel. |
| `Control+2` | `swap_panels` | Swaps the active panel with its sibling. |
| `Return` | `if_read_only_goto_position` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor. |
| `Shift+Return` | `if_read_only_goto_position_same_panel` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor_same_panel. |
| `Control+Shift+Period` | `view_jump_list_with_lister` | When executed on a buffer with jumps, creates a persistent lister for all the jumps |

## Code map (`keys_code`)

Works in a buffer whose file extension is in `treat_as_code`. It also has everything in the file map.

| Key | Command | What it does |
| --- | --- | --- |
| `Control+Left` | `move_left_alpha_numeric_boundary` | Seek left for boundary between alphanumeric characters and non-alphanumeric characters. |
| `Control+Right` | `move_right_alpha_numeric_boundary` | Seek right for boundary between alphanumeric characters and non-alphanumeric characters. |
| `Alt+Left` | `move_left_alpha_numeric_or_camel_boundary` | Seek left for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `Alt+Right` | `move_right_alpha_numeric_or_camel_boundary` | Seek right for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `Control+Semicolon` | `comment_line_toggle` | Turns uncommented lines into commented lines and vice versa for comments starting with '//'. |
| `Tab` | `word_complete` | Iteratively tries completing the word to the left of the cursor with other words in open buffers that have the same prefix string. |
| `Control+Tab` | `auto_indent_range` | Auto-indents the range between the cursor and the mark. |
| `Shift+Tab` | `auto_indent_line_at_cursor` | Auto-indents the line on which the cursor sits. |
| `Alt+R` | `write_block` | At the cursor, insert a block comment. |
| `Alt+T` | `write_todo` | At the cursor, insert a '// TODO' comment, includes user name if it was specified in config.5ed. |
| `Alt+Y` | `write_note` | At the cursor, insert a '// NOTE' comment, includes user name if it was specified in config.5ed. |
| `Alt+D` | `list_all_locations_of_type_definition` | Queries user for string, lists all locations of strings that appear to define a type whose name matches the input string. |
| `Alt+Shift+T` | `list_all_locations_of_type_definition_of_identifier` | Reads a token or word under the cursor and lists all locations of strings that appear to define a type whose name matches it. |
| `Control+LeftBracket` | `open_long_braces` | At the cursor, insert a '{' and '}' separated by a blank line. |
| `Control+Shift+LeftBracket` | `open_long_braces_semicolon` | At the cursor, insert a '{' and '};' separated by a blank line. |
| `Control+Shift+RightBracket` | `open_long_braces_break` | At the cursor, insert a '{' and '}break;' separated by a blank line. |
| `Alt+LeftBracket` | `select_surrounding_scope` | Finds the scope enclosed by '{' '}' surrounding the cursor and puts the cursor and mark on the '{' and '}'. |
| `Alt+Shift+LeftBracket` | `select_surrounding_scope_maximal` | Selects the top-most scope that surrounds the cursor. |
| `Alt+RightBracket` | `select_prev_scope_absolute` | Finds the first scope started by '{' before the cursor and puts the cursor and mark on the '{' and '}'. |
| `Alt+Shift+RightBracket` | `select_prev_top_most_scope` | Finds the first scope that starts before the cursor, then finds the top most scope that contains that scope. |
| `Alt+Quote` | `select_next_scope_absolute` | Finds the first scope started by '{' after the cursor and puts the cursor and mark on the '{' and '}'. |
| `Alt+Shift+Quote` | `select_next_scope_after_current` | If a scope is selected, find first scope that starts after the selected scope. Otherwise find the first scope that starts after the cursor. |
| `Alt+ForwardSlash` | `place_in_scope` | Wraps the code contained in the range between cursor and mark with a new curly brace scope. |
| `Alt+Minus` | `delete_current_scope` | Deletes the braces surrounding the currently selected scope.  Leaves the contents within the scope. |
| `Alt+I` | `if0_off` | Surrounds the range between the cursor and the mark with '#if 0' and '#endif'. |
| `Alt+1` | `open_file_in_quotes` | Reads a filename from surrounding '"' characters and attempts to open the corresponding file. |
| `Alt+2` | `open_matching_file_cpp` | If the current file is a *.cpp or *.h, attempts to open the corresponding *.h or *.cpp file in the other view. |
| `Control+0` | `write_zero_struct` | At the cursor, insert a ' = {};'. |
| `Control+W` | `jump_to_definition_at_cursor` | Jump to the first definition in the code index matching an identifier at the cursor |

## Space leader map (`keys_space`)

Works in command mode after pressing `Space`: the next key runs the command in this map.

| Key | Command | What it does |
| --- | --- | --- |
| `F` | `interactive_open` | Interactively opens a file. |
| `N` | `interactive_new` | Interactively creates a new file. |
| `B` | `interactive_switch_buffer` | Interactively switch to an open buffer. |
| `K` | `interactive_kill_buffer` | Interactively kill an open buffer. |
| `G` | `git_open` | Opens the git panel for the repository that holds the file you are editing (or the project directory), in a panel on the right: boxes for the status, files, branches, commits and stashes, and the diff or log of the selected line. j and k move, Tab and 1 to 5 change box, Enter opens a file, R reads the repository again, ? lists the keys and q closes it. Used in the panel, it closes it. |
| `S` | `save` | Saves the current buffer. |
| `A` | `save_all_dirty_buffers` | Saves all buffers marked dirty (showing the '*' indicator). |
| `X` | `command_lister` | Opens an interactive list of all registered commands. |
| `ForwardSlash` | `search` | Begins an incremental search down through the current buffer for a user specified string. |
| `R` | `query_replace` | Queries the user for two strings, and incrementally replaces every occurrence of the first string with the second string. |
| `L` | `goto_line` | Queries the user for a number, and jumps the cursor to the corresponding line. |
| `P` | `project_command_lister` | Open a lister of all commands in the currently loaded project. |
| `T` | `agent_message` | Opens the Message agent prompt. The text you type is written to the active agent's input, followed by Return; when no agent is running the first configured agent is started first. Output appears in the read-only *agent* buffer. |
| `V` | `open_panel_vsplit` | Create a new panel by vertically splitting the active panel. |
| `H` | `open_panel_hsplit` | Create a new panel by horizontally splitting the active panel. |
| `W` | `change_active_panel` | Change the currently active panel, moving to the panel with the next highest view_id. |
| `E` | `execute_any_cli` | Queries for an output buffer name and system command, runs the system command as a CLI and prints the output to the specified buffer. |
