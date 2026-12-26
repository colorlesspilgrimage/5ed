#!/bin/bash
# Render the documentation screenshots in docs/screenshots/ (1360x850) from the
# release binary, using headless Sway, grim and the repo's wl_keys helper.
#
# Usage: scripts/docs-screenshots.sh <out-dir>
#
# The scratch tree (a sample C++ project "prism" with a staged and unstaged
# working tree, a failing build, seeded recent projects and recent commits) is
# rebuilt on every run in a fixed work directory so even the paths shown in the
# shots are stable and the commit hashes do not change. The shots match from
# run to run apart from the animated equalizer band along the bottom edge and
# the relative ages in start-screen.png ("4d ago"), which follow the wall clock:
# the commit dates are fixed, so the ages grow as time passes.
#
# For before/after comparisons of a build against another, use
# scripts/compare-screens.sh instead (1280x800, nine states).
#
# Environment overrides: ROOT (repo root), EXE (binary), WL_KEYS (wl_keys path),
# FIVEED_DOCS_WORK (fixed scratch directory; an existing path is only reused
# when it is owned and carries this script's marker file).
set -euo pipefail
ROOT=${ROOT:-$(cd "$(dirname "$0")/.." && pwd)}
EXE=${EXE:-$ROOT/target/release/5ed-rs}
KEYS=${KEYS:-$ROOT/build/wl_keys}
OUT=${1:?out dir}

if [ ! -x "$EXE" ]; then
  echo "docs-screenshots: binary is not executable: $EXE (build it with cargo build --release)" >&2
  exit 2
fi
if [ ! -x "$KEYS" ]; then
  echo "docs-screenshots: building wl_keys"
  cmake -S "$ROOT" -B "$ROOT/build" >/dev/null
  cmake --build "$ROOT/build" --target wl_keys >/dev/null
fi
if [ ! -x "$KEYS" ]; then
  echo "docs-screenshots: wl_keys not found at $KEYS (set WL_KEYS=...)" >&2
  exit 2
fi
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
default_work=${TMPDIR:-/tmp}/5ed-docs-shots
raw_work=${FIVEED_DOCS_WORK:-$default_work}
while [ "$raw_work" != "/" ] && [ "${raw_work%/}" != "$raw_work" ]; do
  raw_work=${raw_work%/}
done
case "$raw_work" in
  ""|/|/tmp|"${TMPDIR:-/tmp}"|"$HOME")
    echo "docs-screenshots: refusing unsafe work dir $raw_work" >&2; exit 2 ;;
  /*) ;;
  *) echo "docs-screenshots: work dir must be absolute: $raw_work" >&2; exit 2 ;;
esac
if [ -L "$raw_work" ]; then
  echo "docs-screenshots: refusing symlink work dir $raw_work" >&2; exit 2
fi
work=$(realpath -m -- "$raw_work")
resolved_home=$(realpath -m -- "$HOME")
resolved_tmp=$(realpath -m -- "${TMPDIR:-/tmp}")
case "$work" in
  /|/tmp|"$resolved_home"|"$resolved_tmp")
    echo "docs-screenshots: refusing unsafe work dir $work" >&2; exit 2 ;;
esac
resolved_root=$(realpath -m -- "$ROOT")
case "$resolved_root/" in
  "$work"/*) echo "docs-screenshots: refusing work dir containing the repo: $work" >&2; exit 2 ;;
esac
case "$resolved_home/" in
  "$work"/*) echo "docs-screenshots: refusing work dir containing home: $work" >&2; exit 2 ;;
esac
marker=.5ed-docs-shots-work
if [ -e "$work" ] || [ -L "$work" ]; then
  owned=no
  if [ ! -L "$work" ] && [ -d "$work" ] && [ -O "$work" ] \
     && [ -f "$work/$marker" ] && [ ! -L "$work/$marker" ] && [ -O "$work/$marker" ]; then
    owned=yes
  fi
  if [ "$owned" != yes ]; then
    echo "docs-screenshots: refusing to remove $work: not an owned docs-screenshots work dir" >&2
    exit 2
  fi
  rm -rf -- "$work"
fi
mkdir -p -- "$(dirname -- "$work")"
mkdir -- "$work"
if [ -L "$work" ] || [ ! -d "$work" ] || [ ! -O "$work" ]; then
  echo "docs-screenshots: refusing work dir that is not an owned directory: $work" >&2
  exit 2
fi
chmod 700 -- "$work"
( set -o noclobber; : > "$work/$marker" ) || {
  echo "docs-screenshots: cannot create work dir marker in $work" >&2
  exit 2
}
sway_pid=
ed_pid=
cleanup() {
  [ -n "$ed_pid" ] && kill "$ed_pid" 2>/dev/null || true
  [ -n "$sway_pid" ] && kill "$sway_pid" 2>/dev/null || true
  wait 2>/dev/null || true
}
trap cleanup EXIT

export XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data"
unset WAYLAND_DISPLAY SWAYSOCK DISPLAY
export HOME="$work" LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$work/config/5ed"
cat > "$work/sway.conf" <<'EOF'
default_border none
output HEADLESS-1 resolution 1360x850
EOF
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  sway -c "$work/sway.conf" > "$work/sway.log" 2>&1 &
sway_pid=$!
shopt -s nullglob
for _ in {1..100}; do
  sockets=("$work"/sway-ipc.*.sock); displays=("$work"/wayland-*)
  (( ${#sockets[@]} && ${#displays[@]} )) && break
  sleep 0.1
done
export SWAYSOCK="${sockets[0]}" WAYLAND_DISPLAY="${displays[0]##*/}"
sleep 0.3

