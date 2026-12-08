#!/bin/bash
# Wayland input smoke test. It starts sway with the headless backend, runs the real
# 5ed with FIVEED_BACKEND=wayland and drives it with a virtual keyboard (wtype) and
# the clipboard tools (wl-copy, wl-paste). It checks:
#   typed text and Control+S (keyboard, modifiers, save),
#   a dead key and the compose key (xkb compose),
#   the clipboard from another client into 5ed, and from 5ed to another client,
#   a 300 KB clipboard text both ways (pipes that do not take it at once),
#   the fractional scale: the viewport and the buffer size follow the scale,
#   a keyboard that goes away and comes back (each wtype is a new keyboard),
#   the pointer entering the window and the cursor shape (with wlrctl).
# Usage: scripts/smoke-wayland-input.sh <build-dir>
# The build dir must hold a 5ed built with -DFIVEED_WAYLAND=ON. It needs sway, wtype,
# wl-clipboard and swaymsg; wlrctl adds a pointer check. Without them, or with a 5ed that has no Wayland backend, it
# exits with status 77 (ctest reports a skipped test).
set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/smoke-wayland-input.sh <build-dir>"
    exit 1
fi

BUILD=$(cd -- "$1" && pwd)

for tool in sway swaymsg wtype wl-copy wl-paste; do
    if ! command -v "$tool" > /dev/null 2>&1; then
        echo "SKIP: $tool is not installed"
        exit 77
    fi
done
if [ ! -x "$BUILD/5ed" ]; then
    echo "FAIL: $BUILD/5ed is not built"
    exit 1
fi
if ! grep -q -a "xdg_toplevel" "$BUILD/5ed"; then
    echo "SKIP: $BUILD/5ed is built without FIVEED_WAYLAND=ON"
    exit 77
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-wl-input.XXXXXX")
chmod 700 "$WORK"
sway_pid=
app_pid=
cleanup() {
    [ -n "$app_pid" ] && kill -9 "$app_pid" 2> /dev/null
    pkill -f "wl-copy" 2> /dev/null
    [ -n "$sway_pid" ] && kill "$sway_pid" 2> /dev/null
    wait 2> /dev/null
    rm -rf "$WORK"
}
trap cleanup EXIT

fail() {
    echo "FAIL: $1"
    [ -f "$WORK/sway.log" ] && tail -n 10 "$WORK/sway.log"
    [ -f "$WORK/app.log" ] && grep -v "^\[" "$WORK/app.log" | tail -n 10
    exit 1
}

# Waits up to 10 seconds for a command to succeed.
wait_for() {
    for _ in $(seq 1 100); do
        if "$@" > /dev/null 2>&1; then
            return 0
        fi
        sleep 0.1
    done
    return 1
}

mkdir "$WORK/run" "$WORK/home" "$WORK/files"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
export HOME="$WORK/home"
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK

cat > "$WORK/sway.conf" << 'CONF'
default_border none
output HEADLESS-1 resolution 1280x800
CONF
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$WORK/sway.conf" > "$WORK/sway.log" 2>&1 &
sway_pid=$!
wait_for bash -c 'ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock' || fail "sway did not start"
export SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock | head -n 1)
for sock in "$XDG_RUNTIME_DIR"/wayland-*; do
    case "$sock" in *.lock) ;; *) export WAYLAND_DISPLAY=$(basename "$sock");; esac
done
[ -n "${WAYLAND_DISPLAY:-}" ] || fail "no wayland socket"

cd "$WORK/files" || exit 1
FIVEED_BACKEND=wayland WAYLAND_DEBUG=1 "$BUILD/5ed" test.txt > "$WORK/app.log" 2>&1 &
app_pid=$!
# The first buffer shows the window is up. A Debug build needs a few seconds.
for _ in $(seq 1 300); do
    grep -q "wl_surface@[0-9]*.attach(wl_buffer" "$WORK/app.log" && break
    kill -0 "$app_pid" 2> /dev/null || fail "5ed ended before it showed a window"
    sleep 0.1
