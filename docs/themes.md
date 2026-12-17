# Themes

A theme is a `.5ed` file that sets colors and the size and motion of things, with an optional folder of shaders next to it. 5ed ships these in `ship_files/themes/`: `theme-5ed`, `theme-command-deck`, `theme-crt`, `theme-fleury`, `theme-handmade-hero`, `theme-hjortshoej`, `theme-midnight`, `theme-navy`, `theme-soft`, `theme-stb`, `theme-stb-dark`, `theme-strange`, `theme-sunlight`, `theme-twilight` and `theme-wombat`.

These themes show different parts of the theme format.

- `theme-command-deck` is the shipped default. It pairs Martian Mono Condensed for code with Inter SemiBold for controls (see [config](config.md)). Panes are rounded cards on the ground, with an iridescent rim around the active pane; the title and strips use pill tags and mood pills with small dashed-ring faces (Saved, Listening, Thinking, Failed, Idle). The panel header carries a status dot, the directory dimmed beside the bright file name, an outlined `MOD` pill while the buffer has unsaved changes, and on the right the language and line ending with a filled mint `PANEL n · ACTIVE` chip on the focused pane (a muted `PANEL n` on the others); the active pane also gets a 2 px mint top rule, a 4 px mint gutter bar beside the cursor line and an accent line number. The status strip shows the mode pill (`5ED`, or `NOTEPAD-LIKE` in notepad-like mode), the branch pill when the Git panel knows it, FOLLOW and agent activity, the compact file path and `Ln N, Col N`, then on the right `SPACES: n`, the line ending (`LF`, `CRLF` or `BIN`), the language, `THEME: <current>` and the Saved or error pills; fields drop from the left of that group when the pane is narrow. In notepad-like mode a lavender one-line explainer above the status strip names the real toggle commands `set_mode_to_notepad_like` and `set_mode_to_original`. The block cursor moves without animation. The shader in `theme-command-deck/post.frag` gives saturated accents a faint glow and draws the pixel equalizer along the bottom of the 62 px hint bar; the theme sets `style_shader_fps = 24;`, so the wave moves while the window has focus and pauses when it is idle or away. The shipped UI face is Inter SemiBold, a rounded OFL sans; the Barlow Condensed faces remain in `fonts/` for themes that want the narrower look.

  Set `style_workspace_chrome = 2;` to use this layout in a custom theme. The command lister is a fold card with a weave flap and captions, a segmented pill row and a pill query well. Command rows show the command id with a right-aligned key-chord pill where the command is bound and no inline description; the selected command's description sits in the description line at the bottom of the card, with its command id at the right. The theme picker (`theme_lister`) shows a six-swatch strip on each row and a `CURRENT` badge on the active theme; its right-hand preview pane (`PREVIEW · <name>`) draws a tab strip, nine sample code lines coloured from the selected theme's syntax palette, a mini status line and a 2×3 swatch strip (ground, raised, border, muted, mid, ink) with hex values. Clicking the card's fold flap folds it to the flap band (`folded · click to unfold`, `Click the card to unfold it`); clicking again unfolds it, and the fold resets when the lister closes or another one opens. Short panels show descriptions inline. Chevrons mark selections in pickers and Git. The Git panel fills the work area as a rounded card on the ground with the iridescent focused-pane rim (the panes are not drawn beneath it); its header row is a filled mint GIT pill, the repository path and a red in-progress pill while a Git operation runs. Inside, Git draws its boxes as rounded glass cards with pill headers and counts, and the diff header as a pill with +N and −N pills and the hunk count (`N hunks`); each `@@` hunk line carries a right-aligned `Hunk i/n` badge, file status letters are coloured (staged mint, worktree red, untracked `??` butter), and the command-log line sits at the bottom right (`$ <newest result>`, or `$ no commands yet`, errors red). Added lines are mint on a faint mint band, removed lines red on a faint red band, hunk headers sky, metadata lines peach and context lines dimmed. Build results appear above `*compilation*` as a rounded card with a verdict row (a mood pill Passed, Failed or Running, `N errors · M warnings · exit N`, and a pill keycap to build again), circular `!` flags in the source gutter for each reported line, and an error count in the status strip. With framed chrome and no project open or real file loaded, 5ed draws the start screen instead of the panes: a hero, recent projects (j/k or Up/Down to select, Enter to open), primary actions with their real key chords and a recent-commits table read with `git log` for the most recent repositories. Recent projects are saved in `<user directory>/recent-projects.txt` (normally `~/.config/5ed/recent-projects.txt`), one `path<TAB>unix_secs` line per project, newest first, deduplicated and capped at 12. The start screen adds no commands or bindings; its actions run existing commands.

