# Default key bindings

This file is generated from `ship_files/bindings.5ed` by `scripts/gen-docs.sh`. Do not edit it.
The test `check-docs` fails when it is out of date.

A key is written as the modifiers and then the key name, for example `Shift+O`.
The names are the ones `bindings.5ed` uses (see [bindings](bindings.md)).

Every command is reached through the two-level Space leader: `Space` then a
group letter (`f` file, `e` edit, `s` search, `n` navigate, `v` view,
`c` code, `g` git, `p` project, `a` agent, `m` macro, `r` run), or a
direct key (`x` command lister, `q` quit), then the command key. In visual
mode `Space` opens `keys_visual` (`c` copy, `x` cut, `p` paste). There
are no Control, Alt or F-key bindings.

## Global map (`keys_global`)

Works in every view, also in a lister or the build panel.

| Key | Command | What it does |
| --- | --- | --- |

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
| `Return` | `if_read_only_goto_position` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor. |
| `Shift+Return` | `if_read_only_goto_position_same_panel` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor_same_panel. |

## Code map (`keys_code`)

Works in a buffer whose file extension is in `treat_as_code`. It also has everything in the file map.

| Key | Command | What it does |
| --- | --- | --- |
| `Left` | `move_left` | Moves the cursor one character to the left. |
| `Right` | `move_right` | Moves the cursor one character to the right. |
| `Up` | `move_up` | Moves the cursor up one line. |
| `Down` | `move_down` | Moves the cursor down one line. |
| `Delete` | `delete_char` | Deletes the character to the right of the cursor. |
| `Backspace` | `backspace_char` | Deletes the character to the left of the cursor. |
| `End` | `seek_end_of_line` | Seeks the cursor to the end of the visual line. |
| `Home` | `seek_beginning_of_line` | Seeks the cursor to the beginning of the visual line. |
| `PageUp` | `page_up` | Scrolls the view up one view height and moves the cursor up one view height. |
| `PageDown` | `page_down` | Scrolls the view down one view height and moves the cursor down one view height. |
| `Tab` | `word_complete` | Iteratively tries completing the word to the left of the cursor with other words in open buffers that have the same prefix string. |
| `Shift+Tab` | `auto_indent_line_at_cursor` | Auto-indents the line on which the cursor sits. |

## Space leader map (`keys_space`)

Works in command mode after pressing `Space`: the next key runs the command in this map or opens a group.

| Key | Command | What it does |
| --- | --- | --- |
| `X` | `command_lister` | Opens an interactive list of all registered commands. |
| `Q` | `exit_5ed` | Attempts to close 5ed. |

## Space group `f` (`keys_space_f`)

Second level after `Space` and the group letter `f`.

| Key | Command | What it does |
| --- | --- | --- |
| `O` | `interactive_open` | Interactively opens a file. |
| `N` | `interactive_new` | Interactively creates a new file. |
| `Shift+O` | `interactive_open_or_new` | Interactively open a file out of the file system. |
| `S` | `save` | Saves the current buffer. |
| `A` | `save_all_dirty_buffers` | Saves all buffers marked dirty (showing the '*' indicator). |
| `R` | `reopen` | Reopen the current buffer from the hard drive. |
| `B` | `interactive_switch_buffer` | Interactively switch to an open buffer. |
| `K` | `interactive_kill_buffer` | Interactively kill an open buffer. |
| `Q` | `quick_swap_buffer` | Change to the most recently used buffer in this view - or to the top of the buffer stack if the most recent doesn't exist anymore |
| `T` | `open_in_other` | Interactively opens a file in the other panel. |
| `V` | `view_buffer_other_panel` | Set the other non-active panel to view the buffer that the active panel views, and switch to that panel. |
| `W` | `swap_panels` | Swaps the active panel with its sibling. |
| `H` | `project_go_to_root_directory` | Changes 5ed's hot directory to the root directory of the currently loaded project. With no loaded project nothing happens. |

## Space group `e` (`keys_space_e`)

Second level after `Space` and the group letter `e`.

