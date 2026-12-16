# Playfully functional — implementation plan (5ed UI rework)

Written against `master` `567080d` (2026-12-15). Approved mockups (committed with this plan):
`docs/design/playful-rework/index.html` — five 1280×800 screens plus the component strip. This plan turns
that direction into code, step by step, the same way `docs/design/command-deck/PLAN.md` turned the
Command Deck canvases into the shipped chrome.

## 1. Goal and scope

Rework the **Command Deck workspace chrome** into the *playfully functional* look from the mockups:

- the existing `ChromeStyle::Framed` path (`style_workspace_chrome = 2`) is evolved **in place** —
  rounded panes with an iridescent rim on the active pane, pill tags, mood pills with tiny dashed-ring faces
  in the title/status strips, pill keycaps in the bottom hint bar, the foldable lister card with its dotted
  buffer map, glass Git boxes and the pastel diff scheme, the build verdict pill, and a **persistent pixel
  equalizer across the bottom bar** (a theme `post.frag` effect);
- the shipped default theme `theme-command-deck` gets the rework palette (it is still the default;
  the name does not change).

**Behaviour freeze.** Keys, commands, hints wording, lister/search behaviour, panel layout semantics and
git/build logic do not change. This is drawing, geometry, palette and one shader. All other themes
(`theme-navy` with `style_workspace_chrome = 1`, the plain class with `0`, and the rest) keep their look —
every new branch sits behind `ChromeStyle::Framed` (`chrome_style().is_framed()`).

**Out of scope for this pass** (explicit, so executors do not add behaviour):

- the mockups' agent-pane round `+`/mic/× buttons and transcript copy are illustrative — do not add
  controls that have no command behind them. Agent-pane state pills and the static wave snapshot are in scope.
- `style_workspace_chrome = 3` is **not** introduced: the rework replaces what `= 2` draws.

**Follow-ups shipped after this pass** (plan updated at the merge):

- **Lister click-to-fold** — implemented on the framed lister: clicking the fold flap toggles the card
  between the unfolded card and the 46 px folded band (`folded · click to unfold`,
  `Click the card to unfold it`); the fold resets when the lister closes or another one opens. No new
  mouse mode: the pointer handler only adds the flap hit test, sharing the card geometry with drawing.
- **UI face** — the follow-up sans shipped: `Inter-SemiBold.ttf` (OFL, Inter 4.1) is the interface face
  (`ui_font_name`, `ui_font_size = 12`); Barlow Condensed remains in `fonts/` as a condensed alternative.
- **Git panel chrome** — the git overlay is a rounded card inset on the ground with the focused-pane rim
  and a pill header (filled mint GIT pill, path, red in-progress pill); the boxes, diff card and hint
  keys stay as in Step 4.

## 2. Design contract (from the mockups — values are exact)

Tokens (mockup `:root`):

| Token | Value | Role |
| --- | --- | --- |
| ground | `#0a0b0d` | window background (letters, gaps) |
| panel | `#121419` | pane / box surface |
| card | `#1b1e24` | raised card, hover |
| input | `#0d0f12` | query/input wells |
| hairline | `rgba(255,255,255,.075)` | 1 px separators |
| line-strong | `rgba(255,255,255,.15)` | pill/card borders |
| ink | `#eaeef3` | primary text |
| ink-2 | `#a2a8b3` | secondary text, hint labels |
| muted | `#666c77` | micro text, comments, context |
| mint | `#7ff2c4` | primary/positive (mode pill, saved, added, active row, selection) |
| butter | `#ffd772` | accent (keyword, string, active file marker) |
| peach | `#ff9e7c` | numbers, diff header lines |
| lavender | `#c8a5ff` | keywords, Listening state |
| sky | `#7fc8ff` | branch, hunk lines, types |
| pink | `#ff87c2` | preprocessor, Thinking accent |
| red | `#ff7d73` | errors, Failed state, deletions |

Geometry: pane radius 18, box radius 16, card radius 20, row radius 12, query-well radius 14,
pills/keycaps radius = height/2 (999). Pane gap 10 px on the ground. Window padding 10 px.
Title strip 46 px; file bar 38 px; status strip 32 px; **bottom hint bar 62 px** with the equalizer band
in its bottom ~20 px (hint text sits in the top 42 px so the wave never crosses it).

