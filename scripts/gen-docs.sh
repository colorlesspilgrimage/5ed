#!/bin/bash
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
LIST=$ROOT/blood/pkg/fiveed.config/data/commands.tsv
for f in "$BINDINGS" "$LIST"; do
    if [ ! -f "$f" ]; then
        echo "FAIL: $f is missing"
        exit 1
    fi
done
mkdir -p "$OUT"

TMP=$(mktemp -d "${TMPDIR:-/tmp}/5ed-gendocs.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

awk -F '\t' '
{
    desc = $3
    gsub(/\|/, "\\|", desc)
    printf "%s\t%s\n", $1, desc
}' "$LIST" > "$TMP/commands.tsv"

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
    echo "A key is written as the modifiers and then the key name, for example \`Shift+O\`."
    echo "The names are the ones \`bindings.5ed\` uses (see [bindings](bindings.md))."
    echo
    echo "Every command is reached through the two-level Space leader: \`Space\` then a"
    echo "group letter (\`f\` file, \`e\` edit, \`s\` search, \`n\` navigate, \`v\` view,"
    echo "\`c\` code, \`g\` git, \`p\` project, \`a\` agent, \`m\` macro, \`r\` run), or a"
    echo "direct key (\`x\` command lister, \`q\` quit), then the command key. In visual"
    echo "mode \`Space\` opens \`keys_visual\` (\`c\` copy, \`x\` cut, \`p\` paste). There"
    echo "are no Control, Alt or F-key bindings."
    for map in $(awk '/^[a-z_]+ = \{/ { print $1 }' "$BINDINGS"); do
        case $map in
            keys_global) title="Global map (\`keys_global\`)"; text="Works in every view, also in a lister or the build panel." ;;
            keys_file) title="File map (\`keys_file\`)"; text="Works in a text view. It also has everything in the global map." ;;
            keys_code) title="Code map (\`keys_code\`)"; text="Works in a buffer whose file extension is in \`treat_as_code\`. It also has everything in the file map." ;;
            keys_space) title="Space leader map (\`keys_space\`)"; text="Works in command mode after pressing \`Space\`: the next key runs the command in this map or opens a group." ;;
            keys_visual) title="Visual mode leader map (\`keys_visual\`)"; text="Works in visual mode after pressing \`Space\`: the next key copies, cuts or pastes the selection." ;;
            keys_space_*) letter=${map#keys_space_}; title="Space group \`$letter\` (\`$map\`)"; text="Second level after \`Space\` and the group letter \`$letter\`." ;;
            *) title="Map (\`$map\`)"; text="Works in this map." ;;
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
    echo "This file is generated from \`blood/pkg/fiveed.config/data/commands.tsv\` and \`ship_files/bindings.5ed\` by \`scripts/gen-docs.sh\`. Do not edit it."
    echo "The test \`check-docs\` fails when it is out of date."
    echo
    echo "Every command can be run by name from the command lister (\`Space x\`). The third column shows its keys in the shipped \`bindings.5ed\`."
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
