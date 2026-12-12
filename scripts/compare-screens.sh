#!/bin/bash
set -u

THEME_SCENES=
for theme_file in "$(dirname -- "$0")"/../ship_files/themes/theme-*.5ed; do
    theme_name=$(basename -- "$theme_file" .5ed)
    THEME_SCENES="$THEME_SCENES th-${theme_name#theme-}"
done
SCENES=${FIVEED_SCENES:-"cpp lister split theme build open opennew new wrap unwrap jump jumpns jumpfirst undoall redoall$THEME_SCENES"}
SCREEN=1600x1000
WIN_W=800
WIN_H=600

SELF=$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")
ROOT=$(cd -- "$(dirname -- "$SELF")/.." && pwd)

if [ "${1:-}" = "--inner" ]; then
    BUILD=$2
    KEYS=$3
    SCENE=$4
    PNG=$5
    WORK=$6
    pid=
    sway_pid=
    cleanup() {
        if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
            kill -9 "$pid" 2> /dev/null
            wait "$pid" 2> /dev/null
        fi
        if [ -n "$sway_pid" ]; then
            kill "$sway_pid" 2> /dev/null
            wait "$sway_pid" 2> /dev/null
        fi
    }
    trap cleanup EXIT
    fail() {
        echo "FAIL: $SCENE: $1"
        echo "---- 5ed output ----"
        cat "$WORK/5ed.log" 2> /dev/null
        exit 1
    }

    rm -rf "$WORK"
    mkdir -p "$WORK/config" "$WORK/data" "$WORK/files"
    cp "$ROOT/scripts/screens/sample.cpp" "$ROOT/scripts/screens/sample.h" "$WORK/files/"
    printf '#!/bin/sh\necho build output line one\necho build output line two\n' > "$WORK/files/build.sh"
    chmod +x "$WORK/files/build.sh"
    {
        for n in 1 2 3; do
            printf 'line %s: the quick brown fox jumps over the lazy dog and keeps running past the right edge of the panel until it wraps more than once %s\n' "$n" "$n"
        done
        printf 'nospace_'; for _ in $(seq 1 30); do printf 'abcdefgh'; done; printf '\n'
        printf '\tindented\twith\ttabs and a long tail of words that should wrap at the panel edge too\n'
    } > "$WORK/files/long.txt"
    {
        printf 'int\nfunc(int a){\n    if (a > 0){\n'
        printf '        return(some_function_name(a, a + 1, a + 2, a + 3, a + 4, a + 5, a + 6, a + 7, a + 8, a + 9));\n'
        printf '    }\n    return(0);\n}\n'
    } > "$WORK/files/long.cpp"
    export XDG_CONFIG_HOME=$WORK/config
    export XDG_DATA_HOME=$WORK/data
    export HOME=$WORK
    export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}

    mkdir "$WORK/run"
    chmod 700 "$WORK/run"
    export XDG_RUNTIME_DIR="$WORK/run"
    unset WAYLAND_DISPLAY DISPLAY SWAYSOCK
    cat > "$WORK/sway.conf" << CONF
