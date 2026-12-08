#!/bin/bash
# Writes the two generated documents of the user documentation:
#   docs/keys.md      the default key bindings, from ship_files/bindings.5ed
#   docs/commands.md  every command with its description and default keys, from
#                     src/custom/5ed_command_list.h and ship_files/bindings.5ed
# Usage: scripts/gen-docs.sh <source-root> [out-dir]
# out-dir defaults to <source-root>/docs. scripts/check-docs.sh runs this into
# a temporary directory and compares, so a stale list fails the check.
set -eu
export LC_ALL=C

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "FAIL: usage scripts/gen-docs.sh <source-root> [out-dir]"
    exit 1
fi
if ! ROOT=$(cd "$1" 2>/dev/null && pwd); then
    echo "FAIL: source root $1 does not exist"
    exit 1
fi
OUT=${2:-$ROOT/docs}
BINDINGS=$ROOT/ship_files/bindings.5ed
LIST=$ROOT/src/custom/5ed_command_list.h
for f in "$BINDINGS" "$LIST"; do
    if [ ! -f "$f" ]; then
        echo "FAIL: $f is missing"
        exit 1
    fi
done
mkdir -p "$OUT"

TMP=$(mktemp -d "${TMPDIR:-/tmp}/5ed-gendocs.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

# name<TAB>description, one line for each COMMAND(...) line.
awk '
/^COMMAND\(/ {
    line = $0
    sub(/^COMMAND\(/, "", line)
    name = line
    sub(/,.*/, "", name)
    q = index(line, "\"")
    desc = substr(line, q + 1)
    sub(/"\)[ \t]*$/, "", desc)
    gsub(/\\"/, "\"", desc)
    gsub(/\\\\/, "\\", desc)
    gsub(/\|/, "\\|", desc)
    printf "%s\t%s\n", name, desc
}' "$LIST" > "$TMP/commands.tsv"

# map<TAB>command<TAB>Mod+Mod+Key, one line for each binding.
awk '
/^[a-z_]+ = \{/ { map = $1; next }
/^\};/ { map = ""; next }
map != "" && /^[ \t]*\{ *"/ {
    line = $0
    n = 0
    while (match(line, /"[^"]*"/)) {
        n += 1
        field[n] = substr(line, RSTART + 1, RLENGTH - 2)
        line = substr(line, RSTART + RLENGTH)
    }
    key = ""
    for (i = 3; i <= n; i += 1) {
        key = key field[i] "+"
    }
    key = key field[2]
    printf "%s\t%s\t%s\n", map, field[1], key
}' "$BINDINGS" > "$TMP/bindings.tsv"

{
    echo "# Default key bindings"
    echo
    echo "This file is generated from \`ship_files/bindings.5ed\` by \`scripts/gen-docs.sh\`. Do not edit it."
    echo "The test \`check-docs\` fails when it is out of date."
    echo
    echo "A key is written as the modifiers and then the key name, for example \`Control+Shift+S\`."
    echo "The names are the ones \`bindings.5ed\` uses (see [bindings](bindings.md))."
    for map in keys_global keys_file keys_code; do
        case $map in
            keys_global) title="Global map (\`keys_global\`)"; text="Works in every view, also in a lister or the build panel." ;;
            keys_file) title="File map (\`keys_file\`)"; text="Works in a text view. It also has everything in the global map." ;;
            keys_code) title="Code map (\`keys_code\`)"; text="Works in a buffer whose file extension is in \`treat_as_code\`. It also has everything in the file map." ;;
        esac
        echo
        echo "## $title"
        echo
        echo "$text"
        echo
        echo "| Key | Command | What it does |"
        echo "| --- | --- | --- |"
        awk -F '\t' -v map="$map" '
            FILENAME == ARGV[1] { desc[$1] = $2; next }
            $1 == map {
                d = ($2 in desc) ? desc[$2] : "(no description)"
                printf "| `%s` | `%s` | %s |\n", $3, $2, d
            }' "$TMP/commands.tsv" "$TMP/bindings.tsv"
    done
} > "$OUT/keys.md"

{
    echo "# Commands"
    echo
    echo "This file is generated from \`src/custom/5ed_command_list.h\` and \`ship_files/bindings.5ed\` by \`scripts/gen-docs.sh\`. Do not edit it."
    echo "The test \`check-docs\` fails when it is out of date."
    echo
    echo "Every command can be run by name from the command lister (\`Alt+X\`). The third column shows its keys in the shipped \`bindings.5ed\`."
    echo
    printf "%s commands.\n" "$(wc -l < "$TMP/commands.tsv" | tr -d ' ')"
    echo
    echo "| Command | Default keys | What it does |"
    echo "| --- | --- | --- |"
    awk -F '\t' '
        FILENAME == ARGV[1] {
            if ($2 in keys) { keys[$2] = keys[$2] ", " }
            keys[$2] = keys[$2] "`" $3 "`"
            next
        }
        {
            k = ($1 in keys) ? keys[$1] : ""
            printf "| `%s` | %s | %s |\n", $1, k, $2
        }' "$TMP/bindings.tsv" "$TMP/commands.tsv"
} > "$OUT/commands.md"

echo "wrote $OUT/keys.md and $OUT/commands.md"
