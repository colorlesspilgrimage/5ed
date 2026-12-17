# Configuration: `config.5ed`

5ed reads `config.5ed` at startup from the first place that has one (see [Getting started](getting-started.md#where-files-live)). The shipped file is `ship_files/config.5ed`. Copy it to your config directory and edit the copy. The file is read once; restart 5ed after a change.

Each setting is one assignment: `name = value;`. A boolean is `true` or `false`. A setting that is missing counts as `false`, `0` or the empty string, except where the table gives another default. A change to a key that is not in the table does nothing.

The state of a few settings can also be toggled while 5ed runs with the commands named in the last column. That does not write the file.

## Keys and mode

| Key | Shipped value | Meaning | Toggle command |
| --- | --- | --- | --- |
| `mapping` | `""` | `"default"` or `"choose"` loads the built-in key bindings when no `bindings.5ed` is found. `""` leaves the bindings as `bindings.5ed` set them. | |
| `mode` | `"5ed"` | `"5ed"` is the cursor and mark mode. `"notepad-like"` has one thin cursor and selection ranges. | `set_mode_to_notepad_like` |
| `bind_by_physical_key` | `false` | `true` binds keys by their place on the keyboard. `false` binds them by the letter they produce in your layout. | |
| `lalt_lctrl_is_altgr` | `false` | `true` treats left Alt together with left Control as the AltGr key. | |

## Interface

| Key | Shipped value | Meaning | Toggle command |
| --- | --- | --- | --- |
| `use_file_bars` | `true` | Panels have a bar on top with the file name and cursor position. | `toggle_filebar` |
| `hide_file_bar_in_ui` | `true` | Hides that bar in listers. | |
| `use_error_highlight` | `true` | Highlights the lines of other buffers that the compiler output in `*compilation*` names. | |
| `use_jump_highlight` | `true` | Highlights the lines that the locked jump list (a search result list, for example) names. | |
| `use_scope_highlight` | `true` | Tints the scopes around the cursor in code. | `toggle_highlight_enclosing_scopes` |
| `use_paren_helper` | `true` | Colors matching parentheses in code. | `toggle_paren_matching_helper` |
| `use_comment_keywords` | `true` | Highlights `NOTE` and `TODO` in comments. The old spelling `use_comment_keyword` still works. | |
| `highlight_line_at_cursor` | not set | Highlights the line of the cursor. | `toggle_highlight_line_at_cursor` |
| `lister_whole_word_backspace_when_modified` | `true` | In a lister, `Backspace` deletes a whole word when `Control` or `Alt` is held. | |
| `show_line_number_margins` | `true` | Shows line numbers in the left margin. | `toggle_line_numbers` |
| `enable_output_wrapping` | `false` | Wraps long lines in `*compilation*` and other output buffers. | `toggle_line_wrap` (current buffer) |
| `enable_undo_fade_out` | `true` | Shows undone text in a short fade. | |
| `cursor_roundness` | `45` | Corner radius of the cursor, 0 to 50, in percent of its width. 50 makes each side a half circle. | |
| `mark_thickness` | `2` | Width of the mark box, in pixels. | |
| `lister_roundness` | `12` | Corner radius of listers, 0 to 50, in percent of their height. | |

## Code

| Key | Shipped value | Meaning | Toggle command |
| --- | --- | --- | --- |
| `treat_as_code` | `".cpp.c.hpp.h.cc.cs.java.rs.glsl.m.mm"` | The file extensions that count as code. Write them one after the other, each with its dot. Only `.cpp`, `.h`, `.c`, `.hpp` and `.cc` buffers get the lexer, the syntax colors, `keys_code` and the [code index](code-index.md); the other extensions only matter to `open_all_code` and `close_all_code`. | |
| `enable_virtual_whitespace` | `true` | Shows wrapped lines of code at their indentation without changing the file. | `toggle_virtual_whitespace` |
| `virtual_whitespace_regular_indent` | `4` | The extra indentation of a wrapped line, in spaces. | |
| `enable_code_wrapping` | `true` | Wraps long lines of code. | |
| `automatically_indent_text_on_save` | `true` | Auto-indents a code buffer when you save it. It applies only to code in code-wrapping mode with virtual whitespace. Plain text does not use it. | |
| `indent_with_tabs` | `false` | The auto-indenter writes tabs. `false` writes spaces. | |
| `indent_width` | `4` | The width of one indent level. | |
| `default_tab_width` | `4` | The width of a tab character, in spaces. | |

## Files and projects

| Key | Shipped value | Meaning |
| --- | --- | --- |
| `automatically_save_changes_on_build` | `true` | Saves all changed buffers before `build_in_build_panel` runs. |
| `automatically_load_project` | `false` | Runs `load_project` at startup. It searches from the start directory upward for a `project.5ed`. |
| `reload_changed_files` | `true` | When a file changes on disk and its buffer has no unsaved changes, 5ed reloads the buffer within a quarter of a second and fades the changed lines. The reload is one edit, so undo reverts it. A buffer with unsaved changes is never touched: 5ed prints a message, and `reload_from_disk` takes the file on disk when you want it. With `false` 5ed only prints "Modified externally" and marks the buffer with `!`. |
| `user_name` | `"not-set"` | Your name. A project can name F-key commands per user (see [Projects](projects.md)), and some write commands insert it. |

## Theme and font

| Key | Shipped value | Meaning |
| --- | --- | --- |
| `default_theme_name` | `"command-deck"` | The theme to start with. It is the file name of a theme in a `themes/` folder, without `.5ed`. `"navy"` and `"theme-navy"` both find `themes/theme-navy.5ed`. See [Themes](themes.md). When no theme has that name, 5ed keeps its built-in colors. |
| `default_font_name` | `"MartianMono-Condensed.ttf"` | The font file. 5ed looks for it as a path, then in the `fonts/` folder of the places in [Getting started](getting-started.md#where-files-live). The shipped fonts are in `ship_files/fonts`: `MartianMono-Condensed.ttf` (narrow), `adwaita-mono.ttf`, `Inconsolata-Regular.ttf` and `liberation-mono.ttf`. Without a config file, 5ed uses `adwaita-mono.ttf`. |
| `default_font_size` | `13` | Size in points. `-f` on the command line overrides it. |
| `default_font_hinting` | `false` | Use font hinting. `-h` on the command line forces it. |
| `ui_font_name` | `"Inter-SemiBold.ttf"` | The font file for the interface: the file bar, the status bar and the query bars. 5ed looks for it as `default_font_name` does. Empty (`""`) uses the code font. The shipped interface font is `Inter-SemiBold.ttf`; `BarlowCondensed-Medium.ttf`, `BarlowCondensed-SemiBold.ttf` and `BarlowCondensed-Bold.ttf` remain as condensed alternatives, and `MartianMono-Condensed.ttf` is a narrow code font. When the file is not found, 5ed prints a message and the interface uses the code font. |
| `ui_font_size` | `12` | Size of the interface font in points. Inter is a little taller and wider than the code font, so the shipped value is one point below the code size. `0` uses the size of the code font. `-f` on the command line sets this size too. |
| `show_key_hints` | `true` | With the command deck theme, a row along the bottom of the window shows the keys of whatever has the focus: an editor panel, a query bar, a lister, the git panel, an agent pane or the build panel. The keys come from the active bindings, so a rebinding shows at once. The git panel's key line moves into this row. `false` hides it, and the git panel draws its key line itself again. Other themes do not draw the row. |
| `default_font_aa_mode` | `"8bit"` | `"8bit"` draws glyphs with 256 opacity levels. `"1bit"` draws them with on or off pixels. |
| `animation_idle_timeout` | `120` | Seconds with no input before a theme that animates (such as Navy's moving background) stops. A key, a click, the wheel or a mouse move over the window starts it again. `"never"` or `0` keeps it moving for as long as the window has focus. Whatever the value, the animation stops while another window has the focus, so an idle 5ed costs no CPU. A config without the key uses 120. |

## Git panel

| Key | Shipped value | Meaning |
| --- | --- | --- |
| `git_panel_commit_count` | `300` | How many commits the Commits box lists, from 1 to 5000. A larger number makes each refresh slower in a big repository. |
| `git_panel_graph` | `true` | Draws the branch graph (`*`, `\|`, `/`) in front of each commit in the Commits box. Turn it off for a plain list. |
| `git_panel_width_percent` | `85` | How much of the window the panel takes when it opens, from 30 to 95. With the framed chrome (`style_workspace_chrome = 2`, the default) the panel fills the work area and this setting applies to the other themes. See [Git panel](git.md). |

## Agents

| Key | Shipped value | Meaning |
| --- | --- | --- |
| `agent_open_touched_files` | `false` | Opens the text files that an agent writes and that are not open yet, as buffers. 5ed watches the directory the agent runs in. See [Agent panes](agents.md#open-the-files-the-agent-makes). |
| `agent_follow_edits` | `false` | Starts with follow mode on: when an agent changes an open file, the editor panel shows that file at the change. A key or click in an editor panel turns follow off. See [Agent panes](agents.md#watch-the-agent-work). |
| `agents` | `claude` and `codex` | The agents that `agent_open` offers. A list of named entries, each with `.command` and, if wanted, `.args`, `.cwd` and `.env`. See [Agent panes](agents.md). Only this file can set it. A project cannot. |
