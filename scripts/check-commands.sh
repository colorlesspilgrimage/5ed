#!/bin/bash
set -eu
export LC_ALL=C

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/check-commands.sh <source-root>"
    exit 1
fi

if ! ROOT=$(cd "$1" 2>/dev/null && pwd); then
    echo "FAIL: source root $1 does not exist"
    exit 1
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/5ed-commands.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
fail=0

pass() {
    echo "PASS: $1"
}

fail_check() {
    echo "FAIL: $1"
    fail=1
}

fail_names() {
    label=$1
    names=$2
    while IFS= read -r name; do
        fail_check "$label $name"
    done <<EOF
$names
EOF
}

# A definition is a line that starts with a command signature.
# Text can follow the signature, for example "{" or a comment.
# A line with ";" after the signature is a declaration, not a definition.
# A line that ends with "\" is part of a family macro (see below).
sig='^[[:space:]]*CUSTOM_(UI_)?COMMAND_SIG[[:space:]]*\([[:space:]]*[A-Za-z0-9_]+[[:space:]]*\)'
grep -rhE "$sig" "$ROOT/src/custom" --include='*.cpp' --include='*.h' \
    | grep -vE "$sig[[:space:]]*;" | grep -vE '\\[[:space:]]*$' > "$TMP/def_raw.txt" || true
