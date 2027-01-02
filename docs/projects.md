# Projects: `project.5ed`

A project is a `project.5ed` file at the top of a source tree. It says which files belong to the project and which commands to run on them (build, run, test). 5ed itself has one: `project.5ed` in this repository.

## Loading a project

`load_project` (no default key; use the command lister, or set `automatically_load_project = true;` in [config](config.md)) searches for `project.5ed` in the current directory and then in each parent directory. The search stops at the first match, and 5ed does not use that file if another user owns the file or its folder, if a group other than your own or any other user can change it, or if it is a link that another user owns. A folder with the sticky bit, such as `/tmp`, is allowed when you own the file. The reason is printed to `*messages*`. It saves all changed buffers, opens the project's files, and sets the window title to `5ed project: <project_name>`. `Space f H` (`project_go_to_root_directory`) goes to the directory of the loaded project. Errors are printed to `*messages*`. A project file must start with `version(2);`; without it no project is loaded.

When you first run a command from a loaded project, 5ed asks whether to allow shell commands from that project file. Approval lasts until you reload the project, load another project, or exit 5ed.

## Format

    version(2);
    project_name = "5ed";

    patterns = {
     "*.c",
     "*.cpp",
     "*.h",
     "CMakeLists.txt",
    };
    blacklist_patterns = {
     ".*",
    };

    load_paths = {
     .linux = {
      { .path = ".", .recursive = true, .relative = true, },
     },
    };

    commands = {
     .build = {
      .linux = "cmake -S . -B build && cmake --build build -j",
      .out = "*compilation*",
      .footer_panel = true,
      .save_dirty_files = true,
      .cursor_at_end = false,
     },
     .run = {
      .linux = "build/5ed",
      .out = "*run*",
      .footer_panel = false,
      .save_dirty_files = false,
      .cursor_at_end = false,
     },
    };

    fkey_command = {
     .F1 = "build",
     .F2 = "run",
    };

### Files

- `patterns` lists which files `load_project` opens. A pattern is matched against the file name, and `*` stands for any text. A file that matches none is skipped.
- `blacklist_patterns` lists names to skip. A file or folder that matches one is not opened or entered. `".*"` skips everything that starts with a dot.
- `load_paths` lists the folders to search. `.linux` is the list for this system. Each entry has `.path`, `.recursive` (also search the subfolders) and `.relative` (the path is relative to the folder of `project.5ed`; otherwise it is absolute).

### Commands

Each entry of `commands` is a named shell command:

| Field | Meaning |
| --- | --- |
| `.linux` | The shell command line. It runs in the directory of the project. |
| `.out` | The name of the buffer that gets the output, for example `"*compilation*"`. Empty sends the output to `*dump*`. |
| `.footer_panel` | `true` shows the output in the panel at the bottom of the window. `false` shows it in a panel that already has that buffer, or the active panel. |
| `.save_dirty_files` | `true` saves all changed buffers before it runs. |
| `.cursor_at_end` | `true` keeps the cursor at the end of the output as it grows. |

`Space p p` (`project_command_lister`) lists the commands and runs the one you pick. If the output goes to `*compilation*`, the build panel opens with it on its own and its `file:line` lines become [jumps](using.md#the-build-panel-and-jumps). `q` or `Escape` in the panel returns to the editor.

### F-keys

`fkey_command` maps a function key to the name of a command: `.F1 = "build"`. The shipped bindings have no function keys: bind `project_fkey_command` to a key yourself in `bindings.5ed` and it runs the command that the key names. Digit keys `1` to `9` and `0` do the same when `project_fkey_command` is bound to them.

A project (or `config.5ed`) can set a command per user with `fkey_command_override`, which is chosen by `user_name`:

    fkey_command_override = {
     .alice = { .F1 = "test" },
    };

## Without a project

`build_in_build_panel` (no default key; run it from the command lister, `Space x`) looks for a `build.sh` or a `makefile` in the directory of the current buffer and its parents, and runs the first one it finds. It needs no project. The same ownership rule as for `project.5ed` applies.

## Rewriting a project file

`project_reprint` overwrites the loaded `project.5ed` with the project as 5ed read it, in the current format. It saves the way buffers are saved: the new file replaces the old one only once it is complete, and a link that you own is followed. It does not write a file that fails the ownership rule above. Comments and formatting of the old file are lost. `ctest` includes `project-file`, which parses this repository's `project.5ed`.
