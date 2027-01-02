# Special buffers and jumps

Some buffers are not files. 5ed makes them to show output, and their names start and end with `*`. They have no file on disk and are not saved. This page lists them, then shows how a line of output becomes a **jump** to a file, with an example you can follow.

## The special buffers

| Buffer | What it holds | Made by |
| --- | --- | --- |
| `*scratch*` | Text you type and keep only while 5ed runs. It opens in the left panel when you start 5ed without a file. | 5ed at start |
| `*messages*` | The log of the editor: what the config and project loaders did, errors in config, bindings, theme and project files (with line and column), and notes such as "Modified externally, and it has unsaved changes". It is read-only. It opens in the right panel when you start 5ed with fewer than two files. | 5ed at start |
| `*compilation*` | The output of a build. | a [project](projects.md) command (`Space p p`) whose `.out` is `"*compilation*"`, `build_in_build_panel` from the command lister |
| `*search*` | The results of a search over all open buffers: one line per match, with the file and line. | `list_all_locations` (`Space s l`) and the other `list_all_...` commands |
| `*decls*` | The lines that look like function definitions or declarations, from one buffer or from all buffers. | `list_all_functions_current_buffer` and `list_all_functions_all_buffers` |
| `*dump*` | The output of a project command that has an empty `.out`. | a [project](projects.md) command |
| any name you give | The output of a shell command. | `execute_any_cli` (`Space r r`) asks for the name |
| `*log*`, `*keyboard*` | Internal. `*keyboard*` holds the keys of the macro that is recording. | 5ed |

A special buffer behaves like a file in most ways: you can move in it, search it and copy from it. Long lines in `*compilation*` and the other output buffers wrap when `enable_output_wrapping` is true (see [Configuration](config.md)).

## What a jump is

A **jump** is a line of a buffer that names a place in a file. 5ed finds jumps in these forms:

| Form | Example | Who prints it |
| --- | --- | --- |
| `file:line:column: text` | `src/main.c:12:5: error: expected ';'` | GCC, Clang and most Unix tools |
| `file:line: text` | `src/main.c:12: warning: unused variable` | `make`, `grep -n`, the `*search*` list |
| `file(line): text` or `file(line,column): text` | `main.c(12): error C2065` | Microsoft tools |
| `--> file:line:column` | `--> src/main.rs:4:9` | `rustc` |

A line that is indented, or whose text starts with `note`, is a **sub jump**: it is a detail of the jump above it, such as the "note: declared here" line after an error. `goto_next_jump` and `goto_prev_jump` skip sub jumps; `goto_next_jump_no_skips` and `goto_prev_jump_no_skips` stop at them. They have no default key. Run them from the command lister.

### The jump list

The commands that print jumps make their buffer the **jump list**: a build, `execute_any_cli` and its repeat, a project command with an `.out` buffer, and the function lists. The jump commands then act on that buffer, in whatever panel it is shown:

| Key | Command | What it does |
| --- | --- | --- |
| `Space n j` | `goto_next_jump` | Goes to the place of the next jump. |
| `Space n k` | `goto_prev_jump` | Goes to the place of the previous jump. |
| `Space n h` | `goto_first_jump` | Goes to the first jump. |
| `Space s j` | `view_jump_list_with_lister` | Shows the jumps of the buffer in a lister. Type to filter, `Return` goes there. |
| `q`, `Escape` | in the build panel | Closes the build panel and returns to the editor. |
| `Return` | `if_read_only_goto_position` | In a read-only buffer, goes to the jump under the cursor in the other panel. In a file it types a new line as usual. |
| `Shift+Return` | `if_read_only_goto_position_same_panel` | The same, in this panel. The list is replaced by the file. |
| `Space n p` | `jump_to_last_point` | Goes back to where you were before the jump. Repeat to go further back. |

Jumps are **sticky**: when you edit a file, 5ed moves the lines of the jumps that name it, so a jump to line 12 still reaches the same text after you insert lines above it. With `use_error_highlight` (and `use_jump_highlight` for lists such as `*search*`), the lines in the files that the jumps name are highlighted.

## Worked example: build and jump

This example builds a C program with an error and fixes it with the jump keys. It needs `gcc`.

Make a directory with a source file and a build script:

    mkdir demo && cd demo
    printf '#include <stdio.h>\n\nint main(void){\n    printf("%%d\\n", oops);\n    return 0;\n}\n' > hello.c
    printf '#!/bin/sh\ncd "$(dirname "$0")" && gcc -Wall -o hello hello.c 2>&1\n' > build.sh
    chmod +x build.sh
    5ed hello.c

1. Run the build: `Space p p` lists the commands of the loaded project and picking one runs it; without a project, run `build_in_build_panel` from the command lister (`Space x`). 5ed saves changed buffers (`automatically_save_changes_on_build`), looks for `build.sh` or `Makefile` in the directory of `hello.c` and then in each parent directory (and then in the hot directory), and runs the first one it finds. `build.sh` wins over `Makefile` in the same search. A panel opens at the bottom with `*compilation*`. The line `Building with: .../demo/build.sh` is in `*messages*`. If it finds neither file, the panel says `could not find build.sh`.
2. The output holds a line such as `hello.c:4:20: error: 'oops' undeclared (first use in this function)`. It is a jump. With `use_error_highlight`, line 4 of `hello.c` is highlighted too.
3. Press `Space n h`. The panel above the build panel shows `hello.c` with the cursor on line 4.
4. Replace `oops` by `42`, and press `Space f s` to save.
5. Run the build again. The output has no error line, so the build passed. Press `q` in the build panel to close it.

A larger build prints several errors. `Space n j` goes to the next one, and `Space n k` back. After a jump you can press `Space n p` to return to the place you left.

To run another program in the same way, press `Space r r`, give a buffer name such as `*grep*` and a command such as `grep -n TODO src/*.c`. The lines it prints become jumps, and `Space r R` runs it again. A project can list such commands in its project file and they appear under `Space p p`; see [Projects](projects.md).
