# Themes

A theme is a `.5ed` file that sets colors. 5ed ships these in `ship_files/themes/`: `theme-5ed`, `theme-fleury`, `theme-handmade-hero`, `theme-hjortshoej`, `theme-midnight`, `theme-stb`, `theme-stb-dark`, `theme-strange`, `theme-sunlight`, `theme-twilight` and `theme-wombat`.

## Choosing a theme

- At startup, `default_theme_name` in [config](config.md) names the theme. It is the file name without `.5ed`, so `"wombat"` and `"theme-wombat"` both load `theme-wombat.5ed`.
- While 5ed runs, `theme_lister` shows the loaded themes. Pick one to switch to it.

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

To try a theme file without restarting, open it in 5ed and run `load_theme_current_buffer`. It adds the theme to the list and switches to it. If the file has errors, they are printed to `*messages*` and nothing changes. `load_themes_hot_directory` loads all themes of the current directory. `clear_all_themes` empties the list.

## Style

A theme can also set the size of things. Each entry is a whole number (pixels, unless the table says otherwise), written like a color name: `style_panel_border = 3;`. A theme that does not set one gets the value in the table, which is how 5ed looks without a theme. A number outside the range is changed to the nearest end of the range.

| Name | What it is | Default | Range |
| --- | --- | --- | --- |
| `style_panel_border` | The border around each panel | 3 | 0 to 16 |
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
| `uniform float time` | Seconds of drawing since 5ed started (it counts the frames that were drawn: with `style_shader_fps` at 0 it stands still while nothing changes) |
| `in vec2 uv` | The place in the frame: 0,0 is the bottom left and 1,1 is the top right |
| `out vec4 out_color` | The color to draw there |

A shader sees nothing else: it cannot read files or the state of the editor. The inputs of a `ui.frag` are the ones in `shaders/ui.frag`; it can also declare `uniform float time`.

5ed draws a frame only when something changes, so an idle editor costs no CPU. A theme with a moving shader sets `style_shader_fps` (20 to 30 is enough for most effects): while the theme has a shader, 5ed draws that many frames a second, and none with the property at 0. The cursor move and the fades ask for frames only while they run.

The shaders are read when the theme is loaded, and again each time the theme file or one of the two shader files is saved, so you can write a shader and watch the result. A shader file that is new (or in a new folder) is seen the same way. A file that is removed is noticed with the next save of the theme file. A shader that does not compile is dropped and the plain look is used; `*messages*` gets the file name and the message of the driver. Without a `post.frag` nothing is drawn into a texture, so a theme with no shaders costs nothing.

## Version

A theme can start with `version(1);`. A theme with no version line is version 1. A theme with a higher number than this 5ed reads is not loaded: `*messages*` says which version the theme is and which this 5ed reads.

## Mistakes in a theme

A name that is not a color of this 5ed, and a value that is not a color or a list of colors, are skipped. Each one gets a line in `*messages*` with the file, the line and the name, for example `theme.5ed:12:1: warning: the name 'defcolor_nothing', skipped`. The rest of the theme still loads.

## Reload while 5ed runs

5ed watches the folder of the theme that is in use. When you save the theme file, 5ed reads it again and the colors change at once, with no command. If the new file has an error, nothing changes and the errors go to `*messages*`; fix the file and save again. A theme that was loaded from a file by `load_theme_current_buffer` or from a `themes/` folder reloads the same way.
