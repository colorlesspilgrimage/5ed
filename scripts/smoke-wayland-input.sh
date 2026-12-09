#!/bin/bash
# Wayland input smoke test. It starts sway with the headless backend, runs the real
# 5ed and drives it with a virtual keyboard (wtype) and
# the clipboard tools (wl-copy, wl-paste). It checks:
#   typed text and Control+S (keyboard, modifiers, save),
#   a dead key and the compose key (xkb compose),
#   the clipboard from another client into 5ed, and from 5ed to another client,
#   a 300 KB clipboard text both ways (pipes that do not take it at once),
#   the fractional scale: the viewport and the buffer size follow the scale,
#   a keyboard that goes away and comes back (each wtype is a new keyboard),
#   the pointer entering the window and the cursor shape, then the decorations (with wlpointer).
# Usage: scripts/smoke-wayland-input.sh <build-dir>
# The build dir must hold 5ed, and wlpointer for the pointer checks. It needs sway, wtype,
# wl-clipboard and swaymsg. Without them it exits with status 77 (ctest reports a skipped test).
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

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-wl-input.XXXXXX")
chmod 700 "$WORK"
sway_pid=
app_pid=
pointer_pid=
cleanup() {
    exec 7>&- 2> /dev/null
    [ -n "$pointer_pid" ] && kill "$pointer_pid" 2> /dev/null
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

# Waits until the program has used almost no CPU for 2 seconds in a row: it has
# finished the last change of the window. A sanitizer build needs a while.
wait_quiet() {
    quiet=0
    for _ in $(seq 1 90); do
        before_ticks=$(awk '{ print $14 + $15 }' "/proc/$1/stat" 2> /dev/null)
        sleep 1
        after_ticks=$(awk '{ print $14 + $15 }' "/proc/$1/stat" 2> /dev/null)
        [ -n "$before_ticks" ] && [ -n "$after_ticks" ] || return 1
        if [ $((after_ticks - before_ticks)) -le 2 ]; then
            quiet=$((quiet + 1))
            [ "$quiet" -ge 2 ] && return 0
        else
            quiet=0
        fi
    done
    return 0
}

mkdir "$WORK/run" "$WORK/home" "$WORK/files"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
export HOME="$WORK/home"
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK
# The leak check at the exit of a sanitizer build takes seconds; the editor keeps its models in globals.
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}
export UBSAN_OPTIONS=${UBSAN_OPTIONS:-print_stacktrace=1}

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
WAYLAND_DEBUG=1 "$BUILD/5ed" test.txt > "$WORK/app.log" 2>&1 &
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

# 7. The pointer: entering the window sets the cursor shape. The virtual pointer (wlpointer)
# stays until the end of the test. (The pointer of wlrctl is gone after each command, and a slow
# window, the sanitizer build, does not see it long enough to ask for it.)
if [ -x "$BUILD/wlpointer" ]; then
    swaymsg output HEADLESS-1 scale 1 > /dev/null
    wait_quiet "$app_pid"
    before=$(wc -l < "$WORK/app.log")
    mkfifo "$WORK/pointer.fifo"
    "$BUILD/wlpointer" < "$WORK/pointer.fifo" > "$WORK/pointer.log" 2>&1 &
    pointer_pid=$!
    exec 7> "$WORK/pointer.fifo"
    # The window may still be busy: move until the pointer enters.
    x=200
    for _ in $(seq 1 30); do
        printf 'move %d 200\nsleep 300\n' "$x" >&7
        x=$((x + 3))
        tail -n +$before "$WORK/app.log" | grep -q 'wl_pointer@[0-9]*.enter' && break
        sleep 1
    done
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wl_pointer@[0-9]*.enter'" || fail "no pointer enter"
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wp_cursor_shape_device_v1@[0-9]*.set_shape'" || fail "no cursor shape"
    echo "PASS: pointer and cursor"
fi

# Floats the window of 5ed at 100, 100 and waits until sway says so. The command names the window:
# without that it acts on the focused one, which on a slow (sanitizer) run is not yet the new
# window, and then the window stays tiled at the size of the output, where the close button is
# not where the test clicks.
place_window() {
    for _ in $(seq 1 30); do
        swaymsg '[app_id="5ed"] floating enable, resize set width 712 px height 540 px, move position 100 100' > /dev/null 2>&1
        # The window may keep another width (a maximize request leaves the client at the size the
        # compositor configured): win_width is what the tree says.
        win_width=$(swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -o '"rect":{"x":100,"y":100,"width":[0-9]*,' | tail -n 1 | grep -o '[0-9]*,$' | tr -d ,)
        [ -n "$win_width" ] && return 0
        sleep 1
    done
    # What sway has, for the log of a failure.
    swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -o '"app_id":"5ed".\{0,400\}' | head -n 3
    swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -o '"rect":{[^}]*}' | tail -n 4
    return 1
}