![Command Deck showing build errors in the source gutter and the compiler output below](screenshots/build-failure.png)

- `theme-navy` uses the workspace chrome with a flowing pixel background. Set `style_workspace_chrome = 1;` in another theme to use the same layout with its colors. The background moves only while 5ed has the focus, and stops after two minutes with no input (`animation_idle_timeout` in [config](config.md)). Set `style_shader_fps = 0;` in a copy of Navy to keep it still. To go back to it, set `default_theme_name = "navy";`, and `default_font_name = "adwaita-mono.ttf";` and `ui_font_name = "";` for its fonts.
- `theme-crt` has a `post.frag` (scanlines, a color fringe, dark corners) in the folder `theme-crt/`.
- `theme-soft` uses the style entries: rounded list items and cursor, a bar cursor that glides (`style_anim_cursor_ms`) and wider panel borders.

The rest of this page is the reference: the colors, the style entries, the shader inputs, the version line and how a running 5ed reads a changed theme.

## Choosing a theme

- At startup, `default_theme_name` in [config](config.md) names the theme. It is the file name without `.5ed`, so `"wombat"` and `"theme-wombat"` both load `theme-wombat.5ed`.
- While 5ed runs, use `Alt+X` to run `theme_lister` and choose a loaded theme. With workspace chrome enabled, the picker shows six palette swatches per row, marks the current theme with `CURRENT`, and previews the selected theme's chrome, syntax colours and surface swatches beside the list.

![The theme picker with palette swatches per row and a preview of the selected theme](screenshots/theme-picker.png)