| Key | Command | What it does |
| --- | --- | --- |
| `D` | `delete_line` | Delete the line the on which the cursor sits. |
| `L` | `duplicate_line` | Create a copy of the line on which the cursor sits. |
| `ForwardSlash` | `comment_line_toggle` | Turns uncommented lines into commented lines and vice versa for comments starting with '//'. |
| `I` | `auto_indent_line_at_cursor` | Auto-indents the line on which the cursor sits. |
| `Shift+I` | `auto_indent_range` | Auto-indents the range between the cursor and the mark. |
| `T` | `word_complete` | Iteratively tries completing the word to the left of the cursor with other words in open buffers that have the same prefix string. |
| `M` | `set_mark` | Sets the mark to the current position of the cursor. |
| `Shift+M` | `cursor_mark_swap` | Swaps the position of the cursor and the mark. |
| `A` | `select_all` | Puts the cursor at the top of the file, and the mark at the bottom of the file. |
| `R` | `replace_in_range` | Queries the user for a needle and string. Replaces all occurrences of needle with string in the range between cursor and the mark in the active buffer. |

## Space group `s` (`keys_space_s`)

Second level after `Space` and the group letter `s`.

| Key | Command | What it does |
| --- | --- | --- |
| `S` | `search` | Begins an incremental search down through the current buffer for a user specified string. |
| `Shift+S` | `reverse_search` | Begins an incremental search up through the current buffer for a user specified string. |
| `I` | `search_identifier` | Begins an incremental search down through the current buffer for the word or token under the cursor. |
| `R` | `query_replace` | Queries the user for two strings, and incrementally replaces every occurrence of the first string with the second string. |
| `Shift+R` | `query_replace_identifier` | Queries the user for a string, and incrementally replace every occurrence of the word or token found at the cursor with the specified string. |
| `Q` | `query_replace_selection` | Queries the user for a string, and incrementally replace every occurrence of the string found in the selected range with the specified string. |
| `L` | `list_all_locations` | Queries the user for a string and lists all exact case-sensitive matches found in all open buffers. |
| `Shift+L` | `list_all_substring_locations_case_insensitive` | Queries the user for a string and lists all case-insensitive substring matches found in all open buffers. |
| `O` | `list_all_locations_of_selection` | Reads the string in the selected range and lists all exact case-sensitive matches in all open buffers. |
| `D` | `list_all_locations_of_identifier` | Reads a token or word under the cursor and lists all exact case-sensitive matches in all open buffers. |
| `F` | `list_all_functions_current_buffer_lister` | Creates a lister of locations that look like function definitions and declarations in the buffer. |
| `J` | `view_jump_list_with_lister` | When executed on a buffer with jumps, creates a persistent lister for all the jumps |
| `T` | `list_all_locations_of_type_definition` | Queries user for string, lists all locations of strings that appear to define a type whose name matches the input string. |
| `Shift+T` | `list_all_locations_of_type_definition_of_identifier` | Reads a token or word under the cursor and lists all locations of strings that appear to define a type whose name matches it. |

## Space group `n` (`keys_space_n`)

Second level after `Space` and the group letter `n`.

