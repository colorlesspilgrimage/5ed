#!/bin/bash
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
clipboard_pid=
stop_clipboard() {
    if [ -n "$clipboard_pid" ]; then
        kill "$clipboard_pid" 2> /dev/null
        wait "$clipboard_pid" 2> /dev/null
        clipboard_pid=
    fi
}

cleanup() {
    exec 7>&- 2> /dev/null
    [ -n "$pointer_pid" ] && kill "$pointer_pid" 2> /dev/null
    [ -n "$app_pid" ] && kill -9 "$app_pid" 2> /dev/null
    stop_clipboard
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

wait_for() {
    for _ in $(seq 1 100); do
        if "$@" > /dev/null 2>&1; then
            return 0
        fi
        sleep 0.1
    done
    return 1
}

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

# wtype makes a new virtual keyboard each run and drops it when it ends. The
# seat gains a keyboard, 5ed binds it, and only then can 5ed get keys. Under
# ASan a frame with the 300 KB line takes about half a second, longer than
# wtype's first delay, so keys sent before 5ed bound the keyboard were lost
# (the "300 KB copy out differs" failure: the Control+C never arrived). Hold wtype on an empty stdin
# until 5ed has the new keyboard, then let it type.
keys() {
    local enters
    enters=$(grep -ac 'wl_keyboard[@#][0-9]*\.enter(' "$WORK/app.log")
    rm -f "$WORK/keys.fifo"
    mkfifo "$WORK/keys.fifo"
    wtype - "$@" < "$WORK/keys.fifo" &
    local keys_pid=$!
    exec 8> "$WORK/keys.fifo"
    local bound=0
    for _ in $(seq 1 300); do
        if [ "$(grep -ac 'wl_keyboard[@#][0-9]*\.enter(' "$WORK/app.log")" -gt "$enters" ]; then
            bound=1
            break
        fi
        sleep 0.1
    done
    exec 8>&-
    wait "$keys_pid"
    rm -f "$WORK/keys.fifo"
    [ "$bound" = 1 ] || fail "5ed did not get wtype's keyboard"
}

mkdir "$WORK/run" "$WORK/home" "$WORK/files"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
export HOME="$WORK/home"
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}
export UBSAN_OPTIONS=${UBSAN_OPTIONS:-print_stacktrace=1}

# Navy animates its background at 24 frames a second, so with it 5ed never goes
# idle and each wait_quiet below would run its full 90 seconds, which pushes the
# test past ctest's 300 second limit under ASan. The shipped default (command
# deck) does not animate; keep a still copy of Navy anyway, as gui-smoke does,
# so a config that picks Navy cannot bring the timeout back.
export XDG_CONFIG_HOME="$WORK/config"
mkdir -p "$XDG_CONFIG_HOME/5ed/themes"
sed 's/^style_shader_fps = .*/style_shader_fps = 0;/' "$BUILD/themes/theme-navy.5ed" > "$XDG_CONFIG_HOME/5ed/themes/theme-navy.5ed"
cp -r "$BUILD/themes/theme-navy" "$XDG_CONFIG_HOME/5ed/themes/"
grep -q '^style_shader_fps = 0;' "$XDG_CONFIG_HOME/5ed/themes/theme-navy.5ed" || fail "could not turn off Navy's animation"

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
for _ in $(seq 1 300); do
    grep -q "wl_surface[@#][0-9]*\.attach(wl_buffer" "$WORK/app.log" && break
    kill -0 "$app_pid" 2> /dev/null || fail "5ed ended before it showed a window"
    sleep 0.1
done
grep -q "wl_surface[@#][0-9]*\.attach(wl_buffer" "$WORK/app.log" || fail "5ed showed no window"
sleep 1

save_and_read() {
    rm -f test.txt
    keys -s 300 -M ctrl s -m ctrl
    wait_for test -f test.txt || return 1
    sleep 0.5
    cat test.txt
}

keys -s 300 "hello wayland"
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello wayland" ] || fail "typed text: got '$got'"
echo "PASS: keyboard"

