#!/bin/bash
# Exercise the real EGL window and virtual keyboard in a private compositor.
set -euo pipefail
exe=$(realpath "${1:?path to 5ed-rs}")
keys=$(realpath "${2:?path to wl_keys}")
work=$(mktemp -d)
editor=
compositor=
cleanup() {
    if [ -n "$editor" ]; then
        kill "$editor" 2>/dev/null || true
        wait "$editor" 2>/dev/null || true
    fi
    if [ -n "$compositor" ]; then
        kill "$compositor" 2>/dev/null || true
        wait "$compositor" 2>/dev/null || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
trap 'cat "$work/editor.log" "$work/sway.log" 2>/dev/null | tail -30' ERR
export XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data"
unset WAYLAND_DISPLAY SWAYSOCK DISPLAY
export HOME="$work" LIBGL_ALWAYS_SOFTWARE=1
echo 'default_border none' > "$work/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$work/sway.conf" > "$work/sway.log" 2>&1 &
compositor=$!
shopt -s nullglob
for _ in {1..100}; do
    sockets=("$work"/sway-ipc.*.sock)
    displays=("$work"/wayland-*)
    if (( ${#sockets[@]} && ${#displays[@]} )); then break; fi
    sleep 0.1
done
export SWAYSOCK="${sockets[0]}" WAYLAND_DISPLAY="${displays[0]##*/}"
printf 'line\r\n' > "$work/left.txt"
start() {
    (cd "$work" && exec "$exe" "${1:-$work/left.txt}" "$work/right.txt") > "$work/editor.log" 2>&1 &
    editor=$!
    for _ in {1..100}; do
        kill -0 "$editor"
        if swaymsg -t get_tree | grep -q '"app_id": "io.github.colorlesspilgrimage.FiveEd"'; then
            sleep 0.3
            return 0
        fi
        sleep 0.1
    done
    return 1
}
quit() {
    "$keys" alt+F4
    for _ in {1..50}; do
        if ! kill -0 "$editor" 2>/dev/null; then wait "$editor"; editor=; return 0; fi
        sleep 0.1
    done
    return 1
}
export FIVEED_BENCH="$work/frames.tsv"
start
unset FIVEED_BENCH
if [ -n "${FIVEED_SCREENSHOT:-}" ]; then grim "$FIVEED_SCREENSHOT"; fi
"$keys" type:abc ctrl+z ctrl+y ctrl+s ctrl+comma type:xyz ctrl+s
quit
awk '
    /^# peak_rss_kb / { rss=$3 }
    /^# frames / { frames=$3; dropped=$5 }
    !/^#/ && NF==3 && $1>0 { n++ }
    END { if (rss<=0 || n==0 || n!=frames || dropped!=0) exit 1 }
' "$work/frames.tsv"
printf 'abcline\r\n' | cmp - "$work/left.txt"
printf 'xyz' | cmp - "$work/right.txt"
start
"$keys" End Return type:hello ctrl+s
quit
printf 'abcline\r\nhello\r\n' | cmp - "$work/left.txt"
echo "PASS: edit, undo, redo, switch panes, save, reopen, CRLF, quit"

cat > "$work/project.5ed" <<'PROJECT'
version(2);
project_name = "build test";
commands = {
    .build = {
        .linux = "echo 'left.txt:2:2: error: demo' >&2 && echo run >> built && exit 1",
        .out = "*compilation*",
        .footer_panel = true,
    },
};
fkey_command = { .F1 = "build" };
PROJECT
start
"$keys" alt+x type:load_project Return F1 n
sleep 0.2
test ! -e "$work/built"
"$keys" F1 y
for _ in {1..50}; do
    if [ -s "$work/built" ]; then break; fi
    sleep 0.1
done
test -s "$work/built"
sleep 0.3
if [ -n "${FIVEED_BUILD_SCREENSHOT:-}" ]; then grim "$FIVEED_BUILD_SCREENSHOT"; fi
"$keys" alt+shift+m type:x ctrl+s
quit
printf 'abcline\r\nhxello\r\n' | cmp - "$work/left.txt"
printf 'run\n' | cmp - "$work/built"
echo "PASS: load project, deny, approve, run, navigate a build diagnostic"

mkdir -p "$work/config/5ed"
cat >"$work/config/5ed/config.5ed" <<'CONFIG'
agents = {
    .shell = { .command = "/bin/sh", .args = {"session.sh"} },
};
CONFIG
cat >"$work/session.sh" <<'SHELL'
test -t 0 && test -t 1 || exit 2
echo $$ > session.pid
echo "Ready for input"
read -r value
printf '%s' "$value" > right.txt
printf '\033[32mSaved %s\033[0m\n' "$value"
read -r again
SHELL
start
# The agent opens in a new pane right of the active one, as in C++.
"$keys" ctrl+comma alt+a Return
for _ in {1..60}; do
    if [ -s "$work/session.pid" ]; then break; fi
    sleep 0.1
done
test -s "$work/session.pid"
"$keys" ctrl+shift+f type:edited Return
for _ in {1..60}; do
    if grep -qx edited "$work/right.txt"; then break; fi
    sleep 0.1
done
printf 'edited' | cmp - "$work/right.txt"
sleep 0.6
if [ -n "${FIVEED_AGENT_SCREENSHOT:-}" ]; then grim "$FIVEED_AGENT_SCREENSHOT"; fi
"$keys" ctrl+shift+w type:x ctrl+s
quit
printf 'editedx' | cmp - "$work/right.txt"
test ! -d "/proc/$(cat "$work/session.pid")"
echo "PASS: agent PTY, input, follow external edit, close and reap"

git -C "$work" init -q -b main
git -C "$work" config user.name "5ed tests"
git -C "$work" config user.email tests@example.invalid
git -C "$work" config commit.gpgsign false
git -C "$work" config core.hooksPath /dev/null
printf '*\n' > "$work/.git/info/exclude"
git -C "$work" add -f -- left.txt
git -C "$work" commit -qm before
printf 'working tree\n' >> "$work/left.txt"
start
"$keys" alt+g
sleep 0.8
if [ -n "${FIVEED_GIT_SCREENSHOT:-}" ]; then grim "$FIVEED_GIT_SCREENSHOT"; fi
"$keys" space
for _ in {1..60}; do
    if ! git -C "$work" diff --cached --quiet; then break; fi
    sleep 0.1
done
git -C "$work" diff --cached --name-only | grep -qx left.txt
sleep 0.5
"$keys" c type:after Tab type:description ctrl+Return
for _ in {1..60}; do
    if [ "$(git -C "$work" log -1 --format=%s)" = after ]; then break; fi
    sleep 0.1
done
test "$(git -C "$work" log -1 --format=%B)" = $'after\n\ndescription'
git -C "$work" diff --exit-code HEAD
"$keys" q
quit
echo "PASS: Git panel, stage, commit summary and body"

printf '%0200d\nshort\n' 1 > "$work/right.txt"
start
"$keys" ctrl+comma End
sleep 0.15
"$keys" ctrl+comma ctrl+q type:abc Return type:xyz Return y
"$keys" ctrl+Page_Down ctrl+u type:end ctrl+shift+u alt+u ctrl+s
quit
printf 'xyzline\r\nhxello\r\nworking tree\nendend' | cmp - "$work/left.txt"
echo "PASS: interactive replacement and keyboard macro replay"

printf 'shared\n' > "$work/left.txt"
printf 'other\n' > "$work/right.txt"
start
"$keys" ctrl+space End ctrl+c
test "$(timeout 5 wl-paste --no-newline)" = shared
printf 'desktop' | wl-copy --paste-once
sleep 0.3
"$keys" ctrl+i type:right Return ctrl+v ctrl+s
"$keys" ctrl+shift+k type:x ctrl+shift+k n ctrl+z
quit
printf 'desktopother\n' | cmp - "$work/right.txt"
printf 'shared\n' | cmp - "$work/left.txt"
echo "PASS: Wayland clipboard in both directions, switch buffer and cancel discard"

printf 'upper\nlower\n' > "$work/left.txt"
start
"$keys" alt+x type:open_panel_hsplit Return ctrl+comma Down End
"$keys" alt+x type:open_panel_vsplit Return ctrl+comma type:z ctrl+s
if [ -n "${FIVEED_PANE_SCREENSHOT:-}" ]; then grim "$FIVEED_PANE_SCREENSHOT"; fi
"$keys" alt+x type:close_panel Return ctrl+comma type:x ctrl+s
quit
printf 'xupper\nlowerz\n' | cmp - "$work/left.txt"
echo "PASS: nested splits, independent cursors, close and cycle"

printf 'mode = "notepad-like";\n' >> "$work/config/5ed/config.5ed"
printf 'hello\n' > "$work/left.txt"
start
"$keys" shift+Right shift+Right type:x ctrl+s
quit
printf 'xllo\n' | cmp - "$work/left.txt"
echo "PASS: notepad-like mode replaces Shift selection"

# Sample a pixel in the text area to distinguish the post pass from the
# underlying theme. Check the same location again after a failed hot reload.
mkdir -p "$work/config/5ed/themes/theme-test"
printf 'defcolor_back = 0xff002244;\n' > "$work/config/5ed/themes/theme-test.5ed"
post="$work/config/5ed/themes/theme-test/post.frag"
cat > "$post" <<'GLSL'
#version 330 core
out vec4 out_color;
void main() { out_color = vec4(1.0, 0.0, 0.0, 1.0); }
GLSL
pixel() {
    grim -g '240,240 1x1' -t ppm - | tail -c3 | od -An -tx1 | tr -d ' \n'
}
await_pixel() {
    for _ in {1..40}; do
        if [ "$(pixel)" = "$1" ]; then return 0; fi
        sleep 0.1
    done
    echo "Expected $1, got $(pixel)" >&2
    return 1
}
start
"$keys" alt+x type:theme_lister Return type:navy Return
sleep 0.4
"$keys" alt+x type:theme_lister Return type:test Return
await_pixel ff0000
if grep -q '5ed theme:' "$work/editor.log"; then exit 1; fi
echo 'invalid shader' > "$post"
await_pixel 002244
grep -q 'theme-test / post.frag:' "$work/editor.log"
printf 'defcolor_back = 0xff115577;\n' > "$work/config/5ed/themes/theme-test.5ed"
await_pixel 115577
quit
echo "PASS: theme switching, post-processing, shader fallback and live reload"

printf 'needle\nlast\n' > "$work/left.txt"
printf 'another needle\n' > "$work/right.txt"
start
"$keys" ctrl+shift+f type:needle Return type:top Return alt+shift+m type:first ctrl+s
"$keys" alt+n type:second ctrl+s
quit
printf 'top\nfirstneedle\nlast\n' | cmp - "$work/left.txt"
printf 'another secondneedle\n' | cmp - "$work/right.txt"
echo "PASS: search across buffers and follow jumps after an edit"

printf 'mode = "5ed";\n' > "$work/config/5ed/config.5ed"
printf 'void f(){\nint alpha;\nint al\n}\n' > "$work/sample.cpp"
start "$work/sample.cpp"
"$keys" ctrl+space ctrl+Page_Down ctrl+Tab ctrl+g type:3 Return End Tab ctrl+s
quit
printf 'void f(){\n    int alpha;\n    int alpha\n}\n' | cmp - "$work/sample.cpp"
echo "PASS: C++ keymap, range indentation and word completion"

printf 'keep\n' > "$work/original.txt"
start "$work/original.txt"
"$keys" alt+x type:make_directory_query Return type:renamed Return
"$keys" type:edit alt+x type:rename_file_query Return type:renamed/file.txt Return
"$keys" alt+x type:delete_file_query Return n
quit
test ! -e "$work/original.txt"
printf 'editkeep\n' | cmp - "$work/renamed/file.txt"
echo "PASS: make directory, rename with edits and cancel deletion"

printf 'one\ntwo\n' > "$work/endings.txt"
start "$work/endings.txt"
"$keys" alt+x type:set_eol_mode_to_crlf Return ctrl+s
quit
printf 'one\r\ntwo\r\n' | cmp - "$work/endings.txt"
echo "PASS: convert line endings on save"

printf 'left\n' > "$work/left.txt"
printf 'right\n' > "$work/right.txt"
start
"$keys" alt+x type:set_face_size_this_buffer Return type:24 Return
"$keys" mouse:move:640,300 sleep:120 mouse:down:1 mouse:move:850,300 sleep:200 mouse:up:1
"$keys" mouse:move:720,110 sleep:120 mouse:click:1 Home type:changed ctrl+s
quit
printf 'changedleft\n' | cmp - "$work/left.txt"
printf 'right\n' | cmp - "$work/right.txt"
echo "PASS: resize split and edit in the enlarged pane"

cat > "$work/config/5ed/config.5ed" <<'CONFIG'
mode = "5ed";
treat_as_code = ".cpp.h";
enable_virtual_whitespace = true;
enable_code_wrapping = true;
automatically_indent_text_on_save = true;
CONFIG
printf 'int main() {\nreturn call(first_argument, second_argument, third_argument, fourth_argument, fifth_argument);\n}\n' > "$work/wrap.cpp"
{ for _ in {1..40}; do printf 'word '; done; printf '\nnext\n'; } > "$work/right.txt"
start "$work/wrap.cpp"
if [ -n "${FIVEED_WRAP_SCREENSHOT:-}" ]; then grim "$FIVEED_WRAP_SCREENSHOT"; fi
"$keys" ctrl+s ctrl+comma Down type:X ctrl+s
quit
head -2 "$work/wrap.cpp" | tail -1 | grep -q '^    return call('
head -1 "$work/right.txt" | grep -q ' Xword '
sed -n 2p "$work/right.txt" | grep -qx next
echo "PASS: virtual whitespace, wrapped rows and indentation on save"