| Key | Command | What it does |
| --- | --- | --- |
| `L` | `goto_line` | Queries the user for a number, and jumps the cursor to the corresponding line. |
| `G` | `goto_beginning_of_file` | Sets the cursor to the beginning of the file. |
| `Shift+G` | `goto_end_of_file` | Sets the cursor to the end of the file. |
| `P` | `jump_to_last_point` | Jumps back to the place you jumped from last. Repeating it goes back through the places before that. |
| `J` | `goto_next_jump` | If a buffer containing jump locations has been locked in, goes to the next jump in the buffer, skipping sub jump locations. |
| `K` | `goto_prev_jump` | If a buffer containing jump locations has been locked in, goes to the previous jump in the buffer, skipping sub jump locations. |
| `H` | `goto_first_jump` | If a buffer containing jump locations has been locked in, goes to the first jump in the buffer. |
| `W` | `move_right_alpha_numeric_boundary` | Seek right for boundary between alphanumeric characters and non-alphanumeric characters. |
| `Shift+W` | `move_left_alpha_numeric_boundary` | Seek left for boundary between alphanumeric characters and non-alphanumeric characters. |
| `E` | `move_right_alpha_numeric_or_camel_boundary` | Seek right for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `Shift+E` | `move_left_alpha_numeric_or_camel_boundary` | Seek left for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `T` | `move_right_whitespace_boundary` | Seek right for the next boundary between whitespace and non-whitespace. |
| `Shift+T` | `move_left_whitespace_boundary` | Seek left for the next boundary between whitespace and non-whitespace. |
| `U` | `move_up_to_blank_line_end` | Seeks the cursor up to the next blank line and places it at the end of the line. |
| `D` | `move_down_to_blank_line_end` | Seeks the cursor down to the next blank line and places it at the end of the line. |
| `Y` | `move_line_up` | Swaps the line under the cursor with the line above it, and moves the cursor up with it. |
| `Shift+Y` | `move_line_down` | Swaps the line under the cursor with the line below it, and moves the cursor down with it. |
| `B` | `backspace_alpha_numeric_boundary` | Delete characters between the cursor position and the first alphanumeric boundary to the left. |
| `X` | `delete_alpha_numeric_boundary` | Delete characters between the cursor position and the first alphanumeric boundary to the right. |
| `Shift+B` | `snipe_backward_whitespace_or_token_boundary` | Delete a single, whole token on or to the left of the cursor and post it to the clipboard. |
| `Shift+X` | `snipe_forward_whitespace_or_token_boundary` | Delete a single, whole token on or to the right of the cursor and post it to the clipboard. |

## Space group `v` (`keys_space_v`)

Second level after `Space` and the group letter `v`.

| Key | Command | What it does |
| --- | --- | --- |
| `V` | `open_panel_vsplit` | Create a new panel by vertically splitting the active panel. |
| `H` | `open_panel_hsplit` | Create a new panel by horizontally splitting the active panel. |
| `W` | `change_active_panel` | Change the currently active panel, moving to the panel with the next highest view_id. |
| `Shift+W` | `change_active_panel_backwards` | Change the currently active panel, moving to the panel with the next lowest view_id. |
| `C` | `center_view` | Centers the view vertically on the line on which the cursor sits. |
| `E` | `left_adjust_view` | Sets the left size of the view near the x position of the cursor. |
| `U` | `page_up` | Scrolls the view up one view height and moves the cursor up one view height. |
| `D` | `page_down` | Scrolls the view down one view height and moves the cursor down one view height. |

## Space group `c` (`keys_space_c`)

Second level after `Space` and the group letter `c`.

| Key | Command | What it does |
| --- | --- | --- |
| `S` | `select_surrounding_scope` | Finds the scope enclosed by '{' '}' surrounding the cursor and puts the cursor and mark on the '{' and '}'. |
| `Shift+S` | `select_surrounding_scope_maximal` | Selects the top-most scope that surrounds the cursor. |
| `P` | `select_prev_scope_absolute` | Finds the first scope started by '{' before the cursor and puts the cursor and mark on the '{' and '}'. |
| `Shift+P` | `select_prev_top_most_scope` | Finds the first scope that starts before the cursor, then finds the top most scope that contains that scope. |
| `N` | `select_next_scope_absolute` | Finds the first scope started by '{' after the cursor and puts the cursor and mark on the '{' and '}'. |
| `Shift+N` | `select_next_scope_after_current` | If a scope is selected, find first scope that starts after the selected scope. Otherwise find the first scope that starts after the cursor. |
| `F` | `place_in_scope` | Wraps the code contained in the range between cursor and mark with a new curly brace scope. |
| `D` | `delete_current_scope` | Deletes the braces surrounding the currently selected scope.  Leaves the contents within the scope. |
| `B` | `write_block` | At the cursor, insert a block comment. |
| `I` | `if0_off` | Surrounds the range between the cursor and the mark with '#if 0' and '#endif'. |
| `O` | `open_file_in_quotes` | Reads a filename from surrounding '"' characters and attempts to open the corresponding file. |
| `M` | `open_matching_file_cpp` | If the current file is a *.cpp or *.h, attempts to open the corresponding *.h or *.cpp file in the other view. |
| `L` | `open_long_braces` | At the cursor, insert a '{' and '}' separated by a blank line. |
| `Shift+L` | `open_long_braces_semicolon` | At the cursor, insert a '{' and '};' separated by a blank line. |
| `Shift+B` | `open_long_braces_break` | At the cursor, insert a '{' and '}break;' separated by a blank line. |
| `Z` | `write_zero_struct` | At the cursor, insert a ' = {};'. |
| `T` | `write_todo` | At the cursor, insert a '// TODO' comment, includes user name if it was specified in config.5ed. |
| `Y` | `write_note` | At the cursor, insert a '// NOTE' comment, includes user name if it was specified in config.5ed. |
| `G` | `jump_to_definition_at_cursor` | Jump to the first definition in the code index matching an identifier at the cursor |

