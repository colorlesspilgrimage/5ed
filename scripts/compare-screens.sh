#!/bin/bash
# Render and compare 5ed screen captures before and after a change.
#
# Usage:
#   scripts/compare-screens.sh <5ed-binary> <out-dir> [<compare-dir>]
#   scripts/compare-screens.sh --compare <dir-a> <dir-b>
#
# With a binary: renders the standard states (01-editor, 02-lister, 03-search,
# 04-themes, 05-git, 06-build, 07-agent, 08-start, 09-notepad) into <out-dir>
# using headless Sway, grim and the repo's wl_keys helper (built with cmake if
# build/wl_keys is missing). The scratch tree has a fixed path and fixed file,
# git and timestamp contents, so two renders are pixel-identical apart from the
# animated equalizer band along the bottom edge.
#
# If <compare-dir> is given the two output dirs are compared; `--compare`
# compares two existing dirs without rendering. The comparison checks the PNG
# file set, image dimensions and per-pixel differences, and exits non-zero if
# anything differs. The animated bottom band (the theme shader's equalizer,
# 20 px tall by default) is ignored unless COMPARE_IGNORE_BOTTOM=0; set
# COMPARE_IGNORE_BOTTOM=N to ignore another number of bottom rows.
#
# Example before/after run:
#   git worktree add /tmp/5ed-old <old-rev>
#   cargo build --release --manifest-path /tmp/5ed-old/Cargo.toml
#   scripts/compare-screens.sh /tmp/5ed-old/target/release/5ed-rs /tmp/shots-before
#   cargo build --release
#   scripts/compare-screens.sh target/release/5ed-rs /tmp/shots-after /tmp/shots-before
#
# Environment overrides: ROOT (repo root), WL_KEYS (wl_keys path),
# FIVEED_COMPARE_WORK (fixed scratch directory; an existing path is only reused
# when it is owned and carries this script's marker file), COMPARE_IGNORE_BOTTOM.
set -euo pipefail

ROOT=${ROOT:-$(cd "$(dirname "$0")/.." && pwd)}
KEYS=${WL_KEYS:-$ROOT/build/wl_keys}
IGNORE_BOTTOM=${COMPARE_IGNORE_BOTTOM:-20}

compare_dirs() {
  local a=$1 b=$2
  if [ ! -d "$a" ] || [ ! -d "$b" ]; then
    echo "compare-screens: both directories must exist: $a $b" >&2
    exit 2
  fi
  python3 - "$a" "$b" "$IGNORE_BOTTOM" <<'PY'
import os, sys
from pathlib import Path

a_dir, b_dir = Path(sys.argv[1]), Path(sys.argv[2])
ignore = max(0, int(sys.argv[3]))

def pngs(d):
    return sorted(p.name for p in d.iterdir() if p.suffix.lower() == ".png")

names_a, names_b = pngs(a_dir), pngs(b_dir)
failed = 0
missing = sorted(set(names_a) - set(names_b))
extra = sorted(set(names_b) - set(names_a))
for name in missing:
    print(f"MISSING {name} (only in {a_dir})")
    failed = 1
for name in extra:
    print(f"MISSING {name} (only in {b_dir})")
    failed = 1

try:
    from PIL import Image, ImageChops
except ImportError:
    Image = None

for name in sorted(set(names_a) & set(names_b)):
    pa, pb = a_dir / name, b_dir / name
    if Image is None:
        same = pa.read_bytes() == pb.read_bytes()
        print(f"{'OK' if same else 'DIFF'} {name}"
              + ("" if same else " (bytes differ; Pillow not installed)"))
        failed |= 0 if same else 1
        continue
    with Image.open(pa) as ia, Image.open(pb) as ib:
        if ia.size != ib.size:
            print(f"DIFF {name} size {ia.size[0]}x{ia.size[1]} vs {ib.size[0]}x{ib.size[1]}")
            failed = 1
            continue
        ca = ia.convert("RGB")
        cb = ib.convert("RGB")
    w, h = ca.size
    if ignore:
        if ignore >= h:
            print(f"OK {name} ({w}x{h}, all rows ignored)")
            continue
        ca = ca.crop((0, 0, w, h - ignore))
        cb = cb.crop((0, 0, w, h - ignore))
    diff = ImageChops.difference(ca, cb)
    bbox = diff.getbbox()
    if bbox is None:
        print(f"OK {name} ({w}x{h})")
        continue
    # Count differing pixels and the largest channel delta.
    gray = diff.convert("L")
    hist = gray.histogram()
    differing = sum(hist[1:])
    max_delta = max(diff.getextrema(), key=lambda e: e[1])[1]
    print(f"DIFF {name} ({w}x{h}): {differing} px differ, max channel delta {max_delta}, bbox {bbox}")
    failed = 1

if failed:
    print("compare-screens: screenshots differ")
    sys.exit(1)
print(f"compare-screens: {len(set(names_a) & set(names_b))} screenshots identical"
      + (f" (bottom {ignore} px ignored)" if ignore else ""))
PY
}