At startup 5ed loads every `*.5ed` file in the `themes/` folder of each place in [Getting started](getting-started.md#where-files-live). The name of a theme is the file name without `.5ed`. If two files have the same name, the lookup finds the first one that was loaded.

## Writing a theme

Copy a shipped theme to the `themes/` folder of your config directory and edit it. Each line assigns one color:

    defcolor_back = 0xFF0C0C0C;
    defcolor_text_default = 0xFF90B080;
    defcolor_comment_pop = {0xFF00A000, 0xFFA00000};
    defcolor_char_constant = defcolor_str_constant;

- A color is `0xAARRGGBB`: alpha, red, green, blue, two hex digits each. Use `FF` for alpha to get a solid color.
- A color can also be another color's name. It then has that color's value.
- Some entries take a list of colors: `defcolor_comment_pop` has two (one for `NOTE`, one for `TODO`), and `defcolor_back_cycle` and `defcolor_text_cycle` have four (they cycle with the nesting depth of scopes and parentheses).
- `theme-5ed.5ed` sets every color, so it is the list of names.

The theme file can also have a [version line](#version), the [style entries](#style) and a folder of [shaders](#shaders). To try a theme file without restarting, open it in 5ed and run `load_theme_current_buffer`. It adds the theme to the list and switches to it. If the file has errors, they are printed to `*messages*` and nothing changes. `load_themes_hot_directory` loads all themes of the current directory. `clear_all_themes` empties the list.

## Colors

Every color name, what it colors, and the value in 5ed's built-in colors (what you see with no theme, or when a theme leaves a name out). A theme that sets all of them is `theme-5ed.5ed`. A name with two or four colors takes a list.

| Name | What it colors | Built-in |
| --- | --- | --- |
| `defcolor_back` | The background of text | `0xFF0C0C0C` |
| `defcolor_margin` | The border of a panel | `0xFF181818` |
| `defcolor_margin_hover` | The border of a panel or box under the pointer | `0xFF252525` |
| `defcolor_margin_active` | The border of the active panel or the focused box | `0xFF323232` |
| `defcolor_list_item` | A list item: the first color is its background, the second the background of the next kind | `{0xFF181818, 0xFF0C0C0C}` |
| `defcolor_list_item_hover` | The same, under the pointer | `{0xFF252525, 0xFF181818}` |
| `defcolor_list_item_active` | The same, for the selected item | `{0xFF323232, 0xFF323232}` |
| `defcolor_cursor` | The cursor; the second color is used while a keyboard macro records | `{0xFF00EE00, 0xFFEE7700}` |
| `defcolor_at_cursor` | The text under a block cursor | `0xFF0C0C0C` |
| `defcolor_highlight_cursor_line` | The line of the cursor | `0xFF1E1E1E` |
| `defcolor_highlight` | The selection and search matches | `0xFFDDEE00` |
| `defcolor_at_highlight` | The text on a highlight | `0xFFFF44DD` |
| `defcolor_mark` | The mark, and the cursor of a panel that is not active | `0xFF494949` |
| `defcolor_text_default` | Text with no other color | `0xFF90B080` |
| `defcolor_comment` | Comments | `0xFF2090F0` |
| `defcolor_comment_pop` | `NOTE` and `TODO` in a comment, one color each | `{0xFF00A000, 0xFFA00000}` |
| `defcolor_keyword` | Keywords | `0xFFD08F20` |
| `defcolor_str_constant`, `defcolor_char_constant`, `defcolor_int_constant`, `defcolor_float_constant`, `defcolor_bool_constant` | Constants of those kinds | `0xFF50FF30` each |
| `defcolor_include` | The file name of an `#include` | `0xFF50FF30` |
| `defcolor_preproc` | Preprocessor lines | `0xFFA0B8A0` |
| `defcolor_special_character` | Special characters, the ones 5ed draws as a code instead of the glyph (for example a byte that is not text) | `0xFFFF0000` |
| `defcolor_ghost_character` | Faint text: ghost characters, and the dim text in the git panel | `0xFF4E5E46` |
| `defcolor_highlight_junk` | The lines that the compile output names (errors) | `0xFF3A0000` |
| `defcolor_highlight_white` | The lines that the locked jump list names (search results) | `0xFF003A3A` |
| `defcolor_paste` | The fade over pasted text | `0xFFDDEE00` |
| `defcolor_undo` | The fade over text that undo or redo changed | `0xFF00DDEE` |
| `defcolor_back_cycle` | The background of nested scopes, four colors that repeat | `{0xFF130707, 0xFF071307, 0xFF070713, 0xFF131307}` |
| `defcolor_text_cycle` | The color of nested brackets, four colors that repeat | `{0xFFA00000, 0xFF00A000, 0xFF0030B0, 0xFFA0A000}` |
| `defcolor_line_numbers_back` | The line number margin | `0xFF101010` |
| `defcolor_line_numbers_text` | The line numbers | `0xFF404040` |
| `defcolor_bar` | The file bar and the boxes of the agent pane | `0xFF888888` |
| `defcolor_panel` | The surface of a pane or box (falls back to `defcolor_bar`) | `0xFF181818` |
| `defcolor_card` | The raised card and hover surface (falls back to `defcolor_bar`) | `0xFF252525` |
| `defcolor_ink2` | Secondary text, hint labels and supporting labels (falls back to `defcolor_line_numbers_text`) | `0xFFB0B0B0` |
| `defcolor_base` | Text on those bars | `0xFF000000` |
| `defcolor_pop1` | Accent text: the prompt of a query bar | `0xFF3C57DC` |
| `defcolor_pop2` | Accent text: the line ending in the file bar | `0xFFFF0000` |

## Style

A theme can also set the size of things. Each entry is a whole number (pixels, unless the table says otherwise), written like a color name: `style_panel_border = 3;`. A theme that does not set one gets the value in the table, which is how 5ed looks without a theme. A number outside the range is changed to the nearest end of the range.

| Name | What it is | Default | Range |
| --- | --- | --- | --- |
| `style_panel_border` | The border around each panel | 3 | 0 to 16 |
| `style_workspace_chrome` | Split the file bar into a pane header and status strip, and use compact listers; 2 adds the Command Deck look: rounded panes, pill bars, key hints and full-panel listers | 0 | 0, 1 or 2 |
| `style_bar_padding` | Extra height of the file bar and query bars, on top of the text | 2 | 0 to 16 |
| `style_bar_text_inset` | Distance of the bar text from the left and top of the bar | 2 | 0 to 16 |
| `style_line_number_padding` | Extra width of the line number margin | 2 | 0 to 16 |
| `style_list_border` | The border of an item in a lister | 3 | 0 to 16 |
| `style_list_text_inset` | Distance of the text of a lister item from its border | 3 | 0 to 16 |
| `style_frame_width` | The line of the frames of the git panel boxes | 1 | 1 to 4 |
| `style_list_roundness` | Rounding of the corners of a lister item, in percent of its height | the config `lister_roundness` | 0 to 100 |
| `style_cursor_roundness` | Rounding of the cursor, in percent of the width of a character | the config `cursor_roundness` | 0 to 100 |
| `style_mark_thickness` | Thickness of the line of the mark and the cursor outline | the config `mark_thickness` | 0 to 16 |
| `style_cursor_shape` | The cursor of the active panel in the 5ed mode: 0 a block, 1 a bar on the left of the character, 2 a line under it | 0 | 0 to 2 |
| `style_cursor_width` | Thickness of the bar or the line under (not used by the block) | 2 | 1 to 8 |
| `style_fade_undo_ms` | How long the text that undo or redo changed stays marked, in milliseconds (0 turns it off) | 330 | 0 to 5000 |
| `style_fade_paste_ms` | The same for pasted text | 667 | 0 to 5000 |
| `style_fade_reload_ms` | The same for the lines that a reload of a changed file brought in | 1500 | 0 to 5000 |
| `style_anim_cursor_ms` | How long the cursor of the active panel takes to move to a new place, in milliseconds (0 moves it at once) | 0 | 0 to 1000 |
| `style_anim_curve` | How that move goes: 0 slows at the end, 1 is even, 2 slows at both ends | 0 | 0 to 2 |
| `style_shader_fps` | Frames a second while the theme has a shader, so a shader that uses `time` moves (0 draws only when something changes) | 0 | 0 to 120 |

The three rows whose default is a config key (`style_list_roundness`, `style_cursor_roundness`, `style_mark_thickness`) have no value of their own. A theme that sets one replaces the config value; a theme that does not leaves the config in use. The cursor shape is for the 5ed mode; the notepad mode keeps its thin bar.

## Shaders

A theme can change how the frame is drawn with GLSL shaders. Put them in a folder with the name of the theme file, next to the theme file: for `themes/night.5ed` the folder is `themes/night/`. There are two files, and each is optional:

- `post.frag` is a pass over the finished frame. 5ed draws the frame into a texture and your shader draws that texture to the window, so it can tint, blur, darken the corners and so on.
- `ui.frag` replaces the fragment shader that draws rectangles and text. Start from the copy of the plain one in the `shaders` folder of the 5ed files (see [Getting started](getting-started.md#where-files-live)) and change it.

Each file is a whole GLSL 3.30 core source with its own `#version 330 core` line, so the line numbers in an error message are the lines of the file. `shaders/post-grayscale.frag` and `shaders/post-vignette.frag` are examples of `post.frag`.

A `post.frag` gets these:

| Name | What it is |
| --- | --- |
| `uniform sampler2D frame` | The finished frame |
| `uniform vec2 size` | The size of the frame in pixels |
| `uniform float time` | Seconds of drawing since 5ed started (it counts the frames that were drawn: with `style_shader_fps` at 0 it stands still while nothing changes). A frame after a pause adds at most a quarter second, so a shader that was paused goes on where it stopped |
| `in vec2 uv` | The place in the frame: 0,0 is the bottom left and 1,1 is the top right |
| `out vec4 out_color` | The color to draw there |

A shader cannot read files or the state of the editor. The inputs of a `ui.frag` are the ones in `shaders/ui.frag`. It can also declare `uniform float time` and `uniform vec3 background_color`, the normalized RGB value of the active theme's `defcolor_back`.

5ed draws a frame only when something changes, so an idle editor costs no CPU. A theme with a moving shader sets `style_shader_fps` (20 to 30 is enough for most effects): while the theme has a shader, 5ed draws that many frames a second, and none with the property at 0. Those frames are drawn only while the window has the focus and someone used it in the last `animation_idle_timeout` seconds (120 unless the [config](config.md) says otherwise), so a shader pauses when you look away and goes on at the next key or mouse move. The cursor move and the fades ask for frames only while they run.

The shaders are read when the theme is loaded, and again each time the theme file or one of the two shader files is saved, so you can write a shader and watch the result. A shader file that is new (or in a new folder) is seen the same way. A file that is removed is noticed with the next save of the theme file. A shader that does not compile is dropped and the plain look is used; `*messages*` gets the file name and the message of the driver. Without a `post.frag` nothing is drawn into a texture, so a theme with no shaders costs nothing.

## Version

A theme can start with `version(1);`. A theme with no version line is version 1. A theme with a higher number than this 5ed reads is not loaded: `*messages*` says which version the theme is and which this 5ed reads.

## Mistakes in a theme

A name that is not a color of this 5ed, and a value that is not a color or a list of colors, are skipped. Each one gets a line in `*messages*` with the file, the line and the name, for example `theme.5ed:12:1: warning: the name 'defcolor_nothing', skipped`. The rest of the theme still loads.

## Reload while 5ed runs

5ed watches the folder of the theme that is in use. When you save the theme file, 5ed reads it again and the colors change at once, with no command. If the new file has an error, nothing changes and the errors go to `*messages*`; fix the file and save again. A theme that was loaded from a file by `load_theme_current_buffer` or from a `themes/` folder reloads the same way.