Motion rules: the bottom-bar equalizer is the only continuous animation (theme shader, `style_shader_fps`
24 — it pauses with focus loss / `animation_idle_timeout` like Navy's shader). Everything else is static
drawing (dashed-ring faces don't spin in v1; the mockup's CSS spin is illustrative). The lister "unfold"
has no animation in v1.

## 3. Approach

- **Palette**: keep every existing `defcolor_*` key; set the rework values in
  `ship_files/themes/theme-command-deck.5ed`. Add palette fields in `crates/fiveed-ui/src/palette.rs`
  only where the role has no existing field (e.g. a `panel` surface distinct from `back` ground, a `card`
  raised surface, an `ink2` secondary ink) — resolve them from new `defcolor_*` keys with defaults, and
  list any new colour names in the `docs/themes.md` colour table (the docs check validates backticked
  names against `theme-5ed.5ed` + config keys — add the new names to `theme-5ed.5ed` too or keep the docs
  mention out of backticks; run `scripts/check-docs.sh`).
- **Rounded rects**: the renderer only fills rectangles. Add one small helper in
  `crates/fiveed-ui/src/chrome.rs` (`round_rect(r, rect, radius, color)`) that rasterises the corner
  steps with 3–4 small rects per corner (same spirit as the frozen baseline's pixel `deck_symbol`) and
  use it for pills, cards, rows and the iridescent rim. No renderer change needed.
- **Mood pills and faces**: `crates/fiveed-ui/src/faces.rs` (new) holds tiny bitmap glyphs
  (dashed ring + eyes/mouth) for `Saved`, `Listening`, `Thinking`, `Failed`, `Idle`, drawn with rect runs
  at 14 px (small pill) and 18 px (normal pill). `chrome.rs` gets `mood_pill(r, x, y, label, kind, small)`
  returning its width, with the tinted fill + tinted border from the mockup CSS (mint/lavender/butter/
  red/plain).
- **Persistent equalizer**: extend `ship_files/themes/theme-command-deck/post.frag` (currently only the
  glow pass) with the bottom-bar dithered equalizer, driven by the existing `uniform float time`,
  `uniform vec2 size`, `in vec2 uv`. Columns are 3 px cells (scaled by `size.y / 800.0`), a hill envelope
  across x with a slow sine wave, colours interpolated mint → sky → lavender → pink, mask fades at the
  left/right edges; the wave only lights pixels where the underlying frame is dark (`base` luminance
  below ~0.22) so hint text and pills stay crisp. Set `style_shader_fps = 24;` in
  `theme-command-deck.5ed` (the docs in `docs/themes.md` explain `style_shader_fps` / idle behaviour).
  No engine shader changes.
- **Labels stay as the code already produces them** (hints come from `hints.rs` bindings; counts from
  `build_errors()` / menu counts). New strings used by the mockups: mood pill words `Saved`, `Listening`,
  `Thinking`, `Failed`, `Idle`; the lister flap captions `unfolded · escape to fold` and
  `Click the card to fold it`; footer micro `theme · playfully functional`.

## 4. Steps

Each step ends with the full gate run (§6) and its render revisits (§6). Anchors are at `567080d`.

### Step 1 — Foundation: theme palette, palette fields, metrics, primitives, shader

Files (sole owner in this step): `ship_files/themes/theme-command-deck.5ed`,
`ship_files/themes/theme-command-deck/post.frag`, `crates/fiveed-ui/src/palette.rs`,
`crates/fiveed-ui/src/metrics.rs`, `crates/fiveed-ui/src/chrome.rs`,
`crates/fiveed-ui/src/faces.rs` (new), `ship_files/themes/theme-5ed.5ed` (only if new colour keys are added),
`docs/themes.md` (colour-name table rows only, per §3), plus palette tests.

1. Set the `theme-command-deck.5ed` colours to the §2 tokens (map onto the existing keys: `defcolor_back`
   ground, `defcolor_bar` panel surface, `defcolor_margin`/`margin_hover` hairlines, `defcolor_margin_active`
   + `defcolor_base` butter, `defcolor_pop1` mint, `defcolor_pop2` peach, `defcolor_text_default` ink,
   `defcolor_comment` muted, `defcolor_comment_pop` {mint, red}, `defcolor_keyword` lavender,
   `defcolor_str_constant` butter, `defcolor_int_constant`/`float` peach, `defcolor_preproc` sky,
   `defcolor_special_character` red, `defcolor_ghost_character` ink-2, list items/active rows per mockup,
   `defcolor_text_cycle` = {butter, mint, sky, peach}). Add fields in `palette.rs` for roles without a
   home (`panel` distinct from `back`, `card`, `ink2`) and resolve them from new theme keys with defaults
   that keep old themes unchanged. Set `style_shader_fps = 24;`.
2. `metrics.rs`: add the rework geometry constants (`PANE_GAP = 10`, `PANE_RADIUS = 18`, `TITLE_H = 46`,
   `FILEBAR_H = 38`, `STATUS_H = 32`, `HINT_BAR_H = 62`, `HINT_WAVE_H = 20`, row/box radii) — adjust the
   existing constants in place only where the mockup changes them (e.g. `FOOTER_H` 40 → 62); keep layout
   arithmetic consistent (`layout.rs` uses `TITLE_STRIP_H`, `FOOTER_H`, pane inset).
3. `chrome.rs`: `round_rect`, a `pill` tag variant (filled + outline, radius = h/2), pill `keycap_box`,
   `mood_pill` + `faces.rs` bitmaps (Saved, Listening, Thinking, Failed, Idle).
4. Add the equalizer to `post.frag` (keep the existing glow summation; add the band pass afterwards) and
   confirm `style_shader_fps` is honoured.

Acceptance: `cargo test --workspace --locked` green (update any palette/default-value assertions in
`crates/fiveed-ui/src/tests/` and `fiveed-config`), `scripts/check-docs.sh` green; render the editor
state to confirm the palette swap and wave band appear (colours alone will not match the final look until
Step 2 lands).

### Step 2 — Window frame, panes, bars, bottom hint bar, agent pane

Files (sole owner): `crates/fiveed-ui/src/draw.rs`, `draw/bars.rs`, `draw/panes.rs`, `deck.rs`,
`layout.rs`, `hints.rs`, `agents.rs` (state accessor only if needed), `tests/` for these.

1. **Frame/pane geometry** (`draw.rs`, `layout.rs`): on the deck path draw the ground, lay panes out with
   a 10 px gap and 10 px inset; draw each pane as a rounded card (`PANE_RADIUS = 18`) on `panel`; the
   active pane gets the 1 px **iridescent rim** (mint → sky → lavender → pink gradient border along its
   rounded outline — draw 4 edge runs with colour interpolation, or per-segment colours).
2. **Title strip** (`deck.rs::draw_title_strip`, `bars.rs::draw_title`): 46 px; filled-mint pill `5ED`,
   outlined pill project name, micro `~/path · branch · N panels · N files` (keep existing structure),
   three round window buttons at right (outline circles; close tinted red).
3. **File bar** (`deck.rs::draw_file_bar`, called from `draw/panes.rs`): file-name pill (filled tint on the
   active pane, outline otherwise), **dotted breadcrumb trail** (dot – dotted connector – dot – path text),
   right micro `C++ · LF` unchanged.
4. **Status strip** (`deck.rs::draw_status_bar`): 32 px; left: mode mood pill (`5ED` with the Saved face,
   small pill, mint) and branch pill (sky dot + `main`, e.g. `main ↑1`); right: `Saved` mint pill, red
   `N errors` pill, `Ln N · Col N · N lines` text. Keep the existing error/line/position logic
   (`right_text`, `plural`).
5. **Bottom hint bar** (`draw/bars.rs::draw_footer`, `hints.rs::draw_key_hints`): `FOOTER_H = 62`;
   hint keycaps as pill `kbd` boxes with labels; text in the top 42 px; leave the bottom 20 px free for the
   shader wave. Keep the current hint retrieval, note and left/right layout (`key_hints()`).
6. **Agent pane** (`draw/panes.rs`): agent-pane file bar shows the agent pill + a mood state pill
   (`Listening` lavender when the pane has input focus, `Thinking` butter while an agent follow/run is
   active, `Idle` plain otherwise — pick the existing flags in `agents.rs`/`Focus`); draw a static
   dithered equalizer snapshot (vertically small, gradient mint→pink, non-animated) along the bottom of the
   agent pane above its status strip.

Acceptance: renders of screens 01 and 03 match the mockups in structure and tokens (see §6);
`cargo test --workspace --locked` green, including `tests/hints.rs`, `tests/panes.rs`, `tests/listers.rs`.

### Step 3 — Command lister: fold card, dotted map, segmented pill, pill query bar

Files (sole owner): `crates/fiveed-ui/src/menus.rs`, `query.rs` (read-only for titles), `tests/listers.rs`,
`tests/hints.rs`.

1. `draw_deck_lister`: rounded card (radius 20) on `card`; **fold flap** band at the top (46 px, fine
   vertical weave stripes + dashed bottom line), left caption `unfolded · escape to fold`, right
   `<lister title lowercased> · 1 of 4`; keep the query bar, list, description box.
2. **Segmented pill** row (`Files · Commands · Buffers · Themes`) with the active family filled when the
   lister is one of those four (titles: FILES/COMMANDS/BUFFERS/THEMES; compare case-insensitively); for
   other listers (search/open/etc.) show the single title pill. Visual only, no key handling.
3. Query well: pill-shaped (`input` fill, mint 1 px border + faint outer glow), magnifier glyph, text in
   the code face, block caret, `N / M` count right.
4. Rows: radius 12; selected row mint tint (`alpha(mint, .10)`) with 1 px mint border; pin dot left
   (muted; mint + glow when selected); name in code face with matched runs in mint; description in muted;
   keycap right.
5. **Dotted buffer map**: right column of the card (210 px) with a rounded-14 `input` panel: a dot grid
   (22×34, 3 px dots, 5 px pitch; lit dots from a deterministic pattern of the buffer — e.g. derived from
   line lengths / a blob function, it is decorative), two route pins (mint and pink, with glow), and a
   small pinned label with the selected row's name. Draw the caption `Click the card to fold it` centred
   under the card.

Acceptance: screen 02 render matches the mockup; `tests/listers.rs` and `tests/hints.rs` green.

### Step 4 — Git panel: glass boxes, pastel diff

Files (sole owner): `crates/fiveed-ui/src/git/draw.rs`, `git/menu.rs` (only if a label needs it),
`tests/` for git hints.

1. Boxes: rounded-16 `panel` cards, 8 px gap; header is a pill: active box filled mint `2 · Files`,
   others outline, count micro right (`2 of 2`); rows radius 9 when selected (mint tint + border);
   status letters keep meaning (staged mint, unstaged butter/red as today).
2. Diff header card: pill `Diff · unstaged · slug.cpp`, right `+N` mint / `−N` red pills.
3. **Diff colour scheme** (matches mockup + closes audit round-2 finding 3): header lines
   (`diff `, `index `, `---`, `+++`, `new file`, `deleted file`, `similarity`, `rename`) → pastel header
   colour (peach `pop2`/preproc-equivalent, per mockup: `--peach`), `@@` hunk lines → sky (`preproc`),
   `+` rows → mint on a faint mint band (`alpha(mint, .08)` rect behind the row), `-` rows → red on a
   faint red band, context lines starting with a space → muted/`comment` (dim). No text-shadow; glow comes
   from the theme shader.
4. Keep `GitHints`/`draw_key_hints` integration unchanged.

Acceptance: screen 04 render matches; `cargo test` green for `fiveed-git` and UI git tests.

### Step 5 — Build panel: verdict pill, counts, flags

Files (sole owner): `crates/fiveed-ui/src/draw/build_panel.rs`, `build.rs` (accessor additions only),
`tests/`.

1. Verdict row (44 px) at the top of the build panel: mood pill `Failed` (red, sad face) / `Passed`
   (mint, saved face) / `Running` (butter, thinking face), counts text
   `N errors · M warnings · exit N` (add a `build_warnings()`/`build_counts()` accessor next to
   `build_errors()` if needed — count from the same diagnostics/hit list), right-aligned pill keycap
   `<key> builds again` from the `build_in_build_panel` binding, 2 px bottom border in the verdict colour.
2. Output lines: `!` flags as tiny filled circles (red for errors, butter for warnings) before the
   location; error text red-bold on its keyword, warning butter-bold, jump line highlighted mint tint
   (existing selection behaviour). Keep the existing text and behaviour.
3. Both panes' status strips already gain the red `N errors` pill in Step 2 — no change needed here.

Acceptance: screen 05 render matches; `tests` green; build panel code stays under 1k lines.

### Step 6 — Docs, tests, final QA

Files: `docs/themes.md` (the `theme-command-deck` paragraph: new look description, `style_shader_fps`,
the diff colour scheme, the branch in the status strip, the verdict line), `docs/design/README.md` only if
a pointer is needed, tests touched for any default assertions.

- Update `docs/themes.md` prose for the reworked theme (it currently says "2px frames", "amber
  underline" etc. — rewrite for the pill/rounded look; mention the glow shader now also draws the
  equalizer and sets `style_shader_fps`, and document new colour names if added).
- Run the whole gate set on the merged tree (§6); re-render all five states; iterate the first
  differences (type sizes, spacing, colours) until the renders match the mockups in structure and tokens.
- A final read-only `thermo-nuclear-code-quality-review` pass over the diff, then its merger flow.

## 5. Execution and parallelisation (user's standing rule)

- Wave 1 = Step 1 (one subagent, own git worktree `5ed-wt-pf1` / branch `fix/pf1-foundation`).
- Wave 2 = Steps 2, 3, 4, 5 in **parallel subagents**, each in its own worktree/branch
  (`fix/pf2-chrome`, `fix/pf3-lister`, `fix/pf4-git`, `fix/pf5-build`), cut from master after Wave 1 is
  merged. Step file sets are disjoint by design: Step 2 owns `draw.rs`/`draw/*`/`deck.rs`/`layout.rs`/
  `hints.rs`/`agents.rs`; Step 3 owns `menus.rs`/`query.rs`; Step 4 owns `git/*`; Step 5 owns
  `build.rs`/`draw/build_panel.rs`. **Do not touch files outside your step's list** (if a gate forces a
  one-line deviation, record it).
- After Wave 2, one **final merger subagent** merges all four branches into master, resolves conflicts
  (expected: none — verify), runs the combined gates (§6), commits doc/test updates (Step 6), pushes,
  watches CI.
- Every executor: work only in its worktree; never touch the main tree; never push. Before cargo on the
  local machine no env is needed (cargo on PATH via `~/.cargo/bin`, system pkg-config has all deps);
  cold worktree target dirs make builds slow — use long waits. Commit on your branch when green and
  report files changed, validation result, render evidence, deviations.

## 6. Gates (every step)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
bash scripts/check-docs.sh "$PWD"
bash scripts/test-check-docs.sh "$PWD"
```

Render check on the local machine: `bash docs/design/playful-rework/shots.sh <out-dir>` renders the five
focused states (editor, lister, search, themes, git, build, agent) with headless Sway + grim + `wl_keys`
against `target/release/5ed-rs`. Read each PNG with vision and compare with the matching screen in
`docs/design/playful-rework/index.html` (zoom crops for chrome text): quote what the render shows before
claiming a step done. The renderer is pixel-drawn — rounded rects, faces and pills must be crisp.

## 7. Done

All six steps merged to master; gates + docs checks + renders green; CI (Rust + Packages) green;
`docs/themes.md` describes the shipped look; the five states match the approved mockups in structure and
tokens (type sizes, spacing, colours); behaviour unchanged (same hints, commands, tests). The follow-ups
listed in §1 — the Inter UI face, the framed lister click-to-fold toggle and the git panel
card/rim/pill header — are merged on top of the six steps.
