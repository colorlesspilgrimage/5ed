#!/bin/bash
# Golden screens: runs two 5ed builds through the same fixed scenes in Xvfb,
# takes a screenshot of each scene and compares the pixels exactly.
# Usage: scripts/compare-screens.sh <old-build-dir> <new-build-dir> [out-dir]
# Each build dir must hold 5ed and its ship_files (a normal build does). Each
# run copies them to one fixed folder first, so paths on screen match. The keys are sent with
# xtest_keys from <new-build-dir> (or <old-build-dir>); build it with
# cmake --build <dir> --target build-tests.
# The screenshots go to <out-dir> (default ${TMPDIR:-/tmp}/5ed-screens):
# <scene>-old.png, <scene>-new.png and <scene>-diff.png for a scene that differs.
# Needs xvfb-run and ImageMagick (import, compare).
# A local tool: pixels differ between machines (Mesa, FreeType), so CI does not
# run it. Compare a baseline build with a candidate build on one machine.
# Running it with the same build twice must print PASS for every scene.
# Scenes: cpp, lister, split, theme, build, open and opennew (Ctrl+O), new
# (Ctrl+N and interactive_open), wrap and unwrap (line wrap and
# toggle_line_wrap), jump, jumpns and jumpfirst (list_all_locations and the
# goto_*_jump commands), undoall and redoall (undo_all_buffers and
# redo_all_buffers after edits in two buffers).
set -u

# FIVEED_SCENES="a b" runs only those scenes.
SCENES=${FIVEED_SCENES:-"cpp lister split theme build open opennew new wrap unwrap jump jumpns jumpfirst undoall redoall"}
SCREEN=1600x1000x24
# The window is 800x600 at 0,0. The pointer starts at the screen centre
# (800,500), outside the window, so no hover effect is drawn.
WIN_W=800
WIN_H=600

SELF=$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")
ROOT=$(cd -- "$(dirname -- "$SELF")/.." && pwd)

