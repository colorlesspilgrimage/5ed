#!/bin/bash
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

cut -f1 "$ROOT/crates/fiveed-config/data/commands.tsv" > "$TMP/known"
cat "$TMP/config-keys" >> "$TMP/known"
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
sed -n 's/^\(defcolor_[a-z_0-9]*\) *=.*/\1/p' "$ROOT/ship_files/themes/theme-5ed.5ed" >> "$TMP/known"
# Style names come from the shipped themes and the Rust UI source, not from
# legacy C++ headers.
{
    sed -n 's/^\(style_[a-z_0-9]*\) *=.*/\1/p' "$ROOT"/ship_files/themes/*.5ed
    grep -rhoE --include='*.rs' '"style_[a-z_0-9]+"' "$ROOT/crates" | tr -d '"' || true
} | sort -u >> "$TMP/known"
sort -u "$TMP/known" -o "$TMP/known"
bad=0
pages=(
    "$ROOT/README.md"
    "$ROOT/FEATURES.md"
    "$ROOT/docs/README.md"
    "$ROOT/docs/getting-started.md"
    "$ROOT/docs/using.md"
    "$ROOT/docs/config.md"
    "$ROOT/docs/bindings.md"
    "$ROOT/docs/themes.md"
    "$ROOT/docs/projects.md"
    "$ROOT/docs/agents.md"
    "$ROOT/docs/git.md"
    "$ROOT/docs/buffers-and-jumps.md"
    "$ROOT/docs/notepad-mode.md"
    "$ROOT/docs/code-index.md"
)
for file in "${pages[@]}"; do
    rel=${file#"$ROOT"/}
    if [ ! -f "$file" ]; then
        fail_check "$rel is missing"
        continue
    fi
    grep -o '`[.]\{0,1\}[a-z][a-z0-9]*\(_[a-z0-9]\{1,\}\)\{1,\}`' "$file" | tr -d '`' | sed 's/^\.//' | sort -u > "$TMP/names"
    while IFS= read -r name; do
        if ! grep -qx "$name" "$TMP/known"; then
            fail_check "$rel names \`$name\`, which is no command or setting"
            bad=1
        fi
    done < "$TMP/names"
done
if [ "$bad" -eq 0 ]; then
    pass "names"
fi

# Only the current user docs at the root are checked as active prose. Every
# other root Markdown file must carry a historical banner so old plans and
# audits cannot be mistaken for current guidance.
badroot=0
for file in "$ROOT"/*.md; do
    [ -e "$file" ] || continue
    rel=${file#"$ROOT"/}
    case $rel in
        README.md|FEATURES.md|MOBILE.md) continue ;;
    esac
    if ! head -n 12 "$file" | grep -q 'Historical record'; then
        fail_check "root doc $rel is not an active doc (README.md, FEATURES.md or MOBILE.md) and has no historical banner"
        badroot=1
    fi
done
if [ "$badroot" -eq 0 ]; then
    pass "root-docs"
fi

badlinks=0
for file in "$ROOT"/docs/*.md "$ROOT/README.md" "$ROOT/FEATURES.md" "$ROOT/MOBILE.md"; do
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
