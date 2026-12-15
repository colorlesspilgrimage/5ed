# Commands

This file is generated from `crates/fiveed-config/data/commands.tsv` and `ship_files/bindings.5ed` by `scripts/gen-docs.sh`. Do not edit it.
The test `check-docs` fails when it is out of date.

Every command can be run by name from the command lister (`Alt+X`). The third column shows its keys in the shipped `bindings.5ed`.

252 commands.

| Command | Default keys | What it does |
| --- | --- | --- |
| `agent_close` | `Control+Shift+W` | Closes the agent pane that is active: ends its program and closes its panel and buffer. |
| `agent_copy_screen` | `Control+Shift+C` | In an agent pane, copies the text you selected with the mouse to the clipboard. With no selection it copies the text on the screen: the lines you see, which is the history if you scrolled back. |
| `agent_follow_toggle` | `Control+Shift+F` | Turns follow mode on or off. With follow on, the editor panel shows the file an agent changed last, at the change, until you press a key or click in an editor panel. |
| `agent_open` | `Alt+A`, `Alt+A`, `Alt+A` | Opens an interactive list of the agents in config.5ed and starts the one you choose in a panel on the right. An agent that is already running is shown again, not started twice. |
| `agent_open_1` |  | Opens the first agent of config.5ed in a panel, as agent_open does, without the list. |
| `agent_open_2` |  | Opens the second agent of config.5ed in a panel, as agent_open does, without the list. |
| `agent_open_3` |  | Opens the third agent of config.5ed in a panel, as agent_open does, without the list. |
| `agent_open_4` |  | Opens the fourth agent of config.5ed in a panel, as agent_open does, without the list. |
| `agent_paste` | `Control+Shift+V`, `Shift+Insert` | In an agent pane, pastes the clipboard to the program. The program gets it as a paste if it asked for that. |
| `agent_scroll_page_down` | `Shift+PageDown` | In an agent pane, scrolls the output one screen toward the newest line. |
| `agent_scroll_page_up` | `Shift+PageUp` | In an agent pane, scrolls the output one screen back into its history. |
| `allow_mouse` |  | Shows the mouse and causes all mouse input to be processed normally. |
| `auto_indent_line_at_cursor` | `Shift+Tab` | Auto-indents the line on which the cursor sits. |
| `auto_indent_range` | `Control+Tab` | Auto-indents the range between the cursor and the mark. |
| `auto_indent_whole_file` |  | Auto-indents every line of the current buffer. |
| `backspace_alpha_numeric_boundary` | `Control+Backspace` | Delete characters between the cursor position and the first alphanumeric boundary to the left. |
| `backspace_char` | `Backspace` | Deletes the character to the left of the cursor. |
| `basic_change_active_panel` |  | Makes the panel with the next higher view_id the active panel, build panel included. change_active_panel does the same but skips the build panel. |
| `begin_clipboard_collection_mode` |  | Lets you copy several strings in other applications and then switch back to 5ed and paste them all. |
| `build_in_build_panel` | `Alt+M` | Looks for a build.sh or makefile in the current and parent directories.  Runs the first that it finds and prints the output to *compilation*.  Puts the *compilation* buffer in a panel at the footer of the current view. |
| `build_search` |  | Looks for a build.sh or makefile in the current and parent directories.  Runs the first that it finds and prints the output to *compilation*. |
| `center_view` | `Control+E` | Centers the view vertically on the line on which the cursor sits. |
| `change_active_panel` | `Control+Comma`, `Control+Comma`, `Control+Comma` | Change the currently active panel, moving to the panel with the next highest view_id. |
| `change_active_panel_backwards` | `Control+Shift+Comma`, `Control+Shift+Comma`, `Control+Shift+Comma` | Change the currently active panel, moving to the panel with the next lowest view_id. |
| `change_to_build_panel` | `Alt+Period` | If the special build panel is open, makes the build panel the active panel. |
| `clean_all_lines` |  | Removes trailing whitespace from all lines and removes all blank lines in the current buffer. |
| `clean_trailing_whitespace` |  | Removes trailing whitespace from all lines in the current buffer. |
| `clear_all_themes` |  | Removes every theme from the theme list. |
| `clear_clipboard` |  | Clears the clipboard history. |
| `click_set_cursor` |  | Sets the cursor position to the mouse position. |
| `click_set_cursor_and_mark` |  | Sets the cursor position and mark to the mouse position. |
| `click_set_cursor_if_lbutton` |  | If the mouse left button is pressed, sets the cursor position to the mouse position. |
| `click_set_mark` |  | Sets the mark position to the mouse position. |
| `clipboard_record_clip` |  | Saves a text that another application copied onto the clipboard history. 5ed runs this itself when the clipboard changes. |
| `close_all_code` |  | Closes any buffer with a filename ending with an extension configured to be recognized as a code file type. |
| `close_build_panel` | `Alt+Comma` | If the special build panel is open, closes it. |
| `close_panel` |  | Closes the currently active panel if it is not the only panel open. |
| `command_lister` | `Alt+X`, `Alt+X`, `Alt+X` | Opens an interactive list of all registered commands. |
| `comment_line` |  | Insert '//' at the beginning of the line after leading whitespace. |
| `comment_line_toggle` | `Control+Semicolon` | Turns uncommented lines into commented lines and vice versa for comments starting with '//'. |
| `copy` | `Control+C` | Copy the text in the range from the cursor to the mark onto the clipboard. |
| `cursor_mark_swap` | `Control+M` | Swaps the position of the cursor and the mark. |
| `cut` | `Control+X` | Cut the text in the range from the cursor to the mark onto the clipboard. |
| `decrease_face_size` |  | Decrease the size of the face used by the current buffer. |
| `default_file_externally_modified` |  | Responds to a file that changed on disk: reloads its buffer when the buffer has no unsaved changes and reload_changed_files is true, and otherwise prints a message. |
| `default_startup` |  | Runs when 5ed starts: loads the themes, opens the files named on the command line in two panels, and loads the project of the hot directory when automatically_load_project is true. |
| `default_try_exit` |  | Runs when the window is closed: asks first when a buffer has unsaved changes, then exits. |
| `default_view_input_handler` |  | Runs for each view. Reads the keys, the mouse and the typed text and runs the command bound to them. In an agent pane it sends them to the program. |
| `delete_alpha_numeric_boundary` | `Control+Delete` | Delete characters between the cursor position and the first alphanumeric boundary to the right. |
| `delete_char` | `Delete` | Deletes the character to the right of the cursor. |
| `delete_current_scope` | `Alt+Minus` | Deletes the braces surrounding the currently selected scope.  Leaves the contents within the scope. |
| `delete_file_query` |  | Deletes the file of the current buffer if 5ed has the appropriate access rights. Will ask the user for confirmation first. |
| `delete_line` | `Control+Shift+D` | Delete the line the on which the cursor sits. |
| `delete_range` | `Control+D` | Deletes the text in the range between the cursor and the mark. |
| `duplicate_line` | `Control+L` | Create a copy of the line on which the cursor sits. |
| `execute_any_cli` | `Alt+Z` | Queries for an output buffer name and system command, runs the system command as a CLI and prints the output to the specified buffer. |
| `execute_previous_cli` | `Alt+Shift+Z` | If the command execute_any_cli has already been used, this will execute a CLI reusing the most recent buffer name and command. |
| `exit_5ed` | `Alt+F4`, `Alt+F4`, `Alt+F4` | Attempts to close 5ed. |
| `git_open` | `Alt+G`, `Alt+G`, `Alt+G` | Opens the git panel for the repository that holds the file you are editing (or the project directory), in a panel on the right: boxes for the status, files, branches, commits and stashes, and the diff or log of the selected line. j and k move, Tab and 1 to 5 change box, Enter opens a file, R reads the repository again, ? lists the keys and q closes it. Used in the panel, it closes it. |
| `go_to_user_directory` |  | Makes the 5ed config directory the hot directory. Creates the directory when it is missing. |
| `goto_beginning_of_file` | `Control+PageUp` | Sets the cursor to the beginning of the file. |
| `goto_end_of_file` | `Control+PageDown` | Sets the cursor to the end of the file. |
| `goto_first_jump` | `Alt+Shift+M` | If a buffer containing jump locations has been locked in, goes to the first jump in the buffer. |
| `goto_first_jump_same_panel_sticky` |  | If a buffer containing jump locations has been locked in, goes to the first jump in the buffer and views the buffer in the panel where the jump list was. |
| `goto_jump_at_cursor` |  | If the cursor is found to be on a jump location, parses the jump location and brings up the file and position in another view and changes the active panel to the view containing the jump. |
| `goto_jump_at_cursor_same_panel` |  | If the cursor is found to be on a jump location, parses the jump location and brings up the file and position in this view, losing the compilation output or jump list. |
| `goto_line` | `Control+G` | Queries the user for a number, and jumps the cursor to the corresponding line. |
| `goto_next_jump` | `Alt+N` | If a buffer containing jump locations has been locked in, goes to the next jump in the buffer, skipping sub jump locations. |
| `goto_next_jump_no_skips` |  | If a buffer containing jump locations has been locked in, goes to the next jump in the buffer, and does not skip sub jump locations. |
| `goto_prev_jump` | `Alt+Shift+N` | If a buffer containing jump locations has been locked in, goes to the previous jump in the buffer, skipping sub jump locations. |
| `goto_prev_jump_no_skips` |  | If a buffer containing jump locations has been locked in, goes to the previous jump in the buffer, and does not skip sub jump locations. |
| `hide_filebar` |  | Sets the current view to hide its filebar. |
| `hide_scrollbar` |  | Sets the current view to hide its scrollbar. |
| `if0_off` | `Alt+I` | Surrounds the range between the cursor and the mark with '#if 0' and '#endif'. |
| `if_read_only_goto_position` | `Return` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor. |
| `if_read_only_goto_position_same_panel` | `Shift+Return` | If the buffer in the active view is writable, inserts a character, otherwise performs goto_jump_at_cursor_same_panel. |
| `increase_face_size` |  | Increase the size of the face used by the current buffer. |
| `interactive_kill_buffer` | `Control+K` | Interactively kill an open buffer. |
| `interactive_new` | `Control+N` | Interactively creates a new file. |
| `interactive_open` |  | Interactively opens a file. |
| `interactive_open_or_new` | `Control+O` | Interactively open a file out of the file system. |
| `interactive_switch_buffer` | `Control+I` | Interactively switch to an open buffer. |
| `jump_to_definition` |  | List all definitions in the code index and jump to one chosen by the user. |
| `jump_to_definition_at_cursor` | `Control+W` | Jump to the first definition in the code index matching an identifier at the cursor |
| `jump_to_last_point` | `Control+P` | Jumps back to the place you jumped from last. Repeating it goes back through the places before that. |
| `keyboard_macro_finish_recording` | `Control+Shift+U` | Stop macro recording, do nothing if macro recording is not already started |
| `keyboard_macro_replay` | `Alt+U` | Replay the most recently recorded keyboard macro |
| `keyboard_macro_start_recording` | `Control+U` | Start macro recording, do nothing if macro recording is already started |
| `kill_buffer` | `Control+Shift+K` | Kills the current buffer. |
| `left_adjust_view` | `Control+Shift+E` | Sets the left size of the view near the x position of the cursor. |
| `list_all_functions_all_buffers` |  | Creates a jump list of lines from all buffers that appear to define or declare functions. |
| `list_all_functions_all_buffers_lister` |  | Creates a lister of locations that look like function definitions and declarations all buffers. |
| `list_all_functions_current_buffer` |  | Creates a jump list of lines of the current buffer that appear to define or declare functions. |
| `list_all_functions_current_buffer_lister` | `Control+Shift+I` | Creates a lister of locations that look like function definitions and declarations in the buffer. |
| `list_all_locations` | `Control+Shift+F` | Queries the user for a string and lists all exact case-sensitive matches found in all open buffers. |
| `list_all_locations_case_insensitive` |  | Queries the user for a string and lists all exact case-insensitive matches found in all open buffers. |
| `list_all_locations_of_identifier` | `Control+Shift+T` | Reads a token or word under the cursor and lists all exact case-sensitive matches in all open buffers. |
| `list_all_locations_of_identifier_case_insensitive` |  | Reads a token or word under the cursor and lists all exact case-insensitive matches in all open buffers. |
| `list_all_locations_of_selection` | `Control+Shift+G` | Reads the string in the selected range and lists all exact case-sensitive matches in all open buffers. |
| `list_all_locations_of_selection_case_insensitive` |  | Reads the string in the selected range and lists all exact case-insensitive matches in all open buffers. |
| `list_all_locations_of_type_definition` | `Alt+D` | Queries user for string, lists all locations of strings that appear to define a type whose name matches the input string. |
| `list_all_locations_of_type_definition_of_identifier` | `Alt+Shift+T` | Reads a token or word under the cursor and lists all locations of strings that appear to define a type whose name matches it. |
| `list_all_substring_locations` |  | Queries the user for a string and lists all case-sensitive substring matches found in all open buffers. |
| `list_all_substring_locations_case_insensitive` | `Alt+F` | Queries the user for a string and lists all case-insensitive substring matches found in all open buffers. |
| `load_project` |  | Looks for a project.5ed file in the current directory and tries to load it.  Looks in parent directories until a project file is found or there are no more parents. |
| `load_theme_current_buffer` |  | Parse the current buffer as a theme file and add the theme to the theme list. If the buffer has a .5ed postfix in its name, it is removed when the name is saved. |
| `load_themes_default_folder` |  | Loads all the theme files in the default theme folder. |
| `load_themes_hot_directory` |  | Loads all the theme files in the current hot directory. |
| `make_directory_query` |  | Queries the user for a name and creates a new directory with the given name. |
| `mouse_wheel_change_face_size` |  | Reads the state of the mouse wheel and uses it to either increase or decrease the face size. |
| `mouse_wheel_scroll` |  | Reads the scroll wheel value from the mouse state and scrolls accordingly. |
| `move_down` | `Down` | Moves the cursor down one line. |
| `move_down_10` |  | Moves the cursor down ten lines. |
| `move_down_textual` |  | Moves down to the next line of actual text, regardless of line wrapping. |
| `move_down_to_blank_line` |  | Seeks the cursor down to the next blank line. |
| `move_down_to_blank_line_end` | `Control+Down` | Seeks the cursor down to the next blank line and places it at the end of the line. |
| `move_down_to_blank_line_skip_whitespace` |  | Seeks the cursor down to the next blank line and places it at the first character that is not whitespace on that line. |
| `move_left` | `Left` | Moves the cursor one character to the left. |
| `move_left_alpha_numeric_boundary` | `Control+Left` | Seek left for boundary between alphanumeric characters and non-alphanumeric characters. |
| `move_left_alpha_numeric_or_camel_boundary` | `Alt+Left` | Seek left for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `move_left_token_boundary` |  | Seek left for the next beginning of a token. |
| `move_left_whitespace_boundary` | `Control+Left` | Seek left for the next boundary between whitespace and non-whitespace. |
| `move_left_whitespace_or_token_boundary` |  | Seek left for the next end of a token or boundary between whitespace and non-whitespace. |
| `move_line_down` | `Alt+Down` | Swaps the line under the cursor with the line below it, and moves the cursor down with it. |
| `move_line_up` | `Alt+Up` | Swaps the line under the cursor with the line above it, and moves the cursor up with it. |
| `move_right` | `Right` | Moves the cursor one character to the right. |
| `move_right_alpha_numeric_boundary` | `Control+Right` | Seek right for boundary between alphanumeric characters and non-alphanumeric characters. |
| `move_right_alpha_numeric_or_camel_boundary` | `Alt+Right` | Seek right for boundary between alphanumeric characters or camel case word and non-alphanumeric characters. |
| `move_right_token_boundary` |  | Seek right for the next end of a token. |
| `move_right_whitespace_boundary` | `Control+Right` | Seek right for the next boundary between whitespace and non-whitespace. |
| `move_right_whitespace_or_token_boundary` |  | Seek right for the next end of a token or boundary between whitespace and non-whitespace. |
| `move_up` | `Up` | Moves the cursor up one line. |
| `move_up_10` |  | Moves the cursor up ten lines. |
| `move_up_to_blank_line` |  | Seeks the cursor up to the next blank line. |
| `move_up_to_blank_line_end` | `Control+Up` | Seeks the cursor up to the next blank line and places it at the end of the line. |
| `move_up_to_blank_line_skip_whitespace` |  | Seeks the cursor up to the next blank line and places it at the first character that is not whitespace on that line. |
| `multi_paste` |  | Paste multiple entries from the clipboard at once |
| `multi_paste_interactive` |  | Paste multiple lines from the clipboard history, controlled with arrow keys |
| `multi_paste_interactive_quick` |  | Paste multiple lines from the clipboard history, controlled by typing the number of lines to paste |
| `open_all_code` |  | Opens all code files in the hot directory. A file is code when its extension is listed in treat_as_code in config.5ed. |
| `open_all_code_recursive` |  | Works as open_all_code but also runs in all subdirectories. |
| `open_file_in_quotes` | `Alt+1` | Reads a filename from surrounding '"' characters and attempts to open the corresponding file. |
| `open_in_other` | `Alt+O`, `Alt+O`, `Alt+O` | Interactively opens a file in the other panel. |
| `open_long_braces` | `Control+LeftBracket` | At the cursor, insert a '{' and '}' separated by a blank line. |
| `open_long_braces_break` | `Control+Shift+RightBracket` | At the cursor, insert a '{' and '}break;' separated by a blank line. |
| `open_long_braces_semicolon` | `Control+Shift+LeftBracket` | At the cursor, insert a '{' and '};' separated by a blank line. |
| `open_matching_file_cpp` | `Alt+2` | If the current file is a *.cpp or *.h, attempts to open the corresponding *.h or *.cpp file in the other view. |
| `open_panel_hsplit` |  | Create a new panel by horizontally splitting the active panel. |
| `open_panel_vsplit` |  | Create a new panel by vertically splitting the active panel. |
| `page_down` | `PageDown` | Scrolls the view down one view height and moves the cursor down one view height. |
| `page_up` | `PageUp` | Scrolls the view up one view height and moves the cursor up one view height. |
| `paste` |  | At the cursor, insert the text at the top of the clipboard. |
| `paste_and_indent` | `Control+V` | Paste from the top of clipboard and run auto-indent on the newly pasted text. |
| `paste_next` |  | If the previous command was paste or paste_next, replaces the paste range with the next text down on the clipboard, otherwise operates as the paste command. |
| `paste_next_and_indent` | `Control+Shift+V` | Paste the next item on the clipboard and run auto-indent on the newly pasted text. |
| `place_in_scope` | `Alt+ForwardSlash` | Wraps the code contained in the range between cursor and mark with a new curly brace scope. |
| `project_command_F1` |  | Runs the command that fkey_command names for F1, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F10` |  | Runs the command that fkey_command names for F10, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F11` |  | Runs the command that fkey_command names for F11, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F12` |  | Runs the command that fkey_command names for F12, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F13` |  | Runs the command that fkey_command names for F13, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F14` |  | Runs the command that fkey_command names for F14, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F15` |  | Runs the command that fkey_command names for F15, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F16` |  | Runs the command that fkey_command names for F16, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F2` |  | Runs the command that fkey_command names for F2, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F3` |  | Runs the command that fkey_command names for F3, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F4` |  | Runs the command that fkey_command names for F4, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F5` |  | Runs the command that fkey_command names for F5, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F6` |  | Runs the command that fkey_command names for F6, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F7` |  | Runs the command that fkey_command names for F7, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F8` |  | Runs the command that fkey_command names for F8, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_F9` |  | Runs the command that fkey_command names for F9, in the project file or in config.5ed. An fkey_command_override for your user_name wins. |
| `project_command_lister` | `Alt+Shift+X`, `Alt+Shift+X`, `Alt+Shift+X` | Open a lister of all commands in the currently loaded project. |
| `project_fkey_command` | `F1`, `F2`, `F3`, `F4`, `F5`, `F6`, `F7`, `F8`, `F9`, `F10`, `F11`, `F12`, `F13`, `F14`, `F15`, `F16` | Run an 'fkey command' configured in a project.5ed file.  Determines the index of the 'fkey command' by which function key or numeric key was pressed to trigger the command. |
| `project_go_to_root_directory` | `Control+H` | Changes 5ed's hot directory to the root directory of the currently loaded project. With no loaded project nothing happens. |
| `project_reprint` |  | Prints the current project to the file it was loaded from; prints in the most recent project file version |
| `query_replace` | `Control+Q` | Queries the user for two strings, and incrementally replaces every occurrence of the first string with the second string. |
| `query_replace_identifier` | `Control+Shift+Q` | Queries the user for a string, and incrementally replace every occurrence of the word or token found at the cursor with the specified string. |
| `query_replace_selection` | `Alt+Q` | Queries the user for a string, and incrementally replace every occurrence of the string found in the selected range with the specified string. |
| `quick_swap_buffer` | `Alt+BackwardSlash`, `Alt+BackwardSlash`, `Alt+BackwardSlash` | Change to the most recently used buffer in this view - or to the top of the buffer stack if the most recent doesn't exist anymore |
| `redo` | `Control+Y` | Advances forwards through the undo history of the current buffer. |
| `redo_all_buffers` |  | Advances forward through the undo history in the buffer containing the most recent regular edit. |
| `rename_file_query` |  | Queries the user for a new name and renames the file of the current buffer, altering the buffer's name too. |
| `reload_from_disk` |  | Replaces the text of the active buffer with the text of its file on disk. This is one edit: undo brings your text back, even unsaved edits. |
| `reopen` | `Control+Shift+O` | Reopen the current buffer from the hard drive. |
| `replace_in_all_buffers` |  | Queries the user for a needle and string. Replaces all occurrences of needle with string in all editable buffers. |
| `replace_in_buffer` |  | Queries the user for a needle and string. Replaces all occurrences of needle with string in the active buffer. |
| `replace_in_range` | `Control+A` | Queries the user for a needle and string. Replaces all occurrences of needle with string in the range between cursor and the mark in the active buffer. |
| `reverse_search` | `Control+R` | Begins an incremental search up through the current buffer for a user specified string. |
| `reverse_search_identifier` |  | Begins an incremental search up through the current buffer for the word or token under the cursor. |
| `save` | `Control+S` | Saves the current buffer. |
| `save_all_dirty_buffers` | `Control+Shift+S`, `Control+Shift+S` | Saves all buffers marked dirty (showing the '*' indicator). |
| `save_to_query` |  | Queries the user for a file name and saves the contents of the current buffer, altering the buffer's name too. |
| `search` | `Control+F` | Begins an incremental search down through the current buffer for a user specified string. |
| `search_identifier` | `Control+T` | Begins an incremental search down through the current buffer for the word or token under the cursor. |
| `seek_beginning_of_line` | `Home` | Seeks the cursor to the beginning of the visual line. |
| `seek_beginning_of_textual_line` |  | Seeks the cursor to the beginning of the line across all text. |
| `seek_end_of_line` | `End` | Seeks the cursor to the end of the visual line. |
| `seek_end_of_textual_line` |  | Seeks the cursor to the end of the line across all text. |
| `select_all` |  | Puts the cursor at the top of the file, and the mark at the bottom of the file. |
| `select_next_scope_absolute` | `Alt+Quote` | Finds the first scope started by '{' after the cursor and puts the cursor and mark on the '{' and '}'. |
| `select_next_scope_after_current` | `Alt+Shift+Quote` | If a scope is selected, find first scope that starts after the selected scope. Otherwise find the first scope that starts after the cursor. |
| `select_prev_scope_absolute` | `Alt+RightBracket` | Finds the first scope started by '{' before the cursor and puts the cursor and mark on the '{' and '}'. |
| `select_prev_top_most_scope` | `Alt+Shift+RightBracket` | Finds the first scope that starts before the cursor, then finds the top most scope that contains that scope. |
| `select_surrounding_scope` | `Alt+LeftBracket` | Finds the scope enclosed by '{' '}' surrounding the cursor and puts the cursor and mark on the '{' and '}'. |
| `select_surrounding_scope_maximal` | `Alt+Shift+LeftBracket` | Selects the top-most scope that surrounds the cursor. |
| `set_eol_mode_from_contents` |  | Sets the buffer's line ending mode to match the contents of the buffer. |
| `set_eol_mode_to_binary` |  | Puts the buffer in bin line ending mode. |
| `set_eol_mode_to_crlf` |  | Puts the buffer in crlf line ending mode. |
| `set_eol_mode_to_lf` |  | Puts the buffer in lf line ending mode. |
| `set_face_size` |  | Set face size of the face used by the current buffer. |
| `set_face_size_this_buffer` |  | Set face size of the face used by the current buffer; if any other buffers are using the same face a new face is created so that only this buffer is affected |
| `set_mark` | `Control+Space` | Sets the mark to the current position of the cursor. |
| `set_mode_to_notepad_like` |  | Sets the edit mode to Notepad like. |
| `set_mode_to_original` |  | Sets the edit mode to 5ed original. |
| `show_filebar` |  | Sets the current view to show its filebar. |
| `show_scrollbar` |  | Sets the current view to show its scrollbar. |
| `snipe_backward_whitespace_or_token_boundary` | `Alt+Backspace` | Delete a single, whole token on or to the left of the cursor and post it to the clipboard. |
| `snipe_forward_whitespace_or_token_boundary` | `Alt+Delete` | Delete a single, whole token on or to the right of the cursor and post it to the clipboard. |
| `snippet_lister` | `Control+J` | Opens a snippet lister for inserting whole pre-written snippets of text. |
| `suppress_mouse` |  | Hides the mouse and causes all mouse input (clicks, position, wheel) to be ignored. |
| `swap_panels` | `Control+2` | Swaps the active panel with its sibling. |
| `theme_lister` |  | Opens an interactive list of all registered themes. |
| `to_lowercase` |  | Converts all ascii text in the range between the cursor and the mark to lowercase. |
| `to_uppercase` |  | Converts all ascii text in the range between the cursor and the mark to uppercase. |
| `toggle_filebar` | `Alt+B` | Toggles the visibility status of the current view's filebar. |
| `toggle_fps_meter` |  | Toggles the visibility of the FPS performance meter |
| `toggle_fullscreen` |  | Toggle fullscreen mode on or off.  The change(s) do not take effect until the next frame. |
| `toggle_highlight_enclosing_scopes` |  | In code files scopes surrounding the cursor are highlighted with distinguishing colors. |
| `toggle_highlight_line_at_cursor` |  | Toggles the line highlight at the cursor. |
| `toggle_line_numbers` |  | Toggles the left margin line numbers. |
| `toggle_line_wrap` |  | Toggles the line wrap setting on this buffer. |
| `toggle_mouse` |  | Toggles the mouse suppression mode, see suppress_mouse and allow_mouse. |
| `toggle_paren_matching_helper` |  | In code files matching parentheses pairs are colored with distinguishing colors. |
| `toggle_show_whitespace` |  | Toggles the current buffer's whitespace visibility status. |
| `toggle_virtual_whitespace` |  | Toggles virtual whitespace for all files. |
| `uncomment_line` |  | If present, delete '//' at the beginning of the line after leading whitespace. |
| `undo` | `Control+Z` | Advances backwards through the undo history of the current buffer. |
| `undo_all_buffers` |  | Advances backward through the undo history in the buffer containing the most recent regular edit. |
| `view_buffer_other_panel` | `Control+1` | Set the other non-active panel to view the buffer that the active panel views, and switch to that panel. |
| `view_jump_list_with_lister` | `Control+Shift+Period` | When executed on a buffer with jumps, creates a persistent lister for all the jumps |
| `word_complete` | `Tab` | Iteratively tries completing the word to the left of the cursor with other words in open buffers that have the same prefix string. |
| `word_complete_drop_down` | `Shift+Control+Tab` | Word complete with drop down menu. |
| `write_block` | `Alt+R` | At the cursor, insert a block comment. |
| `write_hack` |  | At the cursor, insert a '// HACK' comment, includes user name if it was specified in config.5ed. |
| `write_note` | `Alt+Y` | At the cursor, insert a '// NOTE' comment, includes user name if it was specified in config.5ed. |
| `write_space` |  | Inserts a space. |
| `write_text_and_auto_indent` |  | Inserts text and auto-indents the line on which the cursor sits if any of the text contains 'layout punctuation' such as ;:{}()[]# and new lines. |
| `write_text_input` |  | Inserts whatever text was used to trigger this command. |
| `write_todo` | `Alt+T` | At the cursor, insert a '// TODO' comment, includes user name if it was specified in config.5ed. |
| `write_underscore` |  | Inserts an underscore. |
| `write_zero_struct` | `Control+0` | At the cursor, insert a ' = {};'. |