# ---------------------------------------------------------------------------
# Inner mode: one scene of one build, inside xvfb-run.
# compare-screens.sh --inner <build-dir> <xtest_keys> <scene> <png> <work-dir>
if [ "${1:-}" = "--inner" ]; then
    BUILD=$2
    KEYS=$3
    SCENE=$4
    PNG=$5
    WORK=$6
    pid=
    cleanup() {
        if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
            kill -9 "$pid" 2> /dev/null
            wait "$pid" 2> /dev/null
        fi
    }
    trap cleanup EXIT
    fail() {
        echo "FAIL: $SCENE: $1"
        echo "---- 5ed output ----"
        cat "$WORK/5ed.log" 2> /dev/null
        exit 1
    }

    # The same absolute paths for every build, so file bars and listers match.
    rm -rf "$WORK"
    mkdir -p "$WORK/config" "$WORK/data" "$WORK/files"
    cp "$ROOT/scripts/screens/sample.cpp" "$ROOT/scripts/screens/sample.h" "$WORK/files/"
    printf '#!/bin/sh\necho build output line one\necho build output line two\n' > "$WORK/files/build.sh"
    chmod +x "$WORK/files/build.sh"
    # Long lines for the wrap scene: words, a long run without spaces, tabs.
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

    cpu_ticks() {
        awk '{ print $14 + $15 }' "/proc/$pid/stat" 2> /dev/null
    }
    # Waits until 5ed used almost no CPU for 2 s in a row (see smoke-gui.sh).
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
        "$KEYS" "$@" || fail "xtest_keys $*"
        wait_idle
    }

    # Run a copy of the build from one fixed folder: 5ed prints the path of its
    # bindings.5ed (beside the binary) in *messages*, which is on screen.
    mkdir -p "$WORK/bin"
    cp "$BUILD/5ed" "$WORK/bin/5ed" || fail "cannot copy $BUILD/5ed"
    for entry in "$ROOT"/ship_files/*; do
        name=$(basename -- "$entry")
        if [ -e "$BUILD/$name" ]; then
            cp -r "$BUILD/$name" "$WORK/bin/$name"
        fi
    done

    start_file=sample.cpp
    if [ "$SCENE" = wrap ] || [ "$SCENE" = unwrap ]; then
        start_file=long.txt
    fi
    (cd "$WORK/files" && exec "$WORK/bin/5ed" -w "$WIN_W" "$WIN_H" "$start_file") > "$WORK/5ed.log" 2>&1 &
    pid=$!
    "$KEYS" wait-window || fail "the 5ed window did not appear"
    wait_idle

    case "$SCENE" in
        cpp)
            # The C++ sample with syntax highlighting, cursor at the start.
            ;;
        lister)
            # The command lister (Alt+x) with its full list.
            keys alt+x
            ;;
        split)
            # A vertical split. The new panel shows sample.h.
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:sample.h Return
            ;;
        theme)
            # Switch the theme with the theme lister.
            keys alt+x type:theme_lister Return
            keys type:twilight Return
            ;;
        build)
            # Alt+m: build_in_build_panel runs build.sh into the footer panel.
            keys alt+m
            ;;
        open)
            # Ctrl+O: interactive_open_or_new with a typed partial path.
            keys ctrl+o type:sam
            ;;
        opennew)
            # Ctrl+O with a name that does not exist makes a new buffer.
            keys ctrl+o type:made.txt Return
            keys "type:new text"
            ;;
        new)
            # Ctrl+N: interactive_new, then interactive_open (Alt+x).
            keys ctrl+n type:other.txt Return
            keys alt+x type:interactive_open Return
            keys type:sample.h Return
            ;;
        wrap)
            # A text file with long lines wraps by default. A code file in a
            # new panel wraps with virtual indentation.
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:long.cpp Return
            ;;
        unwrap)
            # toggle_line_wrap on the wrapped text file.
            keys alt+x type:toggle_line_wrap Return
            ;;
        jump)
            # list_all_locations (Ctrl+Shift+F). Return jumps to the result at
            # the cursor and locks the jump buffer. Then goto_next_jump (Alt+N)
            # three times and goto_prev_jump (Alt+Shift+N) once.
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+n
            keys alt+n
            keys alt+n
            keys alt+shift+n
            ;;
        jumpns)
            # The same with goto_next_jump_no_skips and goto_prev_jump_no_skips.
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_next_jump_no_skips Return
            keys alt+x type:goto_prev_jump_no_skips Return
            ;;
        jumpfirst)
            # goto_first_jump (Alt+Shift+M) after two goto_next_jump.
            keys ctrl+shift+f type:int Return
            keys Return
            keys alt+n
            keys alt+n
            keys alt+shift+m
            ;;
        undoall)
            # Edits in sample.cpp and in sample.h (new panel), then
            # undo_all_buffers twice and redo_all_buffers once.
            keys type:aa
            keys alt+x type:open_panel_vsplit Return
            keys ctrl+o type:sample.h Return
            keys type:bb
            keys alt+x type:undo_all_buffers Return
            keys alt+x type:undo_all_buffers Return
            keys alt+x type:redo_all_buffers Return
            ;;
        redoall)
            # The same edits, undo_all_buffers four times, then
            # redo_all_buffers three times.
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

    # 5ed draws a frame only after an event. The lexer and the code-file
    # settings finish on another thread after the frame that shows a newly
    # opened file, so that frame can be stale. A Shift press has no binding and
    # changes nothing, but makes 5ed draw the finished state.
    keys Shift_L
    if ! kill -0 "$pid" 2> /dev/null; then
        fail "5ed ended during the scene"
    fi
    import -window root -crop "${WIN_W}x${WIN_H}+0+0" +repage "$PNG" || fail "import"
    exit 0
fi

# ---------------------------------------------------------------------------
# Outer mode.
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
    echo "FAIL: usage scripts/compare-screens.sh <old-build-dir> <new-build-dir> [out-dir]"
    exit 1
fi
OLD=$(cd -- "$1" && pwd) || exit 1
NEW=$(cd -- "$2" && pwd) || exit 1
OUT=${3:-${TMPDIR:-/tmp}/5ed-screens}
mkdir -p "$OUT" || exit 1
OUT=$(cd -- "$OUT" && pwd)

for tool in xvfb-run import compare; do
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
KEYS=$NEW/xtest_keys
if [ ! -x "$KEYS" ]; then
    KEYS=$OLD/xtest_keys
fi
if [ ! -x "$KEYS" ]; then
    echo "FAIL: no xtest_keys in $NEW or $OLD (cmake --build <dir> --target build-tests)"
    exit 1
fi

fail=0
for scene in $SCENES; do
    rm -f "$OUT/$scene-old.png" "$OUT/$scene-new.png" "$OUT/$scene-diff.png"
    ok=1
    for side in old new; do
        if [ "$side" = old ]; then build=$OLD; else build=$NEW; fi
        if ! xvfb-run -a -s "-screen 0 $SCREEN" \
                "$SELF" --inner "$build" "$KEYS" "$scene" "$OUT/$scene-$side.png" "$OUT/work" \
                > "$OUT/$scene-$side.log" 2>&1; then
            echo "FAIL: $scene: the $side run failed"
            cat "$OUT/$scene-$side.log"
            ok=0
        fi
    done
    if [ "$ok" -eq 1 ]; then
        # compare prints the number of different pixels on stderr.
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