## Space group `g` (`keys_space_g`)

Second level after `Space` and the group letter `g`.

| Key | Command | What it does |
| --- | --- | --- |
| `O` | `git_open` | Opens the git panel for the repository that holds the file you are editing (or the project directory), in a panel on the right: boxes for the status, files, branches, commits and stashes, and the diff or log of the selected line. j and k move, Tab and 1 to 5 change box, Enter opens a file, R reads the repository again, ? lists the keys and q closes it. Used in the panel, it closes it. |

## Space group `p` (`keys_space_p`)

Second level after `Space` and the group letter `p`.

| Key | Command | What it does |
| --- | --- | --- |
| `P` | `project_command_lister` | Open a lister of all commands in the currently loaded project. |

## Space group `a` (`keys_space_a`)

Second level after `Space` and the group letter `a`.

| Key | Command | What it does |
| --- | --- | --- |
| `M` | `agent_message` | Opens the Message agent prompt. The text you type is written to the active agent's input, followed by Return; when no agent is running the first configured agent is started first. Output appears in the read-only *agent* buffer. |
| `L` | `agent_open` | Opens an interactive list of the agents in config.5ed. The one you choose becomes the active agent, starts in the background and asks for a message to send it. |
| `K` | `agent_close` | Stops the active agent: ends its program and clears its status from the status bar. |
| `F` | `agent_follow_toggle` | Turns follow mode on or off. With follow on, the editor panel shows the file the agent changed last, at the change, until you press a key or click in an editor panel. |

## Space group `m` (`keys_space_m`)

Second level after `Space` and the group letter `m`.

| Key | Command | What it does |
| --- | --- | --- |
| `R` | `keyboard_macro_start_recording` | Start macro recording, do nothing if macro recording is already started |
| `F` | `keyboard_macro_finish_recording` | Stop macro recording, do nothing if macro recording is not already started |
| `P` | `keyboard_macro_replay` | Replay the most recently recorded keyboard macro |
| `S` | `snippet_lister` | Opens a snippet lister for inserting whole pre-written snippets of text. |

## Space group `r` (`keys_space_r`)

Second level after `Space` and the group letter `r`.

| Key | Command | What it does |
| --- | --- | --- |
| `R` | `execute_any_cli` | Queries for an output buffer name and system command, runs the system command as a CLI and prints the output to the specified buffer. |
| `Shift+R` | `execute_previous_cli` | If the command execute_any_cli has already been used, this will execute a CLI reusing the most recent buffer name and command. |

## Visual mode leader map (`keys_visual`)

Works in visual mode after pressing `Space`: the next key copies, cuts or pastes the selection.

| Key | Command | What it does |
| --- | --- | --- |
| `C` | `copy` | Copy the text in the range from the cursor to the mark onto the clipboard. |
| `X` | `cut` | Cut the text in the range from the cursor to the mark onto the clipboard. |
| `P` | `paste_and_indent` | Paste from the top of clipboard and run auto-indent on the newly pasted text. |
