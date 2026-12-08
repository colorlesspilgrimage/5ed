# The code index and jump to definition

5ed keeps an **index** of the definitions in your code buffers. It lets you jump from a name to its definition and list the definitions of all open buffers. It reads the text with 5ed's own lexer; there is no compiler, language server or tags file, and nothing is stored on disk.

## What is indexed

- **Which buffers.** A buffer is a code buffer when it has a file name whose extension is `.cpp`, `.h`, `.c`, `.hpp` or `.cc` and the extension is in `treat_as_code` in [config.5ed](config.md). Other extensions in `treat_as_code` (the shipped value lists more, such as `.rs` and `.java`) do not get the lexer, so they are not indexed and have no code colors or code keys. They count only for `open_all_code` and `close_all_code`.
- **Only open buffers.** A definition in a file that is not open is not in the index. `open_all_code` (opens every code file of the hot directory) and `open_all_code_recursive` (also its subdirectories) are the quick way to fill it.
- **What is found.** The index records the names of types (`struct`, `union`, `enum` and `typedef`), functions (a name followed by `(` ... `)` and a body) and macros (`#define`). It reads the shape of the code, so a function declared but not defined, or code the lexer cannot follow, can be missing or wrong.
- **When it updates.** After you change a code buffer, 5ed rebuilds the index of that buffer on the next frame. A buffer that has just opened is indexed when its lexing is done.

## Jump to a definition

| Key | Command | What it does |
| --- | --- | --- |
| `Control+W` | `jump_to_definition_at_cursor` | Takes the identifier under the cursor and jumps to the first definition with that name. |
| none | `jump_to_definition` | Lists every definition of all open buffers in a lister, with its kind (`type`, `function` or `macro`). Type to filter, `Return` jumps. Run it from the command lister (`Alt+X`). |
| `Control+Shift+I` | `list_all_functions_current_buffer_lister` | Lists the functions of this buffer in a lister. |
| `Control+P` | `jump_to_last_point` | Goes back to where you jumped from. |

`jump_to_definition_at_cursor` looks through the open buffers in the order they were opened and takes the first match. With no match nothing happens and no message is shown. Before it jumps it saves your place, so `Control+P` brings you back, and repeating `Control+P` goes back through the earlier places.

If the name has several definitions (a function in two files, a type and a macro of the same name), use `jump_to_definition` and pick the one you want from the lister.

## Related commands that read the text instead

These do not use the index. They search the text of the buffers, so they find code the index missed, and they find declarations too:

- `list_all_functions_current_buffer` and `list_all_functions_all_buffers` print a jump list (`*decls*`) of the lines that look like function definitions or declarations. The `_lister` versions show them in a lister.
- `list_all_locations_of_type_definition` (`Alt+D`) and `list_all_locations_of_type_definition_of_identifier` (`Alt+Shift+T`) list the places that look like the definition of a type.
- `list_all_locations_of_identifier` (`Control+Shift+T`) lists every place the word under the cursor appears. See [special buffers and jumps](buffers-and-jumps.md) for how to use such a list.

## Example

Open `a.c` and `b.c` from one directory, or open one and run `open_all_code`. Put the cursor on a call to `parse` in `a.c` and press `Control+W`. The cursor goes to `parse` in `b.c`. Press `Control+P` to return to the call.