start() {
  local dir=$1; shift
  (cd "$dir" && exec "$EXE" "$@") > "$work/editor.log" 2>&1 &
  ed_pid=$!
  for _ in {1..100}; do
    if swaymsg -t get_tree 2>/dev/null | grep -q '"app_id": "io.github.colorlesspilgrimage.FiveEd"'; then sleep 0.5; return 0; fi
    sleep 0.1
  done
  echo "editor window did not appear"; cat "$work/editor.log"; return 1
}
shot() { grim "$OUT/$1"; echo "shot $1"; }
quit_ed() {
  "$KEYS" alt+F4 >/dev/null 2>&1 || true
  for _ in {1..50}; do kill -0 "$ed_pid" 2>/dev/null || { wait "$ed_pid" 2>/dev/null || true; ed_pid=; return 0; }; sleep 0.1; done
  kill "$ed_pid" 2>/dev/null || true; ed_pid=
}

# --- Sample project: prism (C++ color toolkit)
P=$work/prism
mkdir -p "$P/src"
cat > "$P/src/color.h" <<'EOF'
#pragma once
#include <cstdint>
#include <string>

namespace prism {

struct Color {
    uint8_t r, g, b;
};

std::string hex(Color color);
Color blend(Color a, Color b, float amount);

} // namespace prism
EOF
cat > "$P/src/color.cpp" <<'EOF'
#include "color.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace prism {

// Convert an RGB color to a six-digit hex string.
std::string hex(Color color) {
    char buffer[8];
    std::snprintf(buffer, sizeof(buffer), "#%02X%02X%02X",
                  color.r, color.g, color.b);
    return buffer;
}

// Round to the nearest channel value.
static uint8_t interpolate(int a, int b, float t) {
    return uint8_t(std::round(a + (b - a) * t));
}

// Interpolate in sRGB space.
Color blend(Color a, Color b, float amount) {
    const float t = std::clamp(amount, 0.0f, 1.0f);

    return {
        interpolate(a.r, b.r, t),
        interpolate(a.g, b.g, t),
        interpolate(a.b, b.b, t),
    };
}

} // namespace prism
EOF
cat > "$P/src/color_test.cpp" <<'EOF'
#include "color.h"

#include <cassert>
#include <iostream>

using namespace prism;

constexpr Color ink   = { 13,  18,  21};
constexpr Color mint  = { 98, 229, 178};
constexpr Color amber = {255, 180,  84};

void check(const char *name, Color value, std::string expected) {
    auto actual = hex(value);
    assert(actual == expected);
    std::cout << "  PASS  " << name << "  " << actual << "\n";
}