default_border none
output HEADLESS-1 resolution $SCREEN
for_window [app_id="io.github.colorlesspilgrimage.FiveEd"] floating enable, move position 0 0
CONF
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
    [ -n "${WAYLAND_DISPLAY:-}" ] && [ -n "$SWAYSOCK" ] || fail "sway did not start"
    KEYS="$KEYS -o $SCREEN"

    cpu_ticks() {
        awk '{ print $14 + $15 }' "/proc/$pid/stat" 2> /dev/null
    }
    wait_idle() {
        quiet=0
        for _ in $(seq 1 90); do
            before=$(cpu_ticks)
            sleep 1
            after=$(cpu_ticks)
            if [ -z "$before" ] || [ -z "$after" ]; then
                fail "5ed ended"
            fi
            if [ $((after - before)) -le 2 ]; then
                quiet=$((quiet + 1))
                if [ "$quiet" -ge 2 ]; then
                    return 0
                fi
            else
                quiet=0
            fi
        done
        fail "5ed did not become idle"
    }
    keys() {
        $KEYS "$@" || fail "wl_keys $*"
        wait_idle
    }

    mkdir -p "$WORK/bin"
    cp "$BUILD/5ed" "$WORK/bin/5ed" || fail "cannot copy $BUILD/5ed"
    for entry in "$ROOT"/ship_files/*; do
        name=$(basename -- "$entry")
        if [ -e "$BUILD/$name" ]; then
            cp -r "$BUILD/$name" "$WORK/bin/$name"
        fi
    done

    # Compare the same static frame and let animated themes reach idle.
    if [ -d "$WORK/bin/themes" ]; then
        sed -i -E "s/^style_shader_fps = [0-9]+;/style_shader_fps = 0;/" "$WORK"/bin/themes/*.5ed
    fi

    start_file=sample.cpp
    if [ "$SCENE" = wrap ] || [ "$SCENE" = unwrap ]; then
        start_file=long.txt
    fi
    (cd "$WORK/files" && exec "$WORK/bin/5ed" -w "$WIN_W" "$WIN_H" "$start_file") > "$WORK/5ed.log" 2>&1 &
    pid=$!
    for _ in $(seq 1 600); do
        swaymsg -t get_tree 2> /dev/null | grep -q '"app_id": "io.github.colorlesspilgrimage.FiveEd"' && break
        sleep 0.1
    done
    swaymsg -t get_tree 2> /dev/null | grep -q '"app_id": "io.github.colorlesspilgrimage.FiveEd"' || fail "the 5ed window did not appear"
    wait_idle
    $KEYS mouse:move:1000,700 || fail "wl_keys mouse"

    case "$SCENE" in
        cpp)
            ;;
        lister)
            keys alt+x
            ;;
        split)
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:sample.h Return
            ;;
        theme)
            keys alt+x type:theme_lister Return
            keys type:twilight Return
            ;;
        th-*)
            keys alt+x type:theme_lister Return
            keys "type:theme-${SCENE#th-}" Return
            ;;
        build)
            keys alt+m
            ;;
        open)
            keys ctrl+o type:sam
            ;;
        opennew)
            keys ctrl+o type:made.txt Return
            keys "type:new text"
            ;;
        new)
            keys ctrl+n type:other.txt Return
            keys alt+x type:interactive_open Return
            keys type:sample.h Return
            ;;
        wrap)
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:long.cpp Return
            ;;
        unwrap)
            keys alt+x type:toggle_line_wrap Return
            ;;
        jump)
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+n
            keys alt+n
            keys alt+n
            keys alt+shift+n
            ;;
        jumpns)
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_prev_jump_no_skips Return
            ;;
        jumpfirst)
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+n
            keys alt+n
            keys alt+shift+m
            ;;
        undoall)
            keys type:aa
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:sample.h Return
            keys type:bb
            keys alt+x type:undo_all_buffers Return
            keys alt+x type:undo_all_buffers Return
            keys alt+x type:redo_all_buffers Return
            ;;
        redoall)
            keys type:aa
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:sample.h Return
            keys type:bb
            for _ in 1 2 3 4; do
                keys alt+x type:undo_all_buffers Return
            done
            for _ in 1 2 3; do
                keys alt+x type:redo_all_buffers Return
            done
            ;;
        *)
            fail "unknown scene"
            ;;
    esac

    keys Shift_L
    if ! kill -0 "$pid" 2> /dev/null; then
        fail "5ed ended during the scene"
    fi
    grim -g "0,0 ${WIN_W}x${WIN_H}" "$PNG" || fail "grim"
    exit 0
fi

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
    echo "FAIL: usage scripts/compare-screens.sh <old-build-dir> <new-build-dir> [out-dir]"
    exit 1
fi
OLD=$(cd -- "$1" && pwd) || exit 1
NEW=$(cd -- "$2" && pwd) || exit 1
OUT=${3:-${TMPDIR:-/tmp}/5ed-screens}
mkdir -p "$OUT" || exit 1
OUT=$(cd -- "$OUT" && pwd)

for tool in sway swaymsg grim compare; do
    if ! command -v "$tool" > /dev/null 2>&1; then
        echo "FAIL: $tool is not installed"
        exit 1
    fi
done
for build in "$OLD" "$NEW"; do
    if [ ! -x "$build/5ed" ]; then
        echo "FAIL: $build/5ed is not built"
        exit 1
    fi
done
KEYS=$NEW/wl_keys
if [ ! -x "$KEYS" ]; then
    KEYS=$OLD/wl_keys
fi
if [ ! -x "$KEYS" ]; then
    echo "FAIL: no wl_keys in $NEW or $OLD (cmake --build <dir> --target build-tests)"
    exit 1
fi

fail=0
for scene in $SCENES; do
    rm -f "$OUT/$scene-old.png" "$OUT/$scene-new.png" "$OUT/$scene-diff.png"
    ok=1
    for side in old new; do
        if [ "$side" = old ]; then build=$OLD; else build=$NEW; fi
        if ! "$SELF" --inner "$build" "$KEYS" "$scene" "$OUT/$scene-$side.png" "$OUT/work" \
                > "$OUT/$scene-$side.log" 2>&1; then
            echo "FAIL: $scene: the $side run failed"
            cat "$OUT/$scene-$side.log"
            ok=0
        fi
    done
    if [ "$ok" -eq 1 ]; then
        pixels=$(compare -metric AE "$OUT/$scene-old.png" "$OUT/$scene-new.png" "$OUT/$scene-diff.png" 2>&1)
        status=$?
        if [ "$status" -eq 0 ]; then
            echo "PASS: $scene"
            rm -f "$OUT/$scene-diff.png"
        elif [ "$status" -eq 1 ]; then
            echo "FAIL: $scene: $pixels pixels differ (see $OUT/$scene-diff.png)"
            ok=0
        else
            echo "FAIL: $scene: compare failed: $pixels"
            ok=0
        fi
    fi
    if [ "$ok" -eq 0 ]; then
        fail=1
    fi
done
rm -rf "$OUT/work"
echo "Screenshots: $OUT"
exit "$fail"