if [ "${1:-}" = "--compare" ]; then
  if [ "$#" -ne 3 ]; then
    echo "usage: $0 --compare <dir-a> <dir-b>" >&2
    exit 2
  fi
  compare_dirs "$2" "$3"
  exit $?
fi

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <5ed-binary> <out-dir> [<compare-dir>]" >&2
  echo "       $0 --compare <dir-a> <dir-b>" >&2
  exit 2
fi

EXE=$1
OUT=$2
CMP=${3:-}
if [ ! -x "$EXE" ]; then
  echo "compare-screens: binary is not executable: $EXE" >&2
  exit 2
fi
EXE=$(realpath "$EXE")
mkdir -p "$OUT"
OUT=$(realpath "$OUT")

if [ ! -x "$KEYS" ]; then
  echo "compare-screens: building wl_keys"
  cmake -S "$ROOT" -B "$ROOT/build" >/dev/null
  cmake --build "$ROOT/build" --target wl_keys >/dev/null
fi
if [ ! -x "$KEYS" ]; then
  echo "compare-screens: wl_keys not found at $KEYS (set WL_KEYS=...)" >&2
  exit 2
fi
KEYS=$(realpath "$KEYS")

default_work=${TMPDIR:-/tmp}/5ed-compare-work
raw_work=${FIVEED_COMPARE_WORK:-$default_work}
while [ "$raw_work" != "/" ] && [ "${raw_work%/}" != "$raw_work" ]; do
  raw_work=${raw_work%/}
