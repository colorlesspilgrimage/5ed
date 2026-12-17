# Brief sent to Juice 1

Every run used `juice/juice-1` through OpenRouter's chat completions API with one user message: the
shared brief and key-facts block below, then the one-line screen brief. Nothing else (no reference
images, no parameters: the model exposes none).

## Shared brief

> Product: 5ed, a keyboard-driven code editor for Linux with split panels, a built-in git panel and
> agent panes. Design direction: a confident, modern, terminal-native professional developer tool —
> dark, precise, dense but calm, one clear accent colour, unmistakable keyboard affordances.
> Realistic content: real C++/Rust code, real paths, branch names like feature/git-hunk-staging.
> Desktop app at 1280x800, everything visible without scrolling, no line of code cut off at a pane
> edge. Return one complete self-contained HTML document.

## Key facts (sent with every run; drawn from `docs/keys.md`, `docs/git.md`, `docs/themes.md`)

- Command lister `Alt+X`; project commands `Alt+Shift+X`.
- Listers: `Ctrl+I` buffers, `Ctrl+O` files, `Ctrl+J` snippets; `theme_lister` is reached from the
  command lister and has no default chord.
- Files: `Ctrl+O` open/new, `Ctrl+N` new, `Ctrl+K` kill buffer, `Ctrl+S` save, `Ctrl+Shift+S` save all.
- `Ctrl+G` goto line; `Ctrl+W` go to definition; `Ctrl+F` search; `Ctrl+Q` replace; `Ctrl+;` comment;
  `Ctrl+Space` mark; `Ctrl+C` / `Ctrl+X` / `Ctrl+V` copy, cut, paste.
- Panels: `Ctrl+Comma` next panel, `Ctrl+Shift+Comma` previous, `Ctrl+1` other panel, `Ctrl+2` swap,
  `Alt+O` open in other panel.
- Build: `Alt+M` into the footer panel; `Alt+Period` focuses it; `Alt+Comma` closes it; `F1`–`F16` are
  project-defined fkey commands.
- Jumps: `Alt+N`, `Alt+Shift+N`, `Alt+Shift+M`, `Ctrl+P` jump to last point.
- Git panel (`Alt+G`): boxes `1` Status, `2` Files, `3` Branches, `4` Commits, `5` Stash; `j`/`k` move,
  `Tab`/`l` next box, `Shift+Tab`/`h` previous, `Enter` opens; in Files: space stage file, `a` stage
  all, `c` commit, `A` amend, `d` discard, `e` open in editor, `s` stash, `Enter` stage by hunk and
  line; `R` reread, `?` key list, `q` close; command log bottom right.
- Agent pane: `Alt+A` opens; `Ctrl+Shift+W` closes.
- `Alt+F4` exit.
- Real theme names: 5ed, command-deck, crt, fleury, handmade-hero, hjortshoej, midnight, navy, soft,
  stb, stb-dark, strange, sunlight, twilight, wombat. Real fonts: Adwaita Mono, Martian Mono
  Condensed, Inconsolata, Liberation Mono, Barlow Condensed.
- Show the wordmark `5ed`, never the literal words `Product: 5ed`; never write the word `4coder`.

## Screen briefs (final pass, `c` runs)

1. **Split editor** — two C++ files side by side; unmistakable active panel; real syntax highlighting;
   no line clipped; status-strip cursor matches the cursor; hint strip from the key facts.
2. **Git panel** — lazygit-shaped five numbered boxes plus diff and command log; two-letter git
   status codes, staged green, work-tree red, `??` untracked; real keys only.
3. **Agent pane** — source left, agent session right (tests failing, proposed fix); header names the
   agent; keys `Alt+A`, `Ctrl+Shift+W`, `Ctrl+Comma`, `Ctrl+O`, `Alt+X`.
4. **Build failure** — `*compilation*` panel with verdict line, error count, compiler output; source
   with gutter marks and cursor on the failing line; `Alt+M`, `Alt+N`, `Alt+Shift+N`, `Alt+Period`,
   `Alt+Comma`, `Ctrl+P`, `Alt+Shift+M`.
5. **Command lister** — `Alt+X` overlay; command ids as rows, chord badges, description row, fuzzy
   highlighting, footer `type to filter · Enter to run · Esc to close`.
6. **Theme picker** — `theme_lister` from the command lister; real theme names with palette
   swatches, active theme marked, preview of the selected theme's chrome; no code clipping.
7. **Start screen** — no project open; wordmark and promise, recent projects, primary actions with
   their real chords, recent commits table, bottom hint row; leave air.
8. **Notepad-like mode** — calm larger-type markdown buffer, I-bar cursor, block selection, badge
   reads `notepad-like`, one-line explainer on selection-based editing and the mode toggle.