keys -s 300 -k dead_acute -s 200 -k a -s 200 -k Multi_key -s 200 -k o -s 200 -k c
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello waylandá©" ] || fail "compose: got '$got'"
echo "PASS: compose"

printf 'from-outside' | wl-copy --foreground &
clipboard_pid=$!
sleep 1
keys -s 300 -M ctrl v -m ctrl
got=$(save_and_read) || fail "Control+S did not save"
[ "$got" = "hello waylandá©from-outside" ] || fail "paste: got '$got'"
echo "PASS: clipboard in"

stop_clipboard
sleep 0.5
keys -s 300 -M ctrl -k Prior -m ctrl -s 300 -M ctrl -k space -m ctrl -s 300 -M ctrl -k Next -m ctrl -s 300 -M ctrl c -m ctrl
wait_for bash -c '[ "$(wl-paste -n 2>/dev/null)" = "hello waylandá©from-outside" ]' || fail "copy: wl-paste got '$(wl-paste -n 2>&1)'"
echo "PASS: clipboard out"

python3 -c "
import random
random.seed(1)
print(''.join(random.choice('abcdefgh ') for _ in range(300000)), end='')" > big.txt
wl-copy --foreground < big.txt &
clipboard_pid=$!
sleep 1
keys -s 300 -M ctrl -k Next -m ctrl -s 300 -M ctrl -k space -m ctrl -s 300 -M ctrl v -m ctrl
# The paste reads from wl-copy while it runs, and a slow build (ASan) can take
# longer than a fixed wait. Keep wl-copy alive until the saved buffer holds it.
pasted=0
for _ in $(seq 1 30); do
    sleep 1
    size=$(save_and_read | wc -c)
    if [ "$size" -ge 300000 ]; then
        pasted=1
        break
    fi
done
[ "$pasted" = 1 ] || fail "300 KB paste: the buffer holds $size bytes"
stop_clipboard
sleep 0.5
keys -s 300 -M ctrl c -m ctrl
copied=0
for _ in $(seq 1 30); do
    if wl-paste -n 2>/dev/null | cmp -s - big.txt; then
        copied=1
        break
    fi
    sleep 1
done
[ "$copied" = 1 ] || fail "300 KB copy out differs"
echo "PASS: large clipboard"