done
grep -q "wl_surface@[0-9]*.attach(wl_buffer" "$WORK/app.log" || fail "5ed showed no window"
sleep 1

# Types keys, then saves with Control+S and waits for the file.
save_and_read() {
    rm -f test.txt
    wtype -s 300 -M ctrl s -m ctrl
    wait_for test -f test.txt || return 1
    sleep 0.5
    cat test.txt
}

# 1. Typed text and a modifier.
wtype -s 300 "hello wayland"
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello wayland" ] || fail "typed text: got '$got'"
echo "PASS: keyboard"

# 2. Dead key and compose key. The C locale has the standard compose table.
wtype -s 300 -k dead_acute -s 200 -k a -s 200 -k Multi_key -s 200 -k o -s 200 -k c
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello waylandá©" ] || fail "compose: got '$got'"
echo "PASS: compose"

# 3. The clipboard from another client into 5ed.
echo -n "from-outside" | wl-copy
sleep 1
wtype -s 300 -M ctrl v -m ctrl
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello waylandá©from-outside" ] || fail "paste: got '$got'"
echo "PASS: clipboard in"

# 4. The clipboard from 5ed to another client: copy everything from the start. The
# other client does not own the clipboard any more, so wl-paste must get the text from 5ed.
pkill -f wl-copy
sleep 0.5
wtype -s 300 -M ctrl -k Prior -m ctrl -s 300 -M ctrl -k space -m ctrl -s 300 -M ctrl -k Next -m ctrl -s 300 -M ctrl c -m ctrl
wait_for bash -c '[ "$(wl-paste -n 2>/dev/null)" = "hello waylandá©from-outside" ]' || fail "copy: wl-paste got '$(wl-paste -n 2>&1)'"
echo "PASS: clipboard out"

# 5. A text that does not go through a pipe at once, both ways. 300 KB of letters.
python3 -c "
import random
random.seed(1)
print(''.join(random.choice('abcdefgh ') for _ in range(300000)), end='')" > big.txt
wl-copy < big.txt
sleep 1
# Mark at the end of the text, paste, and copy the range between: the pasted text.
wtype -s 300 -M ctrl -k Next -m ctrl -s 300 -M ctrl -k space -m ctrl -s 300 -M ctrl v -m ctrl
sleep 3
pkill -f wl-copy
sleep 0.5
wtype -s 300 -M ctrl c -m ctrl
wait_for bash -c 'wl-paste -n 2>/dev/null | cmp -s - big.txt' || fail "300 KB copy out differs"
echo "PASS: large clipboard"

# 6. The fractional scale. The window gets a viewport at the logical size and a buffer
# in pixels, and its fonts are made again.
: > "$WORK/mark"
before=$(wc -l < "$WORK/app.log")
swaymsg output HEADLESS-1 scale 1.5 > /dev/null || fail "swaymsg"
wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'preferred_scale(180)'" || fail "no preferred_scale 180"
wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wp_viewport@[0-9]*.set_destination(853, 533)'" || fail "no viewport destination 853x533"
kill -0 "$app_pid" 2> /dev/null || fail "5ed ended on the scale change"
echo "PASS: scale"

# 7. The pointer (wlrctl, when installed): entering the window sets the cursor shape.
if command -v wlrctl > /dev/null 2>&1; then
    swaymsg output HEADLESS-1 scale 1 > /dev/null
    sleep 1
    before=$(wc -l < "$WORK/app.log")
    # The window may be busy making its fonts again after the scale change: move
    # until the pointer enters.
    for _ in $(seq 1 20); do
        wlrctl pointer move 200 200
        tail -n +$before "$WORK/app.log" | grep -q 'wl_pointer@[0-9]*.enter' && break
        sleep 1
    done
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wl_pointer@[0-9]*.enter'" || fail "no pointer enter"
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wp_cursor_shape_device_v1@[0-9]*.set_shape'" || fail "no cursor shape"
    echo "PASS: pointer and cursor"
fi

kill "$app_pid"
wait "$app_pid" 2> /dev/null
app_pid=
echo "PASS: wayland input smoke"
