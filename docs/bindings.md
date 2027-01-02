# Key bindings: `bindings.5ed`

5ed reads `bindings.5ed` at startup from the first place that has one (see [Getting started](getting-started.md#where-files-live)). The shipped file is `ship_files/bindings.5ed`; [Default keys](keys.md) shows it as tables. To change keys, copy it to your config directory and edit the copy. When the file is found and parses, it replaces all key bindings except a few that are always present (see below). When it is not found, `mapping` in [config](config.md) decides what happens.

## Format

The file has one list for each **map**. A map is a set of keys that is active in some views:

| Map | Active in |
| --- | --- |
| `keys_global` | Every view. |
| `keys_file` | A text view. It also has everything in `keys_global`. |
| `keys_code` | A buffer whose extension is in `treat_as_code`. It also has everything in `keys_file`. |
| `keys_agent` | An [agent pane](agents.md). Only these chords stay with 5ed; every other key goes to the program. |
| `keys_git` | The [git panel](git.md). Only these chords stay with 5ed; the panel reads the other keys itself. |
| `keys_space` | The space leader in command mode: the next key after `Space`. |

Each entry of a list is `{ "command", "Key", "Modifier", ... }`: the name of a command, the name of a key, then any number of modifiers.

    keys_file = {
        { "save",       "S", "Control" },
        { "undo",       "Z", "Control" },
        { "page_down",  "PageDown" },
    };

When two entries of one map have the same key and modifiers, the later one wins. A key bound in a map takes precedence over the same key in the maps it inherits from.

- Command names are the names in [Commands](commands.md). An unknown name prints `Invalid command` to `*messages*` and skips that entry.
- Key names are listed below. An unknown name prints `Invalid key` and skips that entry.
- Modifiers are `Control`, `Alt`, `Shift` and `Command`. Up to nine can be given.
- The names of the maps are fixed. A list with another name is read but no view uses it.

## Key names

- Letters `A` to `Z` and digits `0` to `9`.
- `Space`, `Tick`, `Minus`, `Equal`, `LeftBracket`, `RightBracket`, `Semicolon`, `Quote`, `Comma`, `Period`, `ForwardSlash`, `BackwardSlash`.
- `Tab`, `Escape`, `Pause`, `Backspace`, `Return`, `Delete`, `Insert`.
- `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`, `PageDown`.
- `CapsLock`, `NumLock`, `ScrollLock`, `Menu`.
- `F1` to `F24`.
- `NumPad0` to `NumPad9`, `NumPadStar`, `NumPadPlus`, `NumPadMinus`, `NumPadDot`, `NumPadSlash`.
- `Ex0` to `Ex29`: extra keys, such as media keys.

With `bind_by_physical_key = false` (the default), a key name is the letter your layout produces. With `true` it is the place on a US keyboard.

## Modes

The editor has two keyboard modes. It starts in **command** mode:

- In command mode printable keys do not type into the buffer. They go through the binding maps (`keys_file` or `keys_code`, then `keys_global`).
- `Return` in command mode enters **insert** mode. In insert mode printable keys (including `Space`) write into the buffer; bound chords such as the arrows, `Control+S` and `Alt+X` keep working.
- `Escape` in insert mode returns to command mode. `Escape` is handled in code and is not in `bindings.5ed`.
- In command mode, `Space` opens the **space leader**: the next key is looked up in `keys_space` instead of the normal map. `Escape`, an unbound key or a focus change cancels the pending leader without running anything. A hint overlay lists the shipped `keys_space` keys while it waits.

The mode is per application, not per pane. Prompts, listers, the git panel, the build panel and agent panes keep their own key handling and are not affected by the mode; leaving a prompt or lister for the editor keeps the current mode. The status bar shows a `5ED` pill with the mode beside it: `insert` on an amber pill in insert mode, `command` in quiet text in command mode. Insert mode also draws a bar cursor instead of a block, and the background ambience warms to amber.

A read-only buffer keeps `Return` on its `if_read_only_goto_position` binding instead of entering insert mode. (The Blood shell has no read-only editor pane yet; the build output lives in the build panel.)

## What is always bound

These do not come from `bindings.5ed` and cannot be removed there:

- Text input: in insert mode typing writes the character (in code buffers it also auto-indents).
- Modes and the space leader: `Return` enters insert mode in command mode, `Escape` returns to command mode, and `Space` in command mode starts the space leader.
- The mouse: a left click sets the cursor and mark, and dragging with the left button moves the cursor. The wheel scrolls. `Control` and the wheel change the font size.
- Startup, the exit request, and clipboard recording.

Keys inside a lister (`Return`, `Tab`, arrows, `Escape`) and in an incremental search are handled by those features and are not in the file.

## Example

Bind `Control+F5` to saving all changed buffers in every view. Add one line to the `keys_global` list:

    keys_global = {
        { "save_all_dirty_buffers", "F5", "Control" },
        // ... the rest of the shipped keys_global ...
    };

Because the file replaces the shipped bindings, always start from a copy of the shipped file and change it, instead of writing a short file.

To find the key of a command, search [Commands](commands.md), which lists the default keys of each command. To run a command without a key, use the command lister (`Alt+X`).