: > "$WORK/mark"
before=$(wc -l < "$WORK/app.log")
swaymsg output HEADLESS-1 scale 1.5 > /dev/null || fail "swaymsg"
wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'preferred_scale(180)'" || fail "no preferred_scale 180"
wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wp_viewport[@#][0-9]*\.set_destination(853, 533)'" || fail "no viewport destination 853x533"
kill -0 "$app_pid" 2> /dev/null || fail "5ed ended on the scale change"
echo "PASS: scale"

if [ -x "$BUILD/wlpointer" ]; then
    swaymsg output HEADLESS-1 scale 1 > /dev/null
    wait_quiet "$app_pid"
    before=$(wc -l < "$WORK/app.log")
    mkfifo "$WORK/pointer.fifo"
    "$BUILD/wlpointer" < "$WORK/pointer.fifo" > "$WORK/pointer.log" 2>&1 &
    pointer_pid=$!
    exec 7> "$WORK/pointer.fifo"
    x=200
    for _ in $(seq 1 30); do
        printf 'move %d 200\nsleep 300\n' "$x" >&7
        x=$((x + 3))
        tail -n +$before "$WORK/app.log" | grep -q 'wl_pointer[@#][0-9]*\.enter' && break
        sleep 1
    done
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wl_pointer[@#][0-9]*\.enter'" || fail "no pointer enter"
    wait_for bash -c "tail -n +$before '$WORK/app.log' | grep -q 'wp_cursor_shape_device_v1[@#][0-9]*\.set_shape'" || fail "no cursor shape"
    echo "PASS: pointer and cursor"
fi

# After the double click asks for a maximize, sway can send the window back to
# 1280x800 after it was resized, so a rect at 100, 100 is not enough: wait
# until the window is at 100, 100 with the asked width and stays there.
window_placed() {
    swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -q '"rect":{"x":100,"y":100,"width":712,'
}

place_window() {
    win_width=712
    for _ in $(seq 1 30); do
        swaymsg '[app_id="io.github.colorlesspilgrimage.FiveEd"] floating enable, resize set width 712 px height 540 px, move position 100 100' > /dev/null 2>&1
        sleep 0.5
        if window_placed; then
            sleep 1
            window_placed && return 0
        fi
        sleep 0.5
    done
    swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -o '"app_id":"io.github.colorlesspilgrimage.FiveEd".\{0,400\}' | head -n 3
    swaymsg -t get_tree 2> /dev/null | tr -d ' \n' | grep -o '"rect":{[^}]*}' | tail -n 4
    return 1
}

grep -q "wl_subcompositor[@#][0-9]*\.get_subsurface" "$WORK/app.log" && fail "server decorations: the window drew its own"
if [ -x "$BUILD/wlpointer" ]; then
    kill "$app_pid"
    wait "$app_pid" 2> /dev/null
    app_pid=
    swaymsg output HEADLESS-1 scale 1 > /dev/null
    wait_for bash -c '! swaymsg -t get_tree | grep -q "\"app_id\": \"io.github.colorlesspilgrimage.FiveEd\""' || fail "the first window did not go away"
    FIVEED_DECORATIONS=client WAYLAND_DEBUG=1 "$BUILD/5ed" -w 700 500 test.txt > "$WORK/app2.log" 2>&1 &
    app_pid=$!
    for _ in $(seq 1 300); do
        [ "$(grep -c 'wl_subcompositor[@#][0-9]*\.get_subsurface' "$WORK/app2.log")" = 4 ] && break
        kill -0 "$app_pid" 2> /dev/null || fail "5ed ended before it showed its decorations"
        sleep 0.1
    done
    [ "$(grep -c 'wl_subcompositor[@#][0-9]*\.get_subsurface' "$WORK/app2.log")" = 4 ] || fail "no four decoration subsurfaces"
    wait_for bash -c 'swaymsg -t get_tree | grep -q "\"app_id\": \"io.github.colorlesspilgrimage.FiveEd\""' || fail "the window did not appear in sway"
    place_window || fail "sway did not float the window at 100, 100"
    wait_quiet "$app_pid"
    seen() { grep -q "$1" "$WORK/app2.log"; }
    printf 'move 400 117\nsleep 500\npress\nsleep 500\nrelease\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel[@#][0-9]*\.move" || fail "title bar: no move request"
    printf 'move 103 400\nsleep 500\npress\nsleep 500\nrelease\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel[@#][0-9]*\.resize(wl_seat[@#][0-9]*, [0-9]*, 4)" || fail "left border: no resize request"
    wait_for seen "set_shape([0-9]*, 25)" || fail "left border: no resize cursor"
    printf 'move 300 117\nsleep 700\nclick\nclick\nsleep 500\n' >&7
    wait_for seen "xdg_toplevel[@#][0-9]*\.set_maximized" || fail "double click: no maximize request"
    echo "PASS: decorations"
    for attempt in 1 2 3 4 5; do
        place_window || fail "sway did not keep the window at 100, 100"
        wait_quiet "$app_pid"
        printf 'move %d 117\nsleep 700\nmove %d 118\nsleep 300\nclick\nsleep 500\n' $((100 + win_width - 42)) $((102 + win_width - 42)) >&7
        for _ in $(seq 1 100); do
            kill -0 "$app_pid" 2> /dev/null || break
            sleep 0.1
        done
        kill -0 "$app_pid" 2> /dev/null || break
    done
    if kill -0 "$app_pid" 2> /dev/null; then
        swaymsg -t get_tree | grep -E '"(x|y|width|height)"' | tr -d ' \n'; echo
        grep -aE "wl_pointer[@#][0-9]*\.(enter|button)|xdg_toplevel[@#][0-9]*\.(configure|set_)" "$WORK/app2.log" | cut -c1-170 | tail -n 20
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
