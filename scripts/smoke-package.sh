#!/bin/bash
set -u

if [ $# -ne 1 ] || [ ! -x "$1" ]; then
    echo "FAIL: usage scripts/smoke-package.sh <installed 5ed executable>"
    exit 2
fi
RUN=$(cd -- "$(dirname -- "$1")" && pwd)/$(basename -- "$1")
ROOT=$(cd -- "$(dirname -- "$0")/.." && pwd)
APP_ID=$(basename "$(ls "$ROOT"/packaging/*.metainfo.xml | head -n 1)" .metainfo.xml)
for tool in sway swaymsg; do
    if ! command -v "$tool" > /dev/null; then
        echo "SKIP: $tool is not installed"
        exit 77
    fi
done

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-package.XXXXXX")
chmod 700 "$WORK"
pid=
sway_pid=
cleanup() {
    if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
        kill -9 "$pid" 2> /dev/null
    fi
    if [ -n "$sway_pid" ]; then
        kill "$sway_pid" 2> /dev/null
        wait "$sway_pid" 2> /dev/null
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT
fail() {
    echo "FAIL: $1"
    echo "---- 5ed output ----"
    cat "$WORK/5ed.log" 2> /dev/null
    exit 1
}

mkdir -p "$WORK/config" "$WORK/data" "$WORK/files" "$WORK/run"
chmod 700 "$WORK/run"
printf 'packaged\n' > "$WORK/files/hello.txt"
export XDG_CONFIG_HOME=$WORK/config XDG_DATA_HOME=$WORK/data XDG_RUNTIME_DIR=$WORK/run
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK
printf 'default_border none\noutput HEADLESS-1 resolution 1280x800\n' > "$WORK/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$WORK/sway.conf" > "$WORK/sway.log" 2>&1 &
sway_pid=$!
for _ in $(seq 1 100); do
    ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock > /dev/null 2>&1 && break
    sleep 0.1
done
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2> /dev/null | head -n 1)
export SWAYSOCK
for sock in "$XDG_RUNTIME_DIR"/wayland-*; do
    case "$sock" in *.lock) ;; *) export WAYLAND_DISPLAY=$(basename "$sock");; esac
done
if [ -z "${WAYLAND_DISPLAY:-}" ] || [ -z "$SWAYSOCK" ]; then
    cat "$WORK/sway.log"
    fail "sway did not start"
fi

(cd "$WORK/files" && exec "$RUN" hello.txt) > "$WORK/5ed.log" 2>&1 &
pid=$!
mapped=0
for _ in $(seq 1 30); do
    if swaymsg -t get_tree 2> /dev/null | grep -q "\"app_id\": \"$APP_ID\""; then
        mapped=1
        break
    fi
    kill -0 "$pid" 2> /dev/null || fail "5ed exited before its window appeared"
    sleep 1
done
[ "$mapped" = 1 ] || fail "no window with app_id $APP_ID appeared"
sleep 2
kill -0 "$pid" 2> /dev/null || fail "5ed exited after its window appeared"
if grep -q "Fatal Error" "$WORK/5ed.log"; then
    fail "5ed printed a fatal error"
fi
swaymsg "[app_id=\"$APP_ID\"] kill" > /dev/null 2>&1
for _ in $(seq 1 20); do
    kill -0 "$pid" 2> /dev/null || break
    sleep 0.5
done
echo "PASS: $RUN opened a window"