int main() {
    std::cout << "Palette\n";
    check("Ink    ", ink,   "#0D1215");
    check("Mint   ", mint,  "#62E5B2");
    check("Amber  ", amber, "#FFB454");

    std::cout << "\nBlending\n";
    check("Start   ", blend(ink, mint, 0.0f), "#0D1215");
    check("Halfway ", blend(ink, mint, 0.5f), "#387C64");
    check("End     ", blend(ink, mint, 1.0f), "#62E5B2");

    // Values outside the range should clamp to an endpoint.
    check("Underflow ", blend(ink, amber, -0.5f), "#0D1215");
    check("Overflow  ", blend(ink, amber,  1.5f), "#FFB454");

    std::cout << "\nAll checks passed.\n";
}
EOF
cat > "$P/README.md" <<'EOF'
# prism

A tiny C++ color toolkit: hex formatting and sRGB blending, with a small
test program.

## Build

    ./build.sh
EOF
cat > "$P/build.sh" <<'EOF'
#!/bin/sh
set -e
g++ -std=c++17 -Wall -o color_test src/color.cpp src/color_test.cpp
./color_test
EOF
cat > "$P/project.5ed" <<'PROJ'
version(2);
project_name = "prism";
commands = {
    .build = {
        .linux = "sh build.sh",
        .out = "*compilation*",
        .footer_panel = true,
    },
};
fkey_command = { .F1 = "build" };
PROJ

git -C "$P" init -q -b main
git -C "$P" config user.name "5ed"
git -C "$P" config user.email "dev@example.invalid"
git -C "$P" config commit.gpgsign false
git -C "$P" config core.hooksPath /dev/null
commit_at() {
  local msg=$1 date=$2
  git -C "$P" add -A
  GIT_AUTHOR_NAME="5ed" GIT_AUTHOR_EMAIL="dev@example.invalid" GIT_COMMITTER_NAME="5ed" GIT_COMMITTER_EMAIL="dev@example.invalid" \
    GIT_AUTHOR_DATE="$date" GIT_COMMITTER_DATE="$date" git -C "$P" commit -qm "$msg"
}
cat > "$P/src/color.cpp" <<'EOF'
#include "color.h"

#include <cstdio>

namespace prism {

// Convert an RGB color to a six-digit hex string.
std::string hex(Color color) {
    char buffer[8];
    std::snprintf(buffer, sizeof(buffer), "#%02X%02X%02X",
                  color.r, color.g, color.b);
    return buffer;
}

} // namespace prism
EOF
printf 'int main() { return 0; }\n' > "$P/src/color_test.cpp"
commit_at "Start the color toolkit" "2026-12-11T09:00:00+00:00"
cat > "$P/src/color.cpp" <<'EOF'
#include "color.h"

#include <cstdio>

namespace prism {

// Convert an RGB color to a six-digit hex string.
std::string hex(Color color) {
    char buffer[8];
    std::snprintf(buffer, sizeof(buffer), "#%02X%02X%02X",
                  color.r, color.g, color.b);
    return buffer;
}

// Interpolate in sRGB space.
Color blend(Color a, Color b, float amount) {
    auto channel = [amount](int start, int end) {
        return uint8_t(start + (end - start) * amount);
    };

    return {
        channel(a.r, b.r),
        channel(a.g, b.g),
        channel(a.b, b.b),
    };
}

} // namespace prism
EOF
cat > "$P/src/color_test.cpp" <<'EOF'
#include "color.h"

#include <cassert>
#include <iostream>

using namespace prism;

constexpr Color ink   = { 13,  18,  21};
constexpr Color mint  = { 98, 229, 178};
constexpr Color amber = {255, 180,  84};

void check(const char *name, Color value, std::string expected) {
    auto actual = hex(value);
    assert(actual == expected);
    std::cout << "  PASS  " << name << "  " << actual << "\n";
}

int main() {
    std::cout << "Palette\n";
    check("Ink    ", ink,   "#0D1215");
    check("Mint   ", mint,  "#62E5B2");
    check("Amber  ", amber, "#FFB454");
    return 0;
}
EOF
commit_at "Format and blend RGB values" "2026-12-12T11:30:00+00:00"
git -C "$P" checkout -q -b feature/gradients
cat > "$P/src/color_test.cpp" <<'EOF'
#include "color.h"

#include <cassert>
#include <iostream>

using namespace prism;

constexpr Color ink   = { 13,  18,  21};
constexpr Color mint  = { 98, 229, 178};
constexpr Color amber = {255, 180,  84};

