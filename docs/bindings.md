# Key bindings: `bindings.5ed`

5ed reads `bindings.5ed` at startup from the first place that has one (see [Getting started](getting-started.md#where-files-live)). The shipped file is `ship_files/bindings.5ed`; [Default keys](keys.md) shows it as tables. To change keys, copy it to your config directory and edit the copy. When the file is found and parses, it replaces all key bindings except a few that are always present (see below). When it is not found, `mapping` in [config](config.md) decides what happens.

## Format

The file has one list for each **map**. A map is a set of keys that is active in some views:

| Map | Active in |
| --- | --- |
| `keys_global` | Every view. The shipped file leaves it empty: the Space leader covers every command. |
| `keys_file` | A text view. It also has everything in `keys_global`. |
| `keys_code` | A buffer whose extension is in `treat_as_code`. It also has everything in `keys_file`. |
| `keys_agent` | An [agent pane](agents.md). The shipped file defines no `keys_agent` map: every key goes to the program. |
| `keys_git` | The [git panel](git.md). The shipped file defines no `keys_git` map: the panel reads its own keys. |
| `keys_space` | The first level of the Space leader: the key after `Space` in command mode. The shipped file binds only `x` (command lister) and `q` (quit) here. |
| `keys_space_f`, `keys_space_e`, `keys_space_s`, `keys_space_n`, `keys_space_v`, `keys_space_c`, `keys_space_g`, `keys_space_p`, `keys_space_a`, `keys_space_m`, `keys_space_r` | The second level of the Space leader: the key after `Space` and the group letter. |
| `keys_visual` | The Space leader in visual mode: the key after `Space` while a selection is active. |

A map whose name starts with `keys_` is loaded; you can add a map of your own, though no view uses it unless the code names it.

Each entry of a list is `{ "command", "Key", "Modifier", ... }`: the name of a command, the name of a key, then any number of modifiers.

    keys_space_f = {
        { "save",             "S" },
        { "interactive_open", "O" },
        { "interactive_open_or_new", "O", "Shift" },
    };

When two entries of one map have the same key and modifiers, the later one wins. A key bound in a map takes precedence over the same key in the maps it inherits from.

- Command names are the names in [Commands](commands.md). An unknown name prints `Invalid command` to `*messages*` and skips that entry.
- Key names are listed below. An unknown name prints `Invalid key` and skips that entry.
- Modifiers are `Control`, `Alt`, `Shift` and `Command`. Up to nine can be given. The shipped bindings use `Shift` only.
- A plain letter is bound as `{ "save", "S" }` and the shifted one as `{ "interactive_open_or_new", "O", "Shift" }`: the key name is always the uppercase letter, and `Shift` tells them apart.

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

The editor has three keyboard modes. It starts in **command** mode:

- In command mode printable keys do not type into the buffer. They go through the binding maps (`keys_file` or `keys_code`, then `keys_global`), and `v` enters visual mode.
- `Return` in command mode enters **insert** mode. In insert mode printable keys (including `Space`) write into the buffer; the arrows and `Tab` keep working.
- `Escape` in insert mode returns to command mode. `Escape` is handled in code and is not in `bindings.5ed`.
- In command mode, `Space` opens the **Space leader** at its first level: the next key is looked up in `keys_space`. The shipped `keys_space` has two direct commands, `x` and `q`; any other letter is a group letter. `Space` then a group letter keeps the leader open at its second level: the next key is looked up in `keys_space_<group>`. `Escape`, an unbound key, or leaving the editor cancels the leader at either level without running anything. A hint overlay lists the keys of the current level while it waits: the groups and the direct keys at the first level, the commands of the group at the second.
- `v` in command mode enters **visual** mode: the cursor becomes the mark and motions extend the selection. `v` again or `Escape` leaves it. In visual mode the arrows, `Home`, `End`, `PageUp`, `PageDown` and `Tab` work as in command mode, and `Space` opens the leader in `keys_visual`: `c` copies, `x` cuts, `p` pastes over the selection; each of them leaves visual mode.

The mode is per application, not per pane. Prompts, listers, the git panel, the build panel and agent panes keep their own key handling and are not affected by the mode; leaving a prompt or lister for the editor keeps the current mode. The status bar shows a `5ED` pill with the mode beside it: `insert` on an amber pill in insert mode, `visual` on the accent pill in visual mode, `command` in quiet text in command mode. Insert mode also draws a bar cursor instead of a block, and the background ambience warms to amber.

A read-only buffer keeps `Return` on its `if_read_only_goto_position` binding instead of entering insert mode. (The Blood shell has no read-only editor pane yet; the build output lives in the build panel.)

## What is always bound

These do not come from `bindings.5ed` and cannot be removed there:

- Text input: in insert mode typing writes the character (in code buffers it also auto-indents).
- Modes and the Space leader: `Return` enters insert mode in command mode, `Escape` returns to command mode, `Space` in command mode starts the leader, and `v` in command mode enters visual mode.
- The mouse: a left click sets the cursor and mark, and dragging with the left button moves the cursor. The wheel scrolls. `Control` and the wheel change the font size.
- Startup, the exit request, and clipboard recording.

Keys inside a lister (`Return`, `Tab`, arrows, `Escape`) and in an incremental search are handled by those features and are not in the file.

## Example

Bind `PageDown` to saving all changed buffers in the file map. Add one line to the `keys_file` list:

    keys_file = {
        { "save_all_dirty_buffers", "PageDown" },
        // ... the rest of the shipped keys_file ...
    };

Because the file replaces the shipped bindings, always start from a copy of the shipped file and change it, instead of writing a short file.

To find the key of a command, search [Commands](commands.md), which lists the default keys of each command. To run a command without a key, use the command lister (`Space x`).
