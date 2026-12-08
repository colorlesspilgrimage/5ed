#!/bin/bash
# Wayland smoke test. It starts weston with the headless backend, runs the real
# 5ed with FIVEED_BACKEND=wayland and checks the protocol trace (WAYLAND_DEBUG):
# the toplevel gets its configure, 5ed acknowledges it and attaches a buffer, and it
# draws its own decorations (weston has none to give).
# Then it ends 5ed. Headless weston has no input device, so input is not tested here.
# Usage: scripts/smoke-wayland.sh <build-dir>
# The build dir must hold a 5ed built with -DFIVEED_WAYLAND=ON.
# It needs weston. Without weston, or with a 5ed that has no Wayland backend, it
# exits with status 77 (ctest reports a skipped test).
set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/smoke-wayland.sh <build-dir>"
    exit 1
fi

BUILD=$(cd -- "$1" && pwd)

if ! command -v weston > /dev/null 2>&1; then
    echo "SKIP: weston is not installed"
    exit 77
fi
if [ ! -x "$BUILD/5ed" ]; then
    echo "FAIL: $BUILD/5ed is not built"
    exit 1
fi
if ! grep -q -a "xdg_toplevel" "$BUILD/5ed"; then
    echo "SKIP: $BUILD/5ed is built without FIVEED_WAYLAND=ON"
    exit 77
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-wl-smoke.XXXXXX")
chmod 700 "$WORK"
weston_pid=
app_pid=
cleanup() {
    [ -n "$app_pid" ] && kill -9 "$app_pid" 2> /dev/null
    [ -n "$weston_pid" ] && kill "$weston_pid" 2> /dev/null
    wait 2> /dev/null
    rm -rf "$WORK"
}
trap cleanup EXIT

fail() {
    echo "FAIL: $1"
    [ -f "$WORK/weston.log" ] && tail -n 20 "$WORK/weston.log"
    [ -f "$WORK/app.log" ] && tail -n 20 "$WORK/app.log"
    exit 1
}

mkdir "$WORK/run" "$WORK/home"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
export HOME="$WORK/home"

weston --backend=headless --socket=wl-smoke --width=900 --height=700 --no-config > "$WORK/weston.log" 2>&1 &
weston_pid=$!
for _ in $(seq 1 50); do
    [ -S "$XDG_RUNTIME_DIR/wl-smoke" ] && break
    sleep 0.1
done
[ -S "$XDG_RUNTIME_DIR/wl-smoke" ] || fail "weston did not start"

cd "$BUILD" || exit 1
WAYLAND_DISPLAY=wl-smoke FIVEED_BACKEND=wayland WAYLAND_DEBUG=1 ./5ed -w 640 480 > "$WORK/app.log" 2>&1 &
app_pid=$!

ok=
for _ in $(seq 1 100); do
    if ! kill -0 "$app_pid" 2> /dev/null; then
        fail "5ed ended before it showed a window"
    fi
    if grep -q "xdg_surface@[0-9]*.ack_configure" "$WORK/app.log" \
        && grep -q "wl_surface@[0-9]*.attach(wl_buffer" "$WORK/app.log" \
        && grep -q "wl_surface@[0-9]*.commit" "$WORK/app.log"; then
        ok=1
        break
    fi
    sleep 0.1
done
[ -n "$ok" ] || fail "no configure, buffer attach and commit within 10 seconds"

# Weston has no decoration protocol, so the window draws its own: four subsurfaces.
decor=$(grep -c "wl_subcompositor@[0-9]*.get_subsurface" "$WORK/app.log")
[ "$decor" = 4 ] || fail "weston: expected 4 decoration subsurfaces, got $decor"

# The window stays up: a second later 5ed is still running.
sleep 1
kill -0 "$app_pid" 2> /dev/null || fail "5ed ended on its own"
if grep -q -a "5ed: fatal\|Segmentation\|AddressSanitizer\|runtime error" "$WORK/app.log"; then
    fail "5ed reported an error"
fi

kill "$app_pid"
wait "$app_pid" 2> /dev/null
app_pid=
echo "PASS: wayland smoke"