void check(const char *name, Color value, std::string expected) {
    auto actual = hex(value);
    assert(actual == expected);
    std::cout << "  PASS  " << name << "  " << actual << "\n";
}

int main() {
    std::cout << "Palette\n";
    check("Ink    ", ink,   "#0D1215");
    check("Mint   ", mint,  "#62E5B2");
    check("Amber  ", amber, "#FFB454");

    std::cout << "\nBlending\n";
    check("Start   ", blend(ink, mint, 0.0f), "#0D1215");
    check("Halfway ", blend(ink, mint, 0.5f), "#387C64");
    check("End     ", blend(ink, mint, 1.0f), "#62E5B2");

    std::cout << "\nAll checks passed.\n";
}
EOF
commit_at "Test the palette and endpoints" "2026-12-13T15:10:00+00:00"
cat > "$P/README.md" <<'EOF'
# prism

A tiny C++ color toolkit: hex formatting and sRGB blending, with a small
test program.

## Build

    ./build.sh

Run `./build.sh` to compile the tests and run them.
EOF
commit_at "Run tests from the build script" "2026-12-14T10:05:00+00:00"
# Working tree changes: README.md unstaged, color.cpp staged+unstaged, color_test.cpp unstaged.
printf '\n## Notes\n\nColors are interpolated in sRGB.\n' >> "$P/README.md"
cat > "$P/src/color.cpp" <<'EOF'
#include "color.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace prism {

// Convert an RGB color to a six-digit hex string.
std::string hex(Color color) {
    char buffer[8];
    std::snprintf(buffer, sizeof(buffer), "#%02X%02X%02X",
                  color.r, color.g, color.b);
    return buffer;
}

// Round to the nearest channel value.
static uint8_t interpolate(int a, int b, float t) {
    return uint8_t(std::round(a + (b - a) * t));
}

// Interpolate in sRGB space.
Color blend(Color a, Color b, float amount) {
    const float t = std::clamp(amount, 0.0f, 1.0f);

    return {
        interpolate(a.r, b.r, t),
        interpolate(a.g, b.g, t),
        interpolate(a.b, b.b, t),
    };
}

} // namespace prism
EOF
git -C "$P" add src/color.cpp
printf '// sRGB interpolation with a rounded channel helper.\n' >> "$P/src/color.cpp"
printf '\n// Values outside [0, 1] clamp to an endpoint.\n' >> "$P/src/color_test.cpp"

# --- Session 1: split editor, command lister, theme picker
start "$P" src/color.cpp src/color_test.cpp
sleep 0.4
"$KEYS" ctrl+g; sleep 0.2; "$KEYS" type:14 Return; sleep 0.4
shot split-editor.png
"$KEYS" alt+x; sleep 0.3
"$KEYS" type:file; sleep 0.3
shot command-lister.png
"$KEYS" Escape; sleep 0.2
"$KEYS" alt+x; sleep 0.2; "$KEYS" type:theme_lister Return; sleep 0.5
"$KEYS" Down; sleep 0.3
shot theme-picker.png
"$KEYS" Escape; sleep 0.2
quit_ed

# --- Session 2: git panel
start "$P" src/color.cpp src/color_test.cpp
sleep 0.4
"$KEYS" alt+g; sleep 0.8
"$KEYS" Down; sleep 0.4
shot git-panel.png
"$KEYS" q; sleep 0.2
quit_ed

# --- Session 3: agent pane (a real shell agent session)
cat > "$work/config/5ed/config.5ed" <<'CFG'
agents = {
    .claude = { .command = "/bin/sh", .args = {"../agent.sh"} },
};
CFG
cat > "$work/agent.sh" <<'SH'
echo "Claude Code"
echo
echo "Reading src/color.cpp and src/color_test.cpp..."
echo "Running ./build.sh"
echo "  PASS  Ink        #0D1215"
echo "  PASS  Mint       #62E5B2"
echo "  PASS  Amber      #FFB454"
echo "All checks passed."
echo
read -r line
SH
start "$P" src/color.cpp src/color_test.cpp
sleep 0.4
"$KEYS" ctrl+comma alt+a Return; sleep 0.9
shot agent-pane.png
quit_ed

# --- Session 4: failing build
cat > "$P/src/color.cpp" <<'EOF'
#include "color.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace prism {