done
case "$raw_work" in
  ""|/|/tmp|"${TMPDIR:-/tmp}"|"$HOME")
    echo "compare-screens: refusing unsafe work dir $raw_work" >&2; exit 2 ;;
  /*) ;;
  *) echo "compare-screens: work dir must be absolute: $raw_work" >&2; exit 2 ;;
esac
if [ -L "$raw_work" ]; then
  echo "compare-screens: refusing symlink work dir $raw_work" >&2; exit 2
fi
work=$(realpath -m -- "$raw_work")
resolved_home=$(realpath -m -- "$HOME")
resolved_tmp=$(realpath -m -- "${TMPDIR:-/tmp}")
case "$work" in
  /|/tmp|"$resolved_home"|"$resolved_tmp")
    echo "compare-screens: refusing unsafe work dir $work" >&2; exit 2 ;;
esac
resolved_root=$(realpath -m -- "$ROOT")
case "$resolved_root/" in
  "$work"/*) echo "compare-screens: refusing work dir containing the repo: $work" >&2; exit 2 ;;
esac
case "$resolved_home/" in
  "$work"/*) echo "compare-screens: refusing work dir containing home: $work" >&2; exit 2 ;;
esac
marker=.5ed-compare-work
if [ -e "$work" ] || [ -L "$work" ]; then
  owned=no
  if [ ! -L "$work" ] && [ -d "$work" ] && [ -O "$work" ] \
     && [ -f "$work/$marker" ] && [ ! -L "$work/$marker" ] && [ -O "$work/$marker" ]; then
    owned=yes
  fi
  if [ "$owned" != yes ]; then
    echo "compare-screens: refusing to remove $work: not an owned compare-screens work dir" >&2
    exit 2
  fi
  rm -rf -- "$work"
fi
mkdir -p -- "$(dirname -- "$work")"
mkdir -- "$work"
if [ -L "$work" ] || [ ! -d "$work" ] || [ ! -O "$work" ]; then
  echo "compare-screens: refusing work dir that is not an owned directory: $work" >&2
  exit 2
fi
chmod 700 -- "$work"
( set -o noclobber; : > "$work/$marker" ) || {
  echo "compare-screens: cannot create work dir marker in $work" >&2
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
output HEADLESS-1 resolution 1280x800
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

cat > "$work/left.txt" <<'EOF'
#include <stdio.h>

int main(int argc, char **argv) {
    int total = 0;
    for (int i = 0; i < argc; i++) {
        total += i;
    }
    printf("%d\n", total);
    return 0;
}
EOF
printf 'second file\n' > "$work/right.txt"

start() {
  (cd "$work" && exec "$EXE" "$@") > "$work/editor.log" 2>&1 &
  ed_pid=$!
  for _ in {1..100}; do
    if swaymsg -t get_tree 2>/dev/null | grep -q '"app_id": "io.github.colorlesspilgrimage.FiveEd"'; then sleep 0.4; return 0; fi
    sleep 0.1
  done
  echo "compare-screens: editor window did not appear" >&2
  cat "$work/editor.log" >&2
  return 1
}
shot() { grim "$OUT/$1"; echo "shot $1"; }
quit_ed() {
  "$KEYS" alt+F4 >/dev/null 2>&1 || true
  for _ in {1..50}; do kill -0 "$ed_pid" 2>/dev/null || { wait "$ed_pid" 2>/dev/null || true; ed_pid=; return 0; }; sleep 0.1; done
  kill "$ed_pid" 2>/dev/null || true; ed_pid=
}

# --- Session A: editor, command lister, search, theme picker
start left.txt right.txt
sleep 0.6; shot 01-editor.png
"$KEYS" alt+x; sleep 0.25; "$KEYS" type:theme; sleep 0.25; shot 02-lister.png
"$KEYS" Escape; sleep 0.2
"$KEYS" ctrl+f; sleep 0.2; "$KEYS" type:total; sleep 0.2; shot 03-search.png
"$KEYS" Escape; sleep 0.2
"$KEYS" alt+x; sleep 0.2; "$KEYS" type:theme_lister Return; sleep 0.4; shot 04-themes.png
"$KEYS" Escape; sleep 0.2
quit_ed

# --- Session B: git panel
git -C "$work" init -q -b main
git -C "$work" config user.name "5ed audit"; git -C "$work" config user.email audit@example.invalid
git -C "$work" config commit.gpgsign false; git -C "$work" config core.hooksPath /dev/null
printf '*\n' > "$work/.git/info/exclude"
GIT_AUTHOR_DATE="2099-01-01T00:00:00+00:00" GIT_COMMITTER_DATE="2099-01-01T00:00:00+00:00" \
  git -C "$work" add -f -- left.txt
GIT_AUTHOR_DATE="2099-01-01T00:00:00+00:00" GIT_COMMITTER_DATE="2099-01-01T00:00:00+00:00" \
  git -C "$work" commit -qm "before"
printf 'staged change\n' >> "$work/left.txt"
git -C "$work" add left.txt
printf 'unstaged change\n' >> "$work/left.txt"
git -C "$work" add -N right.txt 2>/dev/null || true
printf 'right changed\n' >> "$work/right.txt"
start left.txt right.txt
sleep 0.4
"$KEYS" alt+g; sleep 0.8; shot 05-git.png
"$KEYS" q; sleep 0.2
quit_ed

# --- Session C: failing build panel
cat > "$work/project.5ed" <<'PROJ'
version(2);
project_name = "build test";
commands = {
    .build = {
        .linux = "echo 'left.txt:2:2: error: demo error' >&2 && echo 'left.txt:4:5: warning: demo warning' >&2 && echo 'left.txt:7:1: error: second error' >&2 && exit 1",
        .out = "*compilation*",
        .footer_panel = true,
    },
};
fkey_command = { .F1 = "build" };
PROJ
start left.txt right.txt
sleep 0.4
"$KEYS" alt+x; sleep 0.2; "$KEYS" type:load_project Return; sleep 0.4
"$KEYS" F1; sleep 0.3; "$KEYS" y; sleep 1.0; shot 06-build.png
quit_ed

# --- Session D: agent pane
cat > "$work/config/5ed/config.5ed" <<'CFG'
agents = {
    .shell = { .command = "/bin/sh", .args = {"session.sh"} },
};
CFG
cat > "$work/session.sh" <<'SH'
echo "Ready for input"
read -r value
printf 'Saved %s\n' "$value"
read -r again
SH
start left.txt right.txt
sleep 0.4
"$KEYS" ctrl+comma alt+a Return; sleep 0.8; shot 07-agent.png
quit_ed

# --- Session E: start screen (seeded recents and git repos)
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
    GIT_AUTHOR_DATE="2099-01-01T00:00:00+00:00" GIT_COMMITTER_DATE="2099-01-01T00:00:00+00:00" \
    git -C "$dir" commit -qm "Start $name"
  printf 'second\n' >> "$dir/README.md"
  git -C "$dir" add -A
  GIT_AUTHOR_NAME="5ed" GIT_AUTHOR_EMAIL="dev@example.invalid" GIT_COMMITTER_NAME="5ed" GIT_COMMITTER_EMAIL="dev@example.invalid" \
    GIT_AUTHOR_DATE="2099-01-01T00:01:00+00:00" GIT_COMMITTER_DATE="2099-01-01T00:01:00+00:00" \
    git -C "$dir" commit -qm "Add notes to README"
}
make_repo "$work/prism" prism
make_repo "$work/slugkit" slugkit
mkdir -p "$work/notes"
printf '# Notes\n\nIdeas for the next release.\n' > "$work/notes/ideas.md"
printf '%s\t%s\n%s\t%s\n%s\t%s\n' "$work/prism" 4102444800 "$work/slugkit" 4102444800 "$work/notes" 4102444800 > "$work/config/5ed/recent-projects.txt"
start
sleep 0.6; shot 08-start.png
quit_ed

# --- Session F: notepad-like mode
rm -f "$work/config/5ed/config.5ed"
printf 'mode = "notepad-like";\n' > "$work/config/5ed/config.5ed"
cat > "$work/notes.md" <<'EOF'
# Release notes

5ed is a keyboard-driven code editor for Linux with split panes,
built-in Git, and terminals for shells and coding agents.

- Edit in split panes.
- Build and fix errors.
- Work with Git.
EOF
start notes.md
sleep 0.5
"$KEYS" shift+Down shift+Down shift+Down; sleep 0.3
shot 09-notepad.png
quit_ed
echo "rendered -> $OUT"

if [ -n "$CMP" ]; then
  compare_dirs "$OUT" "$CMP"
fi
