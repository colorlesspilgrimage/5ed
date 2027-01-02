# Notepad-like mode

5ed has two editing modes. The default, `5ed`, works with a cursor and a mark: `Space e m` sets the mark (or `v` starts a visual selection), and the text between mark and cursor is the range that `copy`, `cut` and `delete_range` use. See [Using 5ed](using.md#cursor-and-mark).

The other mode, **notepad-like**, works like the editors of most desktops. There is one thin cursor, a range is a highlighted selection, and typing replaces the selection. The key bindings are the same in both modes. No keys change, only what the cursor and the mark do.

## Turn it on

Set the mode in `config.5ed` (see [Configuration](config.md)):

    mode = "notepad-like";

`"5ed"` is the default. A value that is neither is reported in `*messages*` as `Unknown mode.`, and the mode stays `5ed`.

To change it while 5ed runs, use the command lister (`Space x`) and run `set_mode_to_notepad_like` or `set_mode_to_original`. A change this way lasts until 5ed ends; `config.5ed` decides the mode at the next start.

## What changes

- **The mark follows the cursor.** After each command the mark moves to the cursor, so there is no selection. A command that moves the cursor keeps the mark where it was when you hold `Shift`. That makes a selection. `Shift+Right`, `Shift+Left`, `Shift+Down`, `Shift+Up`, `Shift+Home`, `Shift+End` and the other move commands with `Shift` all select this way.
- **The mouse selects.** A left click puts the cursor and the mark at the pointer. Dragging with the left button moves only the cursor, so the text between is selected.
- **The selection is drawn as a block** in the highlight color, with the text in the at-highlight color, and the cursor is a thin vertical bar (the I-bar) in the cursor color. In `5ed` mode the cursor is a block and the mark is an outlined box.
- **Typing and deleting replace the selection.** A typed character, `Return`, `Delete`, `Backspace` and paste (`Space p` in visual mode, or `paste`) first delete the selected text.
- **Copy and cut work on the selection** as before: `Space c` (`copy`) and `Space x` (`cut`) in visual mode, with no need to set the mark first.

Switching to notepad-like mode with `set_mode_to_notepad_like` puts the mark of each panel at its cursor, so there is no selection left over.

## Example

With `mode = "notepad-like";`, open a file that holds `hello`. Press `Shift+Right` twice. `he` is highlighted. Type `X`. The text is now `Xllo`: the typed letter replaced the selection.

## Limits

- Commands that act on "the range from the cursor to the mark" (for example `to_uppercase` and `to_lowercase`) use the selection. Without one the range is empty.
- `Space e m` (`set_mark`) puts the mark at the cursor, which is where it already is, so it has no effect in this mode.
- The theme colors that matter are the highlight, at-highlight and cursor colors.
