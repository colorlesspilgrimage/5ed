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

## Version

A theme can start with `version(1);`. A theme with no version line is version 1. A theme with a higher number than this 5ed reads is not loaded: `*messages*` says which version the theme is and which this 5ed reads.

## Mistakes in a theme

A name that is not a color of this 5ed, and a value that is not a color or a list of colors, are skipped. Each one gets a line in `*messages*` with the file, the line and the name, for example `theme.5ed:12:1: warning: the name 'defcolor_nothing', skipped`. The rest of the theme still loads.

## Reload while 5ed runs

5ed watches the folder of the theme that is in use. When you save the theme file, 5ed reads it again and the colors change at once, with no command. If the new file has an error, nothing changes and the errors go to `*messages*`; fix the file and save again. A theme that was loaded from a file by `load_theme_current_buffer` or from a `themes/` folder reloads the same way.
