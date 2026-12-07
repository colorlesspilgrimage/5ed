#!/bin/bash
# Golden test of the shipped bindings, config, themes and project file.
# test_golden loads them with the real loaders and writes text dumps. Each dump
# must equal its frozen copy in src/custom/tests/golden/.
# Usage: scripts/test-golden.sh <source-root> <build-dir>
# After a wanted change, refresh the frozen copies with
#   FIVEED_GOLDEN_UPDATE=1 scripts/test-golden.sh <source-root> <build-dir>
# and review the diff before you commit it.
set -u

if [ "$#" -ne 2 ]; then
    echo "FAIL: usage scripts/test-golden.sh <source-root> <build-dir>"
    exit 1
fi

ROOT=$(cd -- "$1" && pwd)
BUILD=$(cd -- "$2" && pwd)
GOLDEN=$ROOT/src/custom/tests/golden
WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-golden.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

if [ ! -x "$BUILD/test_golden" ]; then
    echo "FAIL: $BUILD/test_golden is not built (cmake --build <dir> --target build-tests)"
    exit 1
fi

fail=0
if ! "$BUILD/test_golden" "$ROOT" "$WORK"; then
    fail=1
fi

for name in bindings.txt bindings-builtin.txt config.txt themes.txt project.txt; do
    if [ ! -f "$WORK/$name" ]; then
        echo "FAIL: test_golden wrote no $name"
        fail=1
        continue
    fi
    if [ -n "${FIVEED_GOLDEN_UPDATE:-}" ]; then
        cp "$WORK/$name" "$GOLDEN/$name"
        echo "UPDATED: $GOLDEN/$name"
    elif diff -u "$GOLDEN/$name" "$WORK/$name" > "$WORK/$name.diff"; then
        echo "PASS: $name equals the golden copy"
    else
        echo "FAIL: $name differs from $GOLDEN/$name"
        head -n 60 "$WORK/$name.diff"
        fail=1
    fi
done

if [ -n "${FIVEED_GOLDEN_UPDATE:-}" ]; then
    exit "$fail"
fi

# The test must see a change. Each case copies the input files, changes one
# value and expects a FAIL line that contains the given text.
# mutant <label> <file> <sed expression> <expected text>
mutant() {
    rm -rf "$WORK/m" "$WORK/m-out"
    mkdir -p "$WORK/m" "$WORK/m-out"
    cp -r "$ROOT/ship_files" "$WORK/m/ship_files"
    cp "$ROOT/project.5ed" "$WORK/m/project.5ed"
    sed -i -e "$3" "$WORK/m/$2"
    if cmp -s "$ROOT/$2" "$WORK/m/$2"; then
        echo "FAIL: detects $1 (the sed expression changed nothing)"
        fail=1
        return
    fi
    "$BUILD/test_golden" "$WORK/m" "$WORK/m-out" > "$WORK/m-log.txt" 2>&1
    for name in bindings.txt bindings-builtin.txt config.txt themes.txt project.txt; do
        if ! diff -u "$GOLDEN/$name" "$WORK/m-out/$name" >> "$WORK/m-log.txt" 2>&1; then
            echo "FAIL: $name differs" >> "$WORK/m-log.txt"
        fi
    done
    if grep -q "^FAIL: .*$4" "$WORK/m-log.txt"; then
        echo "PASS: detects $1"
    else
        echo "FAIL: detects $1 (no FAIL line with $4)"
        cat "$WORK/m-log.txt"
        fail=1
    fi
}

mutant "a changed theme color" ship_files/themes/theme-5ed.5ed \
    's/^defcolor_keyword = 0xFFD08F20;/defcolor_keyword = 0xFFD08F21;/' "themes.txt differs"
mutant "a removed binding" ship_files/bindings.5ed \
    '/"undo",/d' "bindings.txt differs"
mutant "an unknown command in a binding" ship_files/bindings.5ed \
    's/{ "undo",/{ "undo_gone",/' "unknown command"
mutant "a changed config value" ship_files/config.5ed \
    's/^indent_width = 4;/indent_width = 8;/' "config.txt differs"
mutant "a config parse error" ship_files/config.5ed \
    's/^indent_width = 4;/indent_width = ;/' "parse errors in config.5ed"
mutant "a changed project field" project.5ed \
    's/.footer_panel = false,/.footer_panel = true,/' "project.txt differs"
exit "$fail"
