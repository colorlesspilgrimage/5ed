#!/bin/bash
# Renders the five focused states of the playfully-functional rework (local machine: sway + grim + wl_keys).
# Usage: bash docs/design/playful-rework/shots.sh <out-dir>   (build the release binary + wl_keys first)
set -euo pipefail
ROOT=${ROOT:-$(cd "$(dirname "$0")/../../.." && pwd)}
EXE=${EXE:-$ROOT/target/release/5ed-rs}
KEYS=${KEYS:-$ROOT/build/wl_keys}
OUT=${1:?out dir}
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
work=$(mktemp -d)
sway_pid=
ed_pid=
cleanup() {
  [ -n "$ed_pid" ] && kill "$ed_pid" 2>/dev/null || true
  [ -n "$sway_pid" ] && kill "$sway_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf -- "$work"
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
swaymsg -t get_outputs -r > "$work/outputs.json" 2>/dev/null || true

# Sample files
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
  echo "editor window did not appear"; cat "$work/editor.log"; return 1
}
shot() { grim "$OUT/$1"; echo "shot $1"; }
quit_ed() {
  "$KEYS" alt+F4 >/dev/null 2>&1 || true
  for _ in {1..50}; do kill -0 "$ed_pid" 2>/dev/null || { wait "$ed_pid" 2>/dev/null || true; ed_pid=; return 0; }; sleep 0.1; done
  kill "$ed_pid" 2>/dev/null || true; ed_pid=
}

# --- Session A: plain editor, command lister, search prompt, theme lister
"$KEYS" --help >/dev/null 2>&1 || true
: > "$work/editor.log"
start left.txt right.txt
sleep 0.6; shot 01-editor.png
"$KEYS" alt+x; sleep 0.25; "$KEYS" type:theme; sleep 0.25; shot 02-lister.png
"$KEYS" Escape; sleep 0.2
"$KEYS" ctrl+f; sleep 0.2; "$KEYS" type:total; sleep 0.2; shot 03-search.png
"$KEYS" Escape; sleep 0.2
"$KEYS" alt+x; sleep 0.2; "$KEYS" type:theme_lister Return; sleep 0.4; shot 04-themes.png
"$KEYS" Escape; sleep 0.2
quit_ed

# --- Session B: git panel with staged/unstaged/untracked rows
git -C "$work" init -q -b main
git -C "$work" config user.name "5ed audit"; git -C "$work" config user.email audit@example.invalid
git -C "$work" config commit.gpgsign false; git -C "$work" config core.hooksPath /dev/null
printf '*\n' > "$work/.git/info/exclude"
git -C "$work" add -f -- left.txt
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
cat >"$work/config/5ed/config.5ed" <<'CFG'
agents = {
    .shell = { .command = "/bin/sh", .args = {"session.sh"} },
};
CFG
cat >"$work/session.sh" <<'SH'
echo $$ > session.pid
echo "Ready for input"
read -r value
printf 'Saved %s\n' "$value"
read -r again
SH
start left.txt right.txt
sleep 0.4
"$KEYS" ctrl+comma alt+a Return; sleep 0.8; shot 07-agent.png
quit_ed
echo "done -> $OUT"
