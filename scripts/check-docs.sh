#!/bin/bash
# Checks the user documentation in docs/ against the sources.
#   1. docs/keys.md and docs/commands.md equal what scripts/gen-docs.sh writes.
#   2. Every key of ship_files/config.5ed is described in docs/config.md.
#   3. Every name in `code quotes` that looks like a command or setting
#      (lower case with an underscore) in the hand-written pages is a command,
#      a config key, a color of a theme, or a name of the project file format.
#   4. Every relative link in docs/*.md and README.md points to a file.
# Usage: scripts/check-docs.sh <source-root>
set -eu
export LC_ALL=C

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/check-docs.sh <source-root>"
    exit 1
fi
if ! ROOT=$(cd "$1" 2>/dev/null && pwd); then
    echo "FAIL: source root $1 does not exist"
    exit 1
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/5ed-docs.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
fail=0

pass() {
    echo "PASS: $1"
}

fail_check() {
    echo "FAIL: $1"
    fail=1
}

# 1. generated pages
"$ROOT/scripts/gen-docs.sh" "$ROOT" "$TMP/gen" > /dev/null
for page in keys.md commands.md; do
    if [ ! -f "$ROOT/docs/$page" ]; then
        fail_check "docs/$page is missing (run scripts/gen-docs.sh .)"
    elif cmp -s "$TMP/gen/$page" "$ROOT/docs/$page"; then
        pass "generated-$page"
    else
        fail_check "docs/$page is out of date (run scripts/gen-docs.sh .)"
        diff "$ROOT/docs/$page" "$TMP/gen/$page" | head -10 || true
    fi
done

# 2. config keys
sed -n 's/^\([a-z_0-9]*\) *=.*/\1/p' "$ROOT/ship_files/config.5ed" | sort -u > "$TMP/config-keys"
missing=0
while IFS= read -r key; do
    if ! grep -q "\`$key\`" "$ROOT/docs/config.md"; then
        fail_check "config key $key is not in docs/config.md"
        missing=1
    fi
done < "$TMP/config-keys"
if [ "$missing" -eq 0 ]; then
    pass "config-keys"
fi

# 3. names in the hand-written pages
sed -n 's/^COMMAND(\([a-z_0-9]*\),.*/\1/p' "$ROOT/src/custom/5ed_command_list.h" > "$TMP/known"
cat "$TMP/config-keys" >> "$TMP/known"
# Settings the code reads that the shipped config.5ed does not have, names in
# the project file format and in bindings.5ed, and the names of maps.
cat >> "$TMP/known" <<'LIST'
use_comment_keyword
use_comment_keywords
highlight_line_at_cursor
project_name
load_paths
blacklist_patterns
fkey_command
fkey_command_override
save_dirty_files
cursor_at_end
footer_panel
keys_global
keys_file
keys_code
keys_agent
keys_git
LIST
# The color names of a theme.
sed -n 's/^\(defcolor_[a-z_0-9]*\) *=.*/\1/p' "$ROOT/ship_files/themes/theme-5ed.5ed" >> "$TMP/known"
# The style names of a theme.
sed -n 's/^X(colors, \(style_[a-z_0-9]*\)).*/\1/p' "$ROOT/src/custom/5ed_managed_ids.h" >> "$TMP/known"
sort -u "$TMP/known" -o "$TMP/known"
bad=0
for page in README getting-started using config bindings themes projects agents git buffers-and-jumps notepad-mode code-index; do
    file=$ROOT/docs/$page.md
    if [ ! -f "$file" ]; then
        fail_check "docs/$page.md is missing"
        continue
    fi
    grep -o '`[.]\{0,1\}[a-z][a-z0-9]*\(_[a-z0-9]\{1,\}\)\{1,\}`' "$file" | tr -d '`' | sed 's/^\.//' | sort -u > "$TMP/names"
    while IFS= read -r name; do
        if ! grep -qx "$name" "$TMP/known"; then
            fail_check "docs/$page.md names \`$name\`, which is no command or setting"
            bad=1
        fi
    done < "$TMP/names"
done
if [ "$bad" -eq 0 ]; then
    pass "names"
fi

# 4. links
badlinks=0
for file in "$ROOT"/docs/*.md "$ROOT/README.md"; do
    dir=$(dirname "$file")
    grep -o ']([^)]*)' "$file" | sed 's/^](//; s/)$//' | while IFS= read -r link; do
        case $link in
            http://*|https://*|mailto:*) continue ;;
        esac
        target=${link%%#*}
        if [ -n "$target" ] && [ ! -e "$dir/$target" ]; then
            echo "FAIL: $(basename "$file") links to $link, which does not exist"
            echo bad >> "$TMP/badlinks"
        fi
    done
done
if [ -f "$TMP/badlinks" ]; then
    fail=1
    badlinks=1
fi
if [ "$badlinks" -eq 0 ]; then
    pass "links"
fi

if [ "$fail" -ne 0 ]; then
    exit 1
fi
echo "PASS: check-docs"
