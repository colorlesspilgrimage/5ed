#!/bin/bash
# Regression tests for scripts/check-docs.sh.
# Usage: scripts/test-check-docs.sh <source-root>
# Each test copies docs/, ship_files/, src/custom/5ed_command_list.h and the
# scripts to a scratch folder, changes the copy, and runs the check.
set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/test-check-docs.sh <source-root>"
    exit 1
fi

ROOT=$(cd "$1" && pwd)
fail=0
WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-test-docs.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

pass() {
    echo "PASS: $1"
}

fail_test() {
    echo "FAIL: $1"
    fail=1
}

new_tree() {
    rm -rf "$WORK/tree"
    mkdir -p "$WORK/tree/src/custom"
    cp -r "$ROOT/docs" "$ROOT/ship_files" "$ROOT/scripts" "$ROOT/README.md" "$WORK/tree/"
    cp "$ROOT/src/custom/5ed_command_list.h" "$WORK/tree/src/custom/"
    cp "$ROOT/src/custom/5ed_managed_ids.h" "$WORK/tree/src/custom/"
}

# expect_fail <name> <text>: the check must exit 1 and print <text> in a FAIL line.
expect_fail() {
    if "$WORK/tree/scripts/check-docs.sh" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
        fail_test "$1 (check passed)"
        cat "$WORK/out.txt"
    elif ! grep -q "^FAIL: .*$2" "$WORK/out.txt"; then
        fail_test "$1 (no FAIL line with $2)"
        cat "$WORK/out.txt"
    else
        pass "$1"
    fi
}

new_tree
if "$WORK/tree/scripts/check-docs.sh" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
    pass "clean tree passes"
else
    fail_test "clean tree passes"
    cat "$WORK/out.txt"
fi

new_tree
sed -i 's/"Control"/"Alt"/' "$WORK/tree/ship_files/bindings.5ed"
expect_fail "a changed binding makes docs/keys.md stale" "docs/keys.md is out of date"

new_tree
sed -i 's/^COMMAND(allow_mouse, false, ".*")/COMMAND(allow_mouse, false, "Another text.")/' "$WORK/tree/src/custom/5ed_command_list.h"
expect_fail "a changed description makes docs/commands.md stale" "docs/commands.md is out of date"

new_tree
sed -i '/^| `default_font_size`/d' "$WORK/tree/docs/config.md"
expect_fail "an undocumented config key" "config key default_font_size is not in docs/config.md"

new_tree
printf '\nRun `no_such_command` now.\n' >> "$WORK/tree/docs/using.md"
expect_fail "an unknown command name in a page" "no_such_command"

new_tree
printf '\nSee [more](nowhere.md).\n' >> "$WORK/tree/docs/using.md"
expect_fail "a broken link" "links to nowhere.md"

new_tree
rm "$WORK/tree/docs/projects.md"
expect_fail "a missing page" "docs/projects.md is missing"

exit "$fail"