// Convert an RGB color to a six-digit hex string.
std::string hex(Color color) {
    char buffer[8];
    std::snprintf(buffer, sizeof(buffer), "#%02X%02X%02X",
                  color.r, color.g, color.b);
    return result;
}

// Interpolate in sRGB space.
Color blend(Color a, Color b, float amount) {
    const float t = std::limit(amount, 0.0f, 1.0f);

    auto channel = [t](int start, int end) {
        return uint8_t(std::round(start + (end - start) * t));
    };

    return {
        channel(a.r, b.r),
        channel(a.g, b.g),
        channel(a.b, b.b),
    };
}

} // namespace prism
EOF
cat > "$P/build-fail.sh" <<'EOF'
#!/bin/sh
echo "Building Prism with g++" >&2
echo "src/color.cpp: In function 'std::string prism::hex(Color)':" >&2
echo "src/color.cpp:14:12: error: 'result' was not declared in this scope" >&2
echo "src/color.cpp: In function 'prism::Color prism::blend(Color, Color, float)':" >&2
echo "src/color.cpp:19:26: error: 'limit' is not a member of 'std'" >&2
exit 1
EOF
printf 'version(2);\nproject_name = "prism";\ncommands = {\n    .build = {\n        .linux = "sh build-fail.sh",\n        .out = "*compilation*",\n        .footer_panel = true,\n    },\n};\nfkey_command = { .F1 = "build" };\n' > "$P/project.5ed"
start "$P" src/color.cpp src/color_test.cpp
sleep 0.4
"$KEYS" alt+x; sleep 0.2; "$KEYS" type:load_project Return; sleep 0.5
"$KEYS" F1; sleep 0.3; "$KEYS" y; sleep 1.0
shot build-failure.png
quit_ed

# --- Session 5: start screen with seeded recents and recent commits
make_repo() {
  local dir=$1 name=$2
  mkdir -p "$dir/src"
  printf '# %s\n' "$name" > "$dir/README.md"
  printf 'fn main() {\n    println!("%s");\n}\n' "$name" > "$dir/src/main.rs"
  git -C "$dir" init -q -b main
  git -C "$dir" config commit.gpgsign false
  git -C "$dir" config core.hooksPath /dev/null
  git -C "$dir" add -A
  GIT_AUTHOR_NAME="5ed" GIT_AUTHOR_EMAIL="dev@example.invalid" GIT_COMMITTER_NAME="5ed" GIT_COMMITTER_EMAIL="dev@example.invalid" \
    GIT_AUTHOR_DATE="2026-12-13T09:00:00+00:00" GIT_COMMITTER_DATE="2026-12-13T09:00:00+00:00" \
    git -C "$dir" commit -qm "Start $name"
  printf 'second\n' >> "$dir/README.md"
  git -C "$dir" add -A
  GIT_AUTHOR_NAME="5ed" GIT_AUTHOR_EMAIL="dev@example.invalid" GIT_COMMITTER_NAME="5ed" GIT_COMMITTER_EMAIL="dev@example.invalid" \
    GIT_AUTHOR_DATE="2026-12-16T14:20:00+00:00" GIT_COMMITTER_DATE="2026-12-16T14:20:00+00:00" \
    git -C "$dir" commit -qm "Add notes to README"
  printf 'third\n' >> "$dir/src/main.rs"
  git -C "$dir" add -A
  GIT_AUTHOR_NAME="5ed" GIT_AUTHOR_EMAIL="dev@example.invalid" GIT_COMMITTER_NAME="5ed" GIT_COMMITTER_EMAIL="dev@example.invalid" \
    GIT_AUTHOR_DATE="2026-12-17T13:45:00+00:00" GIT_COMMITTER_DATE="2026-12-17T13:45:00+00:00" \
    git -C "$dir" commit -qm "Tidy main entry point"
}
make_repo "$work/slugkit" slugkit
mkdir -p "$work/notes"
printf '# Notes\n\nIdeas for the next release.\n' > "$work/notes/ideas.md"
now=$(date +%s)
printf '%s\t%s\n%s\t%s\n%s\t%s\n' "$P" "$((now - 600))" "$work/slugkit" "$((now - 7200))" "$work/notes" "$((now - 86400 * 3))" > "$work/config/5ed/recent-projects.txt"
start "$P"
sleep 0.6
shot start-screen.png
quit_ed
echo "done -> $OUT"
