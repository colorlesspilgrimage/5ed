# Command deck: putting the new look into 5ed

Written against: `8e4f9ae` on `claude/brave-newton-2b7c2f`

The look is settled in two files: the taste canvas `taste/command-deck/index.html` (values, rules, elements) and the
mockups `design/command-deck/index.html` (five screens at 1280×800). This plan turns them into a shipped theme and
redrawn chrome. Each step below is one pull request that builds, passes `ctest`, and leaves 5ed usable.

## Decisions already made

- Ground `#010101`. Light is the ink: amber `#f68c09` for labels, frames and digits; green `#4ee894` for data and
  **all code text** (full green, not the softer ink); red `#e01a06` for errors; orange `#ea6109` for strings and
  values; dim green `#2c6a32` for comments; blue `#40a5ec` for types.
- Interface labels are Barlow Condensed capitals in 2px frames of their own colour, radius 4. Anything the user owns
  (file names, branches, commit messages, code) keeps its case.
- Panels butt together on 2px amber rules (60%); hairlines are 1px at 30–50% of their hue.
- Failed builds get a quiet verdict line, never the red slab: an outlined red `FAILED` tag with the counts over a thin
  red rule, and the error count in red text in the status bars.
- A key-hint row along the bottom of the window shows the keys of whatever has the focus and changes the moment the
  focus moves.
- Motion is cuts, not eases: no cursor glide, no easing. The fade-in of an agent's text in follow mode stays: it is
  how you see what the agent typed.

## Evidence

- Chrome today: `src/custom/5ed_draw.cpp` — `draw_file_bar` (356), `draw_workspace_status` (455), `draw_query_bar`
  (551), `draw_line_number_margin` (566), all drawn with the buffer's face.
- The workspace layout is already a theme switch: `workspace_chrome_enabled()` reads `style_workspace_chrome`
  (`5ed_draw.cpp:295`); `theme_style` is in `5ed_default_colors.cpp:143`.
- One face draws everything: `config.5ed` sets `default_font_name = "adwaita-mono.ttf"`; faces come from
  `try_create_new_face` (`5ed_font_helper.cpp:45`).
- Themes can carry `post.frag` and `ui.frag` (docs/themes.md, "Shaders"); Navy uses `ui.frag`, CRT uses `post.frag`.
- Listers: `src/custom/5ed_lister_base.cpp`, with a compact workspace layout already.
- Git panel: `src/custom/5ed_git_ui.cpp`; its footer hints are hard-coded strings at 1150–1197.
- Key lookup: `map_get_triggers_recursive` (used in `5ed_draw.cpp:528` and `5ed_lists.cpp:135`).
- Title bar: compositor-drawn where it has server decorations; on GNOME 5ed draws its own in
  `src/platform/linux/linux_5ed_wayland_csd.cpp` (software pixels, its own font path).

## Steps

### 1. The theme, colours only

- Add `ship_files/themes/theme-command-deck.5ed`: every `defcolor_*` from the values above, with
  `style_workspace_chrome = 1`, `style_panel_border = 2`, `style_list_roundness` and `style_cursor_roundness` near 0,
  `style_cursor_shape = 0` (block), `style_anim_cursor_ms = 0`, `style_frame_width = 1`.
- Token colours: keywords amber, types blue, strings and chars orange, numbers red, comments dim green,
  preprocessor amber, default text green.
- Verify: `theme_lister` → command deck; the editor and git panel use only the palette; `ctest` passes
  (`check-docs` wants the new theme listed in `docs/themes.md`).

### 2. The glow

- Add `ship_files/themes/theme-command-deck/post.frag`: a small bloom. Take the bright pixels of the frame, blur them
  (two passes or a 9-tap kernel at about 2px and 10px), and add them back at about 55%. That is the CSS
  `text-shadow: 0 0 2px, 0 0 10px` of the mockups. Keep `style_shader_fps = 0` so an idle editor draws nothing.
- No engine change: the shader hook already exists.
- Verify: lit text has a halo and black stays black; idle CPU stays at zero; compare with `docs/themes.md`'s note
  on the cost of `post.frag`.

### 3. Fonts: a face for the interface

- Ship `BarlowCondensed-{Medium,SemiBold,Bold}.ttf` and a static `MartianMono-Condensed.ttf` (an instance of the
  variable font at `wdth=75`, made with `fontTools.varLib.instancer`; both families are OFL 1.1 with no reserved font
  name). Add both to `ship_files/fonts/LICENSES.txt`.
- Add config keys `ui_font_name` and `ui_font_size` (document them in `docs/config.md`, or `check-docs` fails).
  Create the face at startup next to the default face and keep its `Face_ID` in one global.
- The chrome draw functions (`draw_file_bar`, `draw_workspace_status`, query bars, lister rows' labels, git box
  titles) take the interface face; code, terminal text and file names inside code views keep the code face.
