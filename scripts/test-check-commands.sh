#!/bin/bash
set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/test-check-commands.sh <source-root>"
    exit 1
fi

ROOT=$(cd "$1" && pwd)
CHECK=$ROOT/scripts/check-commands.sh
LIST=src/custom/5ed_command_list.h
fail=0
WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-test-commands.XXXXXX")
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
    mkdir "$WORK/tree"
    cp -r "$ROOT/src" "$WORK/tree/src"
}

expect_fail() {
    if "$CHECK" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
        fail_test "$1 (check passed)"
        cat "$WORK/out.txt"
    elif ! grep -q "^FAIL: .*$2" "$WORK/out.txt"; then
        fail_test "$1 (no FAIL line with $2)"
        cat "$WORK/out.txt"
    else
        pass "$1"
    fi
}

if "$CHECK" "$ROOT" > "$WORK/out.txt" 2>&1; then
    pass "clean tree passes"
else
    fail_test "clean tree passes"
    cat "$WORK/out.txt"
fi

new_tree
grep -v '^COMMAND(undo,' "$ROOT/$LIST" > "$WORK/tree/$LIST"
expect_fail "missing list line" "missing undo"

new_tree
sed 's/^COMMAND(undo, false,/COMMAND(undo, true,/' "$ROOT/$LIST" > "$WORK/tree/$LIST"
expect_fail "wrong kind" "kind undo"

new_tree
printf '\nCUSTOM_DOC("x")\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
expect_fail "CUSTOM_DOC in source" "CUSTOM_DOC"

new_tree
printf '\nCUSTOM_COMMAND_SIG(audit_brace_command){\n}\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
expect_fail "brace on signature line" "missing audit_brace_command"

new_tree
printf '\nCUSTOM_UI_COMMAND_SIG(audit_comment_command) // x\n{\n}\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
expect_fail "comment after signature" "missing audit_comment_command"

new_tree
grep '^COMMAND(undo,' "$ROOT/$LIST" >> "$WORK/tree/$LIST"
expect_fail "duplicate list line" "duplicate undo"
if grep -q '^FAIL: extra undo' "$WORK/out.txt"; then
    fail_test "duplicate list line is not also extra"
else
    pass "duplicate list line is not also extra"
fi

new_tree
sed 's/^COMMAND(undo, false, ".*")$/COMMAND(undo, false, "")/' "$ROOT/$LIST" > "$WORK/tree/$LIST"
expect_fail "empty description" "empty description undo"

GOLDEN=src/custom/tests/golden/commands.txt
new_tree
printf 'aaa_gone_command\tfalse\t"Gone."\n' | cat - "$ROOT/$GOLDEN" > "$WORK/tree/$GOLDEN"
expect_fail "golden command gone" "golden command aaa_gone_command is gone"

new_tree
sed 's/^COMMAND(undo, false, ".*")$/COMMAND(undo, false, "Changed.")/' "$ROOT/$LIST" > "$WORK/tree/$LIST"
expect_fail "golden description changed" "golden command undo changed"

new_tree
rm "$WORK/tree/$GOLDEN"
expect_fail "golden list missing" "golden list .* is missing"

new_tree
printf '\nCUSTOM_COMMAND_SIG(aaa_new_command)\n{\n}\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
{ printf 'COMMAND(aaa_new_command, false, "New.")\n'; cat "$ROOT/$LIST"; } > "$WORK/tree/$LIST"
if "$CHECK" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
    pass "new command passes the golden check"
else
    fail_test "new command passes the golden check"
    cat "$WORK/out.txt"
fi

new_tree
printf '\nCUSTOM_COMMAND_SIG(audit_declared_command);\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
if "$CHECK" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
    pass "declaration is not a definition"
else
    fail_test "declaration is not a definition"
    cat "$WORK/out.txt"
fi

new_tree
printf '\n#define AUDIT_FAMILY(name, value) \\\nCUSTOM_COMMAND_SIG(name){ \\\n    (void)(value); \\\n}\nAUDIT_FAMILY(audit_family_command, 1)\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
expect_fail "family macro use" "missing audit_family_command"

new_tree
printf '\n#define AUDIT_UI_FAMILY(name) CUSTOM_UI_COMMAND_SIG(name){ \\\n}\nAUDIT_UI_FAMILY(aaa_ui_family_command)\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
{ printf 'COMMAND(aaa_ui_family_command, false, "New.")\n'; cat "$ROOT/$LIST"; } > "$WORK/tree/$LIST"
expect_fail "family macro kind" "kind aaa_ui_family_command definition true list false"

new_tree
printf '\n#define AUDIT_DECLARE(name) CUSTOM_COMMAND_SIG(name);\nAUDIT_DECLARE(audit_family_declared)\n' >> "$WORK/tree/src/custom/5ed_examples.cpp"
if "$CHECK" "$WORK/tree" > "$WORK/out.txt" 2>&1; then
    pass "declaring macro use is not a definition"
else
    fail_test "declaring macro use is not a definition"
    cat "$WORK/out.txt"
fi

new_tree
grep -v '^GOTO_JUMP_COMMAND(goto_next_jump,' "$ROOT/src/custom/5ed_jump_sticky.cpp" > "$WORK/tree/src/custom/5ed_jump_sticky.cpp"
expect_fail "family macro line removed" "extra goto_next_jump"

exit "$fail"