# 8. Decorations. Sway draws them (server side), so the window draws none. With
# FIVEED_DECORATIONS=client it draws its own: four subsurfaces, a drag of the title bar
# moves the window, a press on the border resizes it, a double click maximizes, and the
# close button ends the program. (A virtual pointer, wlpointer, from the build folder.)
grep -q "wl_subcompositor@[0-9]*.get_subsurface" "$WORK/app.log" && fail "server decorations: the window drew its own"
if [ -x "$BUILD/wlpointer" ]; then
    kill "$app_pid"
    wait "$app_pid" 2> /dev/null
    app_pid=
    swaymsg output HEADLESS-1 scale 1 > /dev/null
    wait_for bash -c '! swaymsg -t get_tree | grep -q "\"app_id\": \"5ed\""' || fail "the first window did not go away"
    FIVEED_DECORATIONS=client WAYLAND_DEBUG=1 "$BUILD/5ed" -w 700 500 test.txt > "$WORK/app2.log" 2>&1 &
    app_pid=$!
    for _ in $(seq 1 300); do
        [ "$(grep -c 'wl_subcompositor@[0-9]*.get_subsurface' "$WORK/app2.log")" = 4 ] && break
        kill -0 "$app_pid" 2> /dev/null || fail "5ed ended before it showed its decorations"
        sleep 0.1
    done
    [ "$(grep -c 'wl_subcompositor@[0-9]*.get_subsurface' "$WORK/app2.log")" = 4 ] || fail "no four decoration subsurfaces"
    # A floating window of 712 by 540 (the window and its border) at 100, 100. The window has to
    # be mapped for sway to move it, and a sanitizer build is slow to map it.
    wait_for bash -c 'swaymsg -t get_tree | grep -q "\"app_id\": \"5ed\""' || fail "the window did not appear in sway"
    place_window || fail "sway did not float the window at 100, 100"
    wait_quiet "$app_pid"
    seen() { grep -q "$1" "$WORK/app2.log"; }
    # The bar is at y 100 to 134. A press on it asks the compositor to move the window.
    printf 'move 400 117\nsleep 500\npress\nsleep 500\nrelease\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel@[0-9]*.move" || fail "title bar: no move request"
    # The left border is x 100 to 106 (the window has moved only if the compositor did it).
    printf 'move 103 400\nsleep 500\npress\nsleep 500\nrelease\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel@[0-9]*.resize(wl_seat@[0-9]*, [0-9]*, 4)" || fail "left border: no resize request"
    wait_for seen "set_shape([0-9]*, 25)" || fail "left border: no resize cursor"
    printf 'move 300 117\nsleep 700\nclick\nclick\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel@[0-9]*.set_maximized" || fail "double click: no maximize request"
    echo "PASS: decorations"
    # The close button is the last 42 pixels of the bar (the window is not tiled: 6 pixels of border).
    place_window || fail "sway did not keep the window at 100, 100"
    wait_quiet "$app_pid"
    # Try the click a few times: a slow window may not have the pointer yet (the first press can
    # only enter it).
    for attempt in 1 2 3 4 5; do
        printf 'move %d 117\nsleep 700\nmove %d 118\nsleep 300\nclick\nsleep 500\n' $((100 + win_width - 42)) $((102 + win_width - 42)) >&7
        for _ in $(seq 1 100); do
            kill -0 "$app_pid" 2> /dev/null || break
            sleep 0.1
        done
        kill -0 "$app_pid" 2> /dev/null || break
    done
    if kill -0 "$app_pid" 2> /dev/null; then
        swaymsg -t get_tree | grep -E '"(x|y|width|height)"' | tr -d ' \n'; echo
        grep -aE "wl_pointer@[0-9]*\.(enter|button)|xdg_toplevel@[0-9]*\.(configure|set_)" "$WORK/app2.log" | cut -c1-170 | tail -n 20
        fail "the close button did not end 5ed"
    fi
    app_pid=
    exec 7>&-
    kill "$pointer_pid" 2> /dev/null
    pointer_pid=
    echo "PASS: close button"
fi

[ -n "$app_pid" ] && kill "$app_pid"
wait "$app_pid" 2> /dev/null
app_pid=
echo "PASS: wayland input smoke"