- With the command deck theme, the code face is Martian Mono Condensed; other themes keep Adwaita Mono.
- Stop if: a face cannot be bold and regular from one file. Then ship one TTF per weight and pick by weight.

### 4. Framed labels and the panel bars

- One helper in `5ed_draw.cpp`, `draw_tag(app, face, rect_origin, text, color, filled)`: 2px outline at radius 4,
  text inset `.12em .3em`, filled variant with ground-coloured text. Everything below uses it.
- File bar: the file name as a tag (filled when the panel is active), then `C++ · LF · UTF-8` as a micro label, and a
  red `MOD` tag on the right when the buffer is dirty.
- Status bar: segments split by 1px hairlines: the mode (filled green), the branch, then `ROW 6 : COL 1 · 29 LINES`.
  Follow mode and agent dots become 8px squares in the agent's colour, dim when idle.
- Line numbers: dim amber, the current one bright; a 1px red hairline right of the margin.
- Verify against screens 1 and 3 of the mockups.

### 5. The key-hint row

- A new strip along the bottom of the window, one line high plus padding, drawn after the panels.
- What it shows comes from the focused thing: editor (5ed mode or notepad mode), lister, git panel, agent pane,
  build panel. Each context has a short list of commands; the key for each is looked up in the active command map
  with `map_get_triggers_recursive`, so rebinding a key changes the hint. A command with no key is left out.
- At most 8 hints on the left, help and close on the right. Keys are drawn as 1px framed keycaps.
- The git panel's footer (`5ed_git_ui.cpp` 1150–1197) moves into this row: split each `k: label` pair into a keycap
  and a label, and keep the git panel's own wording for its contexts.
- Add `show_key_hints = true;` to `config.5ed` (and `docs/config.md`).
- Verify: move the focus between an editor panel, the git panel, an agent pane and a lister; the row changes at
  once. Rebind `command_lister` in `bindings.5ed` and the editor's hint shows the new key.

### 6. The title strip

- On GNOME (client-side decorations), restyle `linux_5ed_wayland_csd.cpp`: ground background, a 2px amber rule
  underneath, the buttons as framed squares (close in red).
- The project tags (`5ED`, the project name, path and `DISK WATCH : LIVE`) need the interface face, which the
  software-drawn title bar does not have. See the open question below.

### 7. Listers

- Query field: a green 2px frame with a glow, code face inside, block caret.
- Rows: the command or file name in the code face with the matched part in bold amber, the description under it in
  dim green, the key as a keycap on the right; 1px red hairlines between rows; the chosen row filled green with
  ground-coloured text.
- Verify against screen 4.

### 8. Git panel

- Box frames: 1px amber at 30%, the focused box 2px amber; the box title as a tag sitting on the top border, counts
  (`2 OF 2`) as micro labels on the right of the border.
- Rows: 1px red hairlines, the selection filled green. Status letters keep their meaning: staged in green,
  unstaged in red.
- Diff: headers orange, hunk lines blue, added lines green on a faint green band, removed lines red, context dim
  green.
- Verify against screen 2.

### 9. Build panel

- When a build ends with a non-zero exit, the top of `*compilation*` gets the verdict line: an outlined red `FAILED`
  tag, `2 ERRORS · 1 WARNING`, and `F5 BUILDS AGAIN` on the right, over a 2px red rule. A passing build gets a green
  `PASSED` tag the same way.
- The jump you are on is filled green; lines with a jump get a red `!` before the line number in the code panel.
- Both panels' status bars show the error count in red text.
- Verify against screen 5.

### 10. Default and docs

- Make command deck the shipped default (`config.5ed`), keep Navy and the others in the theme list.
- New screenshots for `README.md` and `docs/screenshots/`; update `docs/themes.md`.

## Validation for every step

- `cmake --build build -j && cmake --build build --target build-tests && ctest --test-dir build` → all pass (as
  root, `app-quit` and `app-rename_file_query` fail because root can write read-only files; that is the container,
  not the change).
- `scripts/compare-screens.sh <old-build> <new-build> <out>` for the scenes a step touches, checked by eye against
  the mockups. It is slow under software rendering; a real machine is faster.
- Other themes look the same as before: the new drawing is behind the theme, never the default for every theme.

## Open questions

1. **Title bar on GNOME.** The software-drawn title bar has no interface face. Either teach it to draw with
   FreeType and Barlow (more code in the platform layer), or keep it minimal and put the project tags in an in-app
   strip under it (two bars on GNOME, one elsewhere). Recommendation: the in-app strip, everywhere, and hide the
   compositor title where 5ed can ask for no decorations.
2. **Default theme.** Step 10 replaces Navy as the default. Confirm before that step.