: > "$TMP/defs"
while IFS= read -r line; do
    [ -n "$line" ] || continue
    line=${line%$'\r'}
    case "$line" in
        *CUSTOM_UI_COMMAND_SIG*) kind=true ;;
        *) kind=false ;;
    esac
    name=${line#*(}
    name=${name%%)*}
    name=${name//[[:space:]]/}
    printf '%s %s\n' "$name" "$kind" >> "$TMP/defs"
done < "$TMP/def_raw.txt"

# A family macro defines a command: a #define whose first parameter is the
# command name and whose body has CUSTOM_COMMAND_SIG(<that parameter>) or
# CUSTOM_UI_COMMAND_SIG(<that parameter>) followed by "{". A line that starts
# with the macro name and has the command name as the first argument is a
# definition. A macro with the signature followed by ";" only declares.
find "$ROOT/src/custom" \( -name '*.cpp' -o -name '*.h' \) -print0 | sort -z \
    | xargs -0 awk '
FNR == 1 { in_def = 0 }
{
    line = $0
    sub(/\r$/, "", line)
    if (in_def){
        buf = buf " " line
    }
    else if (line ~ /^[ \t]*#[ \t]*define[ \t]+[A-Za-z_][A-Za-z0-9_]*\(/){
        buf = line
        in_def = 1
    }
    else{
        next
    }
    if (buf ~ /\\$/){
        sub(/\\$/, "", buf)
        next
    }
    in_def = 0
    m = buf
    sub(/^[ \t]*#[ \t]*define[ \t]+/, "", m)
    macro = m
    sub(/\(.*/, "", macro)
    params = m
    sub(/^[A-Za-z0-9_]*\(/, "", params)
    sub(/\).*/, "", params)
    first = params
    sub(/,.*/, "", first)
    gsub(/[ \t]/, "", first)
    body = m
    sub(/^[A-Za-z0-9_]*\([^)]*\)/, "", body)
    if (first == ""){
        next
    }
    if (body ~ ("CUSTOM_UI_COMMAND_SIG[ \t]*\\([ \t]*" first "[ \t]*\\)[ \t]*\\{")){
        print macro, "true"
    }
    else if (body ~ ("CUSTOM_COMMAND_SIG[ \t]*\\([ \t]*" first "[ \t]*\\)[ \t]*\\{")){
        print macro, "false"
    }
}' > "$TMP/families" || true
while read -r macro kind; do
    [ -n "$macro" ] || continue
    grep -rhE "^[[:space:]]*$macro[[:space:]]*\([[:space:]]*[A-Za-z0-9_]+[[:space:]]*[,)]" \
        "$ROOT/src/custom" --include='*.cpp' --include='*.h' > "$TMP/family_raw.txt" || true
    while IFS= read -r line; do
        name=${line#*(}
        name=${name%%[,)]*}
        name=${name//[[:space:]]/}
        printf '%s %s\n' "$name" "$kind" >> "$TMP/defs"
    done < "$TMP/family_raw.txt"
done < "$TMP/families"
sort -o "$TMP/defs" "$TMP/defs"

# List lines are COMMAND(name, true|false, "description").
grep -E '^COMMAND\(' "$ROOT/src/custom/5ed_command_list.h" > "$TMP/list_raw.txt" || true
: > "$TMP/list"
: > "$TMP/full"
desc_bad=0
while IFS= read -r line; do
    [ -n "$line" ] || continue
    rest=${line#COMMAND(}
    name=${rest%%,*}
    rest=${rest#*, }
    kind=${rest%%,*}
    desc=${rest#*, }
    desc=${desc%)}
    if [ "$kind" != "true" ] && [ "$kind" != "false" ]; then
        fail_check "bad kind for $name"
        continue
    fi
    if [ "$desc" = '""' ] || [ -z "$desc" ]; then
        fail_check "empty description $name"
        desc_bad=1
    fi
    printf '%s %s\n' "$name" "$kind" >> "$TMP/list"
    printf '%s\t%s\t%s\n' "$name" "$kind" "$desc" >> "$TMP/full"
done < "$TMP/list_raw.txt"
sort -o "$TMP/list" "$TMP/list"

cut -d' ' -f1 "$TMP/defs" > "$TMP/def_names"
cut -d' ' -f1 "$TMP/list" > "$TMP/list_names"
sort -o "$TMP/def_names" "$TMP/def_names"
sort -o "$TMP/list_names" "$TMP/list_names"

dup=$(uniq -d "$TMP/list_names" || true)
if [ -n "$dup" ]; then
    fail_names "duplicate" "$dup"
else
    pass "no duplicate names"
fi

# Compare unique names. The duplicate check above reports repeated names.
missing=$(comm -23 <(sort -u "$TMP/def_names") <(sort -u "$TMP/list_names") || true)
extra=$(comm -13 <(sort -u "$TMP/def_names") <(sort -u "$TMP/list_names") || true)
if [ -n "$missing" ] || [ -n "$extra" ]; then
    if [ -n "$missing" ]; then
        fail_names "missing" "$missing"
    fi
    if [ -n "$extra" ]; then
        fail_names "extra" "$extra"
    fi
else
    def_count=$(wc -l < "$TMP/def_names")
    list_count=$(wc -l < "$TMP/list_names")
    pass "definitions match list ($def_count)"
    if [ "$def_count" != "$list_count" ]; then
        fail_check "count $def_count != $list_count"
    fi
fi

kind_bad=0
while IFS= read -r row; do
    [ -n "$row" ] || continue
    # name def_kind list_kind
    set -- $row
    if [ "$2" != "$3" ]; then
        fail_check "kind $1 definition $2 list $3"
        kind_bad=1
    fi
done < <(join "$TMP/defs" "$TMP/list")
if [ "$kind_bad" -eq 0 ]; then
    pass "kinds match"
fi

if grep -rn "CUSTOM_DOC" "$ROOT/src" > "$TMP/doc.txt"; then
    fail_check "CUSTOM_DOC remains"
    cat "$TMP/doc.txt"
else
    pass "no CUSTOM_DOC"
fi

if [ "$desc_bad" -eq 0 ]; then
    pass "descriptions are not empty"
fi

# Golden list: src/custom/tests/golden/commands.txt holds every command that
# existed when the shrink work started (name, kind, description, one per line,
# sorted). No command may disappear or change its kind or description by accident.
# A new command is allowed. Add it to the golden list in the same change. To reword
# a description, change the golden line in the same change.
GOLDEN=$ROOT/src/custom/tests/golden/commands.txt
if [ ! -f "$GOLDEN" ]; then
    fail_check "golden list $GOLDEN is missing"
else
    sort -o "$TMP/full" "$TMP/full"
    golden_bad=0
    golden_count=0
    while IFS=$'\t' read -r g_name g_kind g_desc; do
        [ -n "$g_name" ] || continue
        golden_count=$((golden_count + 1))
        row=$(awk -F '\t' -v n="$g_name" '$1 == n { print; exit }' "$TMP/full")
        if [ -z "$row" ]; then
            fail_check "golden command $g_name is gone"
            golden_bad=1
        elif [ "$row" != "$g_name"$'\t'"$g_kind"$'\t'"$g_desc" ]; then
            fail_check "golden command $g_name changed: was $g_kind $g_desc, is now ${row#*$'\t'}"
            golden_bad=1
        fi
    done < "$GOLDEN"
    list_total=$(wc -l < "$TMP/full")
    if [ "$list_total" -lt "$golden_count" ]; then
        fail_check "golden count: the list has $list_total commands, the golden list $golden_count"
        golden_bad=1
    fi
    if ! sort -c "$GOLDEN" 2> /dev/null; then
        fail_check "golden list is not sorted"
        golden_bad=1
    fi
    if [ "$golden_bad" -eq 0 ]; then
        pass "all $golden_count golden commands are present and unchanged ($list_total in the list)"
    fi
fi

exit "$fail"
