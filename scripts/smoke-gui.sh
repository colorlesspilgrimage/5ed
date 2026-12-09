set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/smoke-gui.sh <build-dir>"
    exit 1
fi

BUILD=$(cd -- "$1" && pwd)
SELF=$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")

for tool in sway swaymsg; do
    if ! command -v "$tool" > /dev/null 2>&1; then
        echo "SKIP: $tool is not installed"
        exit 77
    fi
done
if [ ! -x "$BUILD/wl_keys" ]; then
    echo "SKIP: $BUILD/wl_keys is not built (cmake --build <dir> --target wl_keys)"
    exit 77
fi
if [ ! -x "$BUILD/5ed" ]; then
    echo "FAIL: $BUILD/5ed is not built"
    exit 1
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-smoke.XXXXXX")
chmod 700 "$WORK"
pid=
sway_pid=
cleanup() {
    if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
        kill -9 "$pid" 2> /dev/null
    fi
    if [ -n "$sway_pid" ]; then
        kill "$sway_pid" 2> /dev/null
        wait "$sway_pid" 2> /dev/null
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

mkdir -p "$WORK/config" "$WORK/data" "$WORK/files"
printf 'abc\n' > "$WORK/files/hello.txt"

export XDG_CONFIG_HOME=$WORK/config
export XDG_DATA_HOME=$WORK/data
mkdir "$WORK/run"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK
cat > "$WORK/sway.conf" << 'CONF'
default_border none
output HEADLESS-1 resolution 1280x800
for_window [app_id="5ed"] floating enable, move position 0 0
CONF
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$WORK/sway.conf" > "$WORK/sway.log" 2>&1 &
sway_pid=$!
for _ in $(seq 1 100); do
    ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock > /dev/null 2>&1 && break
    sleep 0.1
done
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2> /dev/null | head -n 1)
export SWAYSOCK
for sock in "$XDG_RUNTIME_DIR"/wayland-*; do
    case "$sock" in *.lock) ;; *) export WAYLAND_DISPLAY=$(basename "$sock");; esac
done
if [ -z "${WAYLAND_DISPLAY:-}" ] || [ -z "$SWAYSOCK" ]; then
    echo "FAIL: sway did not start"
    cat "$WORK/sway.log"
    exit 1
fi

export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}
export UBSAN_OPTIONS=${UBSAN_OPTIONS:-print_stacktrace=1}

fail() {
    echo "FAIL: $1"
    echo "---- 5ed output ----"
    cat "$WORK/5ed.log" 2> /dev/null
    exit 1
}

cpu_ticks() {
    awk '{ print $14 + $15 }' "/proc/$pid/stat" 2> /dev/null
}
wait_idle() {
    quiet=0
    for _ in $(seq 1 90); do
        before=$(cpu_ticks)
        sleep 1
        after=$(cpu_ticks)
        if [ -z "$before" ] || [ -z "$after" ]; then
            return 1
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
    return 0
}

wait_for() {
    limit=$1
    shift
    for _ in $(seq 1 "$limit"); do
        if "$@"; then
            return 0
        fi
        sleep 1
    done
    "$@"
}

window_mapped() {
    swaymsg -t get_tree 2> /dev/null | grep -q '"app_id": "5ed"'
}
window_gone() {
    ! window_mapped
}

start_5ed() {
    dir=$1
    shift
    (cd "$dir" && exec "$BUILD/5ed" -w 800 600 "$@") > "$WORK/5ed.log" 2>&1 &
    pid=$!
    wait_for 60 window_mapped || fail "the 5ed window did not appear"
    wait_idle
    if ! kill -0 "$pid" 2> /dev/null; then
        fail "5ed ended before the first key"
    fi
}

quit_5ed() {
    "$BUILD/wl_keys" alt+F4 || fail "wl_keys"
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        if ! kill -0 "$pid" 2> /dev/null; then
            break
        fi
        sleep 1
    done
    if kill -0 "$pid" 2> /dev/null; then
        fail "$1: 5ed did not exit after Alt+F4"
    fi
    wait "$pid"
    status=$?
    pid=
    if [ "$status" -ne 0 ]; then
        fail "$1: 5ed exit status $status"
    fi
    wait_for 10 window_gone
    echo "PASS: $1: Alt+F4 quits with status 0"
}

start_5ed "$WORK/files" "$WORK/files/hello.txt"
echo "PASS: open file: 5ed started and stays running"

saved_z() {
    [ "$(head -c 4 "$WORK/files/hello.txt")" = "Zabc" ]
}
"$BUILD/wl_keys" Z ctrl+s || fail "wl_keys"
wait_for 30 saved_z
if ! kill -0 "$pid" 2> /dev/null; then
    fail "5ed ended after the keys"
fi
if saved_z; then
    echo "PASS: open file: typed text reached the buffer and Ctrl+S saved it"
else
    fail "hello.txt holds '$(head -c 16 "$WORK/files/hello.txt")', expected it to start with Zabc"
fi
quit_5ed "open file"

printf 'one\ntwo\n' > "$WORK/files/lines.txt"
start_5ed "$WORK/files" "$WORK/files/lines.txt"
lines_duplicated() {
    [ "$(tr '\n' ' ' < "$WORK/files/lines.txt")" = "one one two " ]
}
"$BUILD/wl_keys" alt+x type:duplicate_line Return || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" ctrl+s || fail "wl_keys"
wait_for 30 lines_duplicated
if ! kill -0 "$pid" 2> /dev/null; then
    fail "5ed ended during duplicate_line"
fi
if lines_duplicated; then
    echo "PASS: command lister ran duplicate_line and Ctrl+S saved the result"
else
    fail "lines.txt holds '$(tr '\n' ' ' < "$WORK/files/lines.txt")', expected 'one one two '"
fi
quit_5ed "duplicate_line"

ROOT=$(cd -- "$(dirname -- "$SELF")/.." && pwd)
mkdir -p "$WORK/repo"
cp "$ROOT/project.5ed" "$WORK/repo/project.5ed"
start_5ed "$WORK/repo"
"$BUILD/wl_keys" alt+x type:load_project Return || fail "wl_keys"
wait_idle
if ! kill -0 "$pid" 2> /dev/null; then
    fail "5ed ended during load_project"
fi
echo "PASS: load_project ran and 5ed stays running"
quit_5ed "load_project"

keys_result() {
    printf 'abc1\n//de\n2def\n'
}
run_keys() {
    label=$1
    mkdir -p "$WORK/keys"
    printf 'abc\ndef\n' > "$WORK/keys/keys.cpp"
    start_5ed "$WORK/keys" "$WORK/keys/keys.cpp"
    "$BUILD/wl_keys" End type:1 Down Home type:2 ctrl+l Up Home Delete End BackSpace \
        ctrl+semicolon ctrl+z ctrl+y ctrl+s || fail "wl_keys"
    wait_idle
    if ! kill -0 "$pid" 2> /dev/null; then
        fail "$label: 5ed ended after the keys"
    fi
    if [ "$(cat "$WORK/keys/keys.cpp")" = "$(keys_result)" ]; then
        echo "PASS: $label: the bound keys edited and saved the file"
    else
        echo "---- keys.cpp ----"
        cat "$WORK/keys/keys.cpp"
        fail "$label: keys.cpp is not the expected result"
    fi
    quit_5ed "$label"
}
run_keys "keys by language"
mkdir -p "$WORK/config/5ed"
sed 's/^bind_by_physical_key = false;/bind_by_physical_key = true;/' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
grep -q '^bind_by_physical_key = true;' "$WORK/config/5ed/config.5ed" || fail "could not set bind_by_physical_key"
run_keys "keys by physical position"

printf 'abc\n' > "$WORK/files/reload.txt"
start_5ed "$WORK/files" "$WORK/files/reload.txt"
printf 'changed on disk\n' > "$WORK/files/reload.txt"
wait_idle
sleep 2
"$BUILD/wl_keys" Z ctrl+s || fail "wl_keys"
reload_saved() {
    [ "$(cat "$WORK/files/reload.txt")" = "Zchanged on disk" ]
}
wait_for 30 reload_saved
if ! reload_saved; then
    fail "reload: reload.txt holds '$(cat "$WORK/files/reload.txt")', expected 'Zchanged on disk'"
fi
echo "PASS: reload: a file changed on disk was reloaded into its buffer"
quit_5ed "reload"

printf 'abc\n' > "$WORK/files/keep.txt"
start_5ed "$WORK/files" "$WORK/files/keep.txt"
"$BUILD/wl_keys" Z || fail "wl_keys"
wait_idle
printf 'changed on disk\n' > "$WORK/files/keep.txt"
wait_idle
sleep 2
"$BUILD/wl_keys" ctrl+s || fail "wl_keys"
keep_saved() {
    [ "$(cat "$WORK/files/keep.txt")" = "Zabc" ]
}
wait_for 30 keep_saved
if ! keep_saved; then
    fail "reload: keep.txt holds '$(cat "$WORK/files/keep.txt")', expected 'Zabc': unsaved changes were not kept"
fi
echo "PASS: reload: a buffer with unsaved changes was not overwritten"
quit_5ed "keep unsaved"

mkdir -p "$WORK/agent" "$WORK/config/5ed"
cat > "$WORK/agent/agent.sh" << 'AGENT'
#!/bin/sh
stty size > "$AGENT_OUT/size.txt"
echo "$$" > "$AGENT_OUT/pid.txt"
printf 'ready: '
read line
echo "$line" > "$AGENT_OUT/line.txt"
echo "edited by the agent" > "$AGENT_OUT/${AGENT_FILE:-notes.txt}"
if [ -n "${AGENT_CREATE:-}" ]; then
    sleep 1
    echo "made by the agent" > "$AGENT_OUT/$AGENT_CREATE"
fi
sleep 300
AGENT
chmod +x "$WORK/agent/agent.sh"
sed '/^agents = {/,$d' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
cat >> "$WORK/config/5ed/config.5ed" << CONFIG
agents = {
    .fake = { .command = "$WORK/agent/agent.sh", .env = { .AGENT_OUT = "$WORK/agent" } },
};
CONFIG
printf 'original\n' > "$WORK/agent/notes.txt"
start_5ed "$WORK/agent" "$WORK/agent/notes.txt"
"$BUILD/wl_keys" alt+a || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Return || fail "wl_keys"
agent_started() {
    [ -s "$WORK/agent/size.txt" ]
}
wait_for 30 agent_started || fail "agent: the program did not start"
read -r agent_rows agent_cols < "$WORK/agent/size.txt"
if [ "$agent_cols" -ge 80 ] || [ "$agent_cols" -lt 10 ] || [ "$agent_rows" -lt 10 ] || [ "$agent_rows" -gt 60 ]; then
    fail "agent: the terminal is $agent_rows rows and $agent_cols columns, expected a pane of this window (fewer than 80 columns)"
fi
echo "PASS: agent pane: the program started on a terminal of $agent_rows rows and $agent_cols columns"
agent_got_line() {
    [ "$(cat "$WORK/agent/line.txt" 2> /dev/null)" = "hello 5ed" ]
}
wait_idle
"$BUILD/wl_keys" type:hello space type:5ed Return || fail "wl_keys"
wait_for 30 agent_got_line
if ! agent_got_line; then
    fail "agent: the program read '$(cat "$WORK/agent/line.txt" 2> /dev/null)', expected 'hello 5ed'"
fi
echo "PASS: agent pane: the keys typed in the pane reached the program"
wait_idle
sleep 2
"$BUILD/wl_keys" ctrl+comma Z ctrl+s || fail "wl_keys"
agent_edit_shown() {
    [ "$(cat "$WORK/agent/notes.txt")" = "Zedited by the agent" ]
}
wait_for 30 agent_edit_shown
if ! agent_edit_shown; then
    fail "agent: notes.txt holds '$(cat "$WORK/agent/notes.txt")', expected 'Zedited by the agent': the editor did not show the agent's edit"
fi
echo "PASS: agent pane: the file the agent edited reloaded in the editor panel"
agent_pid=$(cat "$WORK/agent/pid.txt")
quit_5ed "agent pane"
agent_gone() {
    ! kill -0 "$agent_pid" 2> /dev/null
}
wait_for 10 agent_gone
if ! agent_gone; then
    kill -9 "$agent_pid" 2> /dev/null
    fail "agent: the program is still running after 5ed ended"
fi
echo "PASS: agent pane: the program ended with 5ed"

printf 'aaa\n' > "$WORK/agent/a.txt"
printf 'bbb\n' > "$WORK/agent/b.txt"
rm -f "$WORK/agent/size.txt" "$WORK/agent/line.txt"
sed '/^agents = {/,$d;s/^agent_follow_edits = false;/agent_follow_edits = true;/' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
cat >> "$WORK/config/5ed/config.5ed" << CONFIG
agents = {
    .fake = { .command = "$WORK/agent/agent.sh", .env = { .AGENT_OUT = "$WORK/agent", .AGENT_FILE = "b.txt" } },
};
CONFIG
grep -q '^agent_follow_edits = true;' "$WORK/config/5ed/config.5ed" || fail "could not set agent_follow_edits"
start_5ed "$WORK/agent" "$WORK/agent/a.txt" "$WORK/agent/b.txt"
"$BUILD/wl_keys" alt+a || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Return || fail "wl_keys"
wait_for 30 agent_started || fail "follow: the agent did not start"
wait_idle
"$BUILD/wl_keys" type:hello Return || fail "wl_keys"
wait_for 30 agent_got_line
wait_idle
sleep 2
"$BUILD/wl_keys" ctrl+comma Z ctrl+s || fail "wl_keys"
follow_b_saved() {
    [ "$(cat "$WORK/agent/b.txt")" = "Zedited by the agent" ]
}
wait_for 30 follow_b_saved
if ! follow_b_saved; then
    fail "follow: b.txt holds '$(cat "$WORK/agent/b.txt")' and a.txt holds '$(cat "$WORK/agent/a.txt")', expected b.txt to be 'Zedited by the agent'"
fi
if [ "$(cat "$WORK/agent/a.txt")" != "aaa" ]; then
    fail "follow: a.txt holds '$(cat "$WORK/agent/a.txt")', expected it to stay 'aaa'"
fi
echo "PASS: follow: the editor panel showed the file the agent changed"
quit_5ed "follow"

printf 'aaa\n' > "$WORK/agent/a.txt"
rm -f "$WORK/agent/created.txt" "$WORK/agent/size.txt" "$WORK/agent/line.txt"
sed '/^agents = {/,$d;s/^agent_follow_edits = false;/agent_follow_edits = true;/;s/^agent_open_touched_files = false;/agent_open_touched_files = true;/' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
cat >> "$WORK/config/5ed/config.5ed" << CONFIG
agents = {
    .fake = { .command = "$WORK/agent/agent.sh", .env = { .AGENT_OUT = "$WORK/agent", .AGENT_FILE = "a.txt", .AGENT_CREATE = "created.txt" } },
};
CONFIG
grep -q '^agent_open_touched_files = true;' "$WORK/config/5ed/config.5ed" || fail "could not set agent_open_touched_files"
start_5ed "$WORK/agent" "$WORK/agent/a.txt"
"$BUILD/wl_keys" alt+a || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Return || fail "wl_keys"
wait_for 30 agent_started || fail "touched: the agent did not start"
wait_idle
"$BUILD/wl_keys" type:hello Return || fail "wl_keys"
touched_made() {
    [ -s "$WORK/agent/created.txt" ]
}
wait_for 30 touched_made || fail "touched: the agent did not make created.txt"
wait_idle
sleep 2
"$BUILD/wl_keys" ctrl+comma Z ctrl+s || fail "wl_keys"
touched_saved() {
    [ "$(cat "$WORK/agent/created.txt")" = "Zmade by the agent" ]
}
wait_for 30 touched_saved
if ! touched_saved; then
    fail "touched: created.txt holds '$(cat "$WORK/agent/created.txt")', expected 'Zmade by the agent': the pane did not open the file the agent made"
fi
echo "PASS: touched files: the file the agent made was opened and shown"
quit_5ed "touched files"

cat > "$WORK/agent/mouse.sh" << 'AGENT'
#!/bin/sh
stty size > "$AGENT_OUT/size.txt"
stty raw -echo
printf '\033[?1002h\033[?1006h'
echo ready > "$AGENT_OUT/mouse-ready.txt"
while :; do
    byte=$(dd bs=1 count=1 2> /dev/null | od -An -tx1)
    echo $byte >> "$AGENT_OUT/mouse.txt"
done
AGENT
chmod +x "$WORK/agent/mouse.sh"
rm -f "$WORK/agent/mouse.txt" "$WORK/agent/mouse-ready.txt" "$WORK/agent/size.txt"
sed '/^agents = {/,$d' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
cat >> "$WORK/config/5ed/config.5ed" << CONFIG
agents = {
    .mouse = { .command = "$WORK/agent/mouse.sh", .env = { .AGENT_OUT = "$WORK/agent" } },
};
CONFIG
start_5ed "$WORK/agent" "$WORK/agent/a.txt"
"$BUILD/wl_keys" alt+a || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Return || fail "wl_keys"
mouse_ready() {
    [ -s "$WORK/agent/mouse-ready.txt" ]
}
wait_for 30 mouse_ready || fail "mouse: the program did not start"
wait_idle
sleep 1
read -r mouse_rows mouse_cols < "$WORK/agent/size.txt"
"$BUILD/wl_keys" mouse:move:300,300 mouse:down:1 mouse:move:340,340 mouse:up:1 mouse:wheel:up || fail "wl_keys"
mouse_text() {
    tr -d ' \n' < "$WORK/agent/mouse.txt" 2> /dev/null | sed 's/\(..\)/\\x\1/g' | xargs -0 printf '%b' 2> /dev/null | tr '\033' '^'
}
mouse_complete() {
    mouse_text | grep -q '\^\[<64;'
}
wait_for 30 mouse_complete
got=$(mouse_text)
case "$got" in
    '^[<0;'*M*'^[<32;'*M*'^[<0;'*m*'^[<64;'*M) ;;
    *) fail "mouse: the program got '$got', expected a press, a drag, a release and a wheel step in the SGR encoding" ;;
esac
press_col=$(printf '%s' "$got" | sed -n 's/^\^\[<0;\([0-9]*\);\([0-9]*\)M.*/\1/p')
press_row=$(printf '%s' "$got" | sed -n 's/^\^\[<0;\([0-9]*\);\([0-9]*\)M.*/\2/p')
if [ -z "$press_col" ] || [ "$press_col" -lt 1 ] || [ "$press_col" -gt "$mouse_cols" ] || [ "$press_row" -lt 1 ] || [ "$press_row" -gt "$mouse_rows" ]; then
    fail "mouse: the press is at column '$press_col' row '$press_row', outside the $mouse_cols by $mouse_rows screen"
fi
echo "PASS: mouse reporting: a press, a drag, a release and a wheel step reached the program (press at column $press_col, row $press_row)"
before=$(wc -l < "$WORK/agent/mouse.txt")
"$BUILD/wl_keys" hold:shift mouse:move:300,200 mouse:down:1 mouse:move:340,200 mouse:up:1 release:shift || fail "wl_keys"
sleep 2
after=$(wc -l < "$WORK/agent/mouse.txt")
if [ "$before" != "$after" ]; then
    fail "mouse: a click with Shift held reached the program ($before bytes before, $after after)"
fi
echo "PASS: mouse reporting: a click with Shift held did not reach the program"
quit_5ed "mouse reporting"

cat > "$WORK/agent/select.sh" << 'AGENT'
#!/bin/sh
rows=$(stty size | cut -d' ' -f1)
printf '\033[2J\033[H'
i=1
while [ "$i" -le "$rows" ]; do
    printf 'abcdefghij klmnopq'
    i=$((i + 1))
    [ "$i" -le "$rows" ] && printf '\r\n'
done
echo ready > "$AGENT_OUT/select-ready.txt"
while :; do
    IFS= read -r line
    printf '%s\n' "$line" >> "$AGENT_OUT/select.txt"
done
AGENT
chmod +x "$WORK/agent/select.sh"
rm -f "$WORK/agent/select.txt" "$WORK/agent/select-ready.txt"
sed '/^agents = {/,$d' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
cat >> "$WORK/config/5ed/config.5ed" << CONFIG
agents = {
    .select = { .command = "$WORK/agent/select.sh", .env = { .AGENT_OUT = "$WORK/agent" } },
};
CONFIG
start_5ed "$WORK/agent" "$WORK/agent/a.txt"
"$BUILD/wl_keys" alt+a || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Return || fail "wl_keys"
select_ready() {
    [ -s "$WORK/agent/select-ready.txt" ]
}
wait_for 30 select_ready || fail "select: the program did not start"
wait_idle
sleep 1
"$BUILD/wl_keys" mouse:move:258,300 mouse:double:1 ctrl+shift+c ctrl+shift+v Return || fail "wl_keys"
select_word_done() {
    [ -s "$WORK/agent/select.txt" ]
}
wait_for 30 select_word_done
word=$(sed -n 1p "$WORK/agent/select.txt")
if [ "$word" != "abcdefghij" ]; then
    fail "select: a double click gave '$word', expected the word 'abcdefghij'"
fi
echo "PASS: selection: a double click selected the word '$word', and copy and paste moved it"
"$BUILD/wl_keys" mouse:move:258,300 mouse:triple:1 ctrl+shift+c ctrl+shift+v Return || fail "wl_keys"
select_line_done() {
    [ "$(wc -l < "$WORK/agent/select.txt")" -ge 2 ]
}
wait_for 30 select_line_done
line=$(sed -n 2p "$WORK/agent/select.txt")
if [ "$line" != "abcdefghij klmnopq" ]; then
    fail "select: a triple click gave '$line', expected the whole line"
fi
echo "PASS: selection: a triple click selected the line"
"$BUILD/wl_keys" mouse:move:238,300 mouse:down:1 mouse:move:300,300 mouse:move:358,300 mouse:up:1 ctrl+shift+c ctrl+shift+v Return || fail "wl_keys"
select_drag_done() {
    [ "$(wc -l < "$WORK/agent/select.txt")" -ge 3 ]
}
wait_for 30 select_drag_done
part=$(sed -n 3p "$WORK/agent/select.txt")
case "abcdefghij klmnopq" in
    *"$part"*) ;;
    *) fail "select: a drag gave '$part', which is not part of the line" ;;
esac
case "$part" in
    *" "*) ;;
    *) fail "select: a drag over 120 pixels gave '$part', expected text over the space of the line" ;;
esac
echo "PASS: selection: a drag selected '$part'"
quit_5ed "selection"

mkdir -p "$WORK/build-proj"
printf 'one\ntwo\nthree\n' > "$WORK/build-proj/target.txt"
printf 'main\n' > "$WORK/build-proj/main.txt"
printf '#!/bin/sh\necho "target.txt:2:1: error: example"\n' > "$WORK/build-proj/build.sh"
chmod +x "$WORK/build-proj/build.sh"
start_5ed "$WORK/build-proj" "$WORK/build-proj/main.txt"
"$BUILD/wl_keys" alt+m || fail "wl_keys"
wait_idle
sleep 2
"$BUILD/wl_keys" alt+shift+m || fail "wl_keys"
wait_idle
"$BUILD/wl_keys" Z ctrl+s || fail "wl_keys"
jump_saved() {
    [ "$(sed -n 2p "$WORK/build-proj/target.txt")" = "Ztwo" ]
}
wait_for 30 jump_saved
if ! jump_saved; then
    fail "build and jump: target.txt holds '$(tr '\n' '|' < "$WORK/build-proj/target.txt")', expected line 2 to be 'Ztwo'"
fi
echo "PASS: build and jump: Alt+M ran build.sh and Alt+Shift+M went to the file and line it printed"
quit_5ed "build and jump"

mkdir -p "$WORK/notepad"
printf 'hello\n' > "$WORK/notepad/n.txt"
sed 's/^mode = .*/mode = "notepad-like";/' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
grep -q '^mode = "notepad-like";' "$WORK/config/5ed/config.5ed" || fail "could not set the mode"
start_5ed "$WORK/notepad" "$WORK/notepad/n.txt"
"$BUILD/wl_keys" shift+Right shift+Right X ctrl+s || fail "wl_keys"
notepad_saved() {
    [ "$(cat "$WORK/notepad/n.txt")" = "Xllo" ]
}
wait_for 30 notepad_saved
if ! notepad_saved; then
    fail "notepad-like: n.txt holds '$(cat "$WORK/notepad/n.txt")', expected 'Xllo'"
fi
echo "PASS: notepad-like: Shift+Right selected a range and typing replaced it"
quit_5ed "notepad-like"

export GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=test@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=test@example.com GIT_CONFIG_GLOBAL=/dev/null

if command -v git > /dev/null 2>&1; then
    mkdir -p "$WORK/gitrepo"
    (
        cd "$WORK/gitrepo" || exit 1
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        git init -q -b main . && printf 'one\n' > a.txt && git add a.txt && git commit -q -m first && printf 'two\n' >> a.txt
        printf 'bbb\n' > b.txt
        printf 'ccc\n' > c.txt
    ) || fail "git panel: could not make the repository"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/gitrepo" "$WORK/gitrepo/a.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" j e || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" Z ctrl+s || fail "wl_keys"
    git_file_saved() {
        [ "$(cat "$WORK/gitrepo/b.txt")" = "Zbbb" ]
    }
    wait_for 30 git_file_saved
    if ! git_file_saved; then
        fail "git panel: b.txt holds '$(cat "$WORK/gitrepo/b.txt")', expected 'Zbbb': Return did not open the second file"
    fi
    if [ "$(cat "$WORK/gitrepo/a.txt")" != "$(printf 'one\ntwo')" ] || [ "$(cat "$WORK/gitrepo/c.txt")" != "ccc" ]; then
        fail "git panel: another file changed"
    fi
    echo "PASS: git panel: j and Return opened the second file in the editor"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" q || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" Y ctrl+s || fail "wl_keys"
    git_panel_closed() {
        [ "$(cat "$WORK/gitrepo/b.txt")" = "ZYbbb" ]
    }
    wait_for 30 git_panel_closed
    if ! git_panel_closed; then
        fail "git panel: after q the editor did not get the key (b.txt holds '$(cat "$WORK/gitrepo/b.txt")')"
    fi
    echo "PASS: git panel: Alt+G came back to the panel, q closed it"
    quit_5ed "git panel"
else
    echo "SKIP: git panel: git is not installed"
fi

if command -v git > /dev/null 2>&1; then
    mkdir -p "$WORK/gitrepo2"
    (
        cd "$WORK/gitrepo2" || exit 1
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        git init -q -b main . && printf 'one\n' > a.txt && git add a.txt && git commit -q -m first && printf 'two\n' >> a.txt
    ) || fail "git commit: could not make the repository"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/gitrepo2" "$WORK/gitrepo2/a.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" space || fail "wl_keys"
    wait_idle
    git_staged() {
        [ "$(cd "$WORK/gitrepo2" && git diff --cached --name-only)" = "a.txt" ]
    }
    wait_for 30 git_staged
    git_staged || fail "git panel: space did not stage a.txt"
    echo "PASS: git panel: space staged the file"
    "$BUILD/wl_keys" c || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" type:Second\ commit Return || fail "wl_keys"
    git_committed() {
        [ "$(cd "$WORK/gitrepo2" && git log -1 --format=%s 2> /dev/null)" = "Second commit" ]
    }
    wait_for 30 git_committed
    if ! git_committed; then
        fail "git panel: the commit box did not commit (log says '$(cd "$WORK/gitrepo2" && git log -1 --format=%s)')"
    fi
    if [ -n "$(cd "$WORK/gitrepo2" && git status --porcelain)" ]; then
        fail "git panel: the work tree is not clean after the commit"
    fi
    echo "PASS: git panel: c, the summary and Enter made the commit"
    quit_5ed "git commit"
fi

if command -v git > /dev/null 2>&1; then
    (
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        cd "$WORK" || exit 1
        git init -q -b main --bare gitremote.git && git clone -q gitremote.git gitclone 2> /dev/null || exit 1
        cd gitclone || exit 1
        printf 'one\n' > a.txt && git add a.txt && git commit -q -m first && git push -q origin main
    ) || fail "git branches: could not make the repositories"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/gitclone" "$WORK/gitclone/a.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" 3 n || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" type:topic Return || fail "wl_keys"
    git_on_topic() {
        [ "$(cd "$WORK/gitclone" && git branch --show-current)" = "topic" ]
    }
    wait_for 30 git_on_topic
    git_on_topic || fail "git panel: n and a name did not make and check out a branch"
    echo "PASS: git panel: n made and checked out a branch"
    "$BUILD/wl_keys" P || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" y || fail "wl_keys"
    git_pushed() {
        git --git-dir="$WORK/gitremote.git" rev-parse --verify -q refs/heads/topic > /dev/null 2>&1
    }
    wait_for 30 git_pushed
    git_pushed || fail "git panel: P and y did not push the branch"
    echo "PASS: git panel: P and y pushed the branch"
    quit_5ed "git branches"
fi

if command -v git > /dev/null 2>&1; then
    mkdir -p "$WORK/githist"
    (
        cd "$WORK/githist" || exit 1
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        git init -q -b main . || exit 1
        for n in one two three; do printf '%s\n' "$n" > "$n.txt"; git add "$n.txt"; git commit -q -m "$n"; done
    ) || fail "git history: could not make the repository"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/githist" "$WORK/githist/one.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" 4 j d || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" y || fail "wl_keys"
    git_dropped() {
        [ "$(cd "$WORK/githist" && git log --format=%s 2> /dev/null | tr '\n' ' ')" = "three one " ]
    }
    wait_for 30 git_dropped
    git_dropped || fail "git panel: d and y did not drop the commit (log says '$(cd "$WORK/githist" && git log --format=%s | tr '\n' ' ')')"
    echo "PASS: git panel: d and y dropped a commit"
    quit_5ed "git history"
fi

if command -v git > /dev/null 2>&1; then
    mkdir -p "$WORK/githunk"
    (
        cd "$WORK/githunk" || exit 1
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        git init -q -b main . || exit 1
        seq 1 30 > big.txt && git add big.txt && git commit -q -m base || exit 1
        sed -i -e 's/^2$/two/' -e 's/^28$/twenty-eight/' big.txt
    ) || fail "git hunks: could not make the repository"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/githunk" "$WORK/githunk/big.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" Return a space || fail "wl_keys"
    git_hunk_staged() {
        local diff
        diff=$(cd "$WORK/githunk" && git diff --cached 2> /dev/null)
        case "$diff" in *"+two"*) ;; *) return 1 ;; esac
        case "$diff" in *"twenty-eight"*) return 1 ;; esac
        return 0
    }
    wait_for 30 git_hunk_staged
    git_hunk_staged || fail "git panel: a and space did not stage the first hunk only"
    echo "PASS: git panel: Return, a and space staged one hunk"
    quit_5ed "git hunks"
fi

if command -v git > /dev/null 2>&1; then
    mkdir -p "$WORK/gitwt"
    (
        cd "$WORK/gitwt" || exit 1
        export HOME=$WORK GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=t@example.com
        git init -q -b main . || exit 1
        printf 'one\n' > a.txt && git add a.txt && git commit -q -m first || exit 1
    ) || fail "git worktrees: could not make the repository"
    rm -rf "$WORK/config/5ed"
    mkdir -p "$WORK/config/5ed"
    start_5ed "$WORK/gitwt" "$WORK/gitwt/a.txt"
    "$BUILD/wl_keys" alt+g || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" 3 bracketright bracketright bracketright n || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" type:side Return || fail "wl_keys"
    git_worktree_added() {
        (cd "$WORK/gitwt" && git worktree list 2> /dev/null | grep -q 'side')
    }
    wait_for 30 git_worktree_added
    git_worktree_added || fail "git panel: n and a folder did not add a worktree"
    echo "PASS: git panel: n added a worktree"
    "$BUILD/wl_keys" j d || fail "wl_keys"
    wait_idle
    "$BUILD/wl_keys" y || fail "wl_keys"
    git_worktree_removed() {
        ! (cd "$WORK/gitwt" && git worktree list 2> /dev/null | grep -q 'side')
    }
    wait_for 30 git_worktree_removed
    git_worktree_removed || fail "git panel: d and y did not remove the worktree"
    echo "PASS: git panel: d and y removed the worktree"
    quit_5ed "git worktrees"
fi

if command -v grim > /dev/null 2>&1; then
    mkdir -p "$WORK/config/5ed/themes" "$WORK/theme"
    cp "$BUILD/config.5ed" "$WORK/config/5ed/config.5ed"
    sed -i 's/^default_theme_name = .*/default_theme_name = "live";/' "$WORK/config/5ed/config.5ed"
    grep -q '^default_theme_name = "live";' "$WORK/config/5ed/config.5ed" || fail "could not set default_theme_name"
    theme_file=$WORK/config/5ed/themes/live.5ed
    sed 's/^defcolor_back *=.*/defcolor_back = 0xFF102030;/' "$BUILD/themes/theme-5ed.5ed" > "$theme_file"
    grep -q '^defcolor_back = 0xFF102030;' "$theme_file" || fail "could not make the theme"
    printf 'abc\n' > "$WORK/theme/t.txt"
    start_5ed "$WORK/theme" t.txt
    pixel() {
        grim -g "300,500 1x1" -t ppm - 2> /dev/null | tail -c 3 | od -An -tx1 | tr -d ' \n'
    }
    pixel_is() { [ "$(pixel)" = "$1" ]; }
    pixel_isnt() { [ "$(pixel)" != "$1" ]; }
    pixel_at_is() { [ "$(pixel_at "$1" "$2")" = "$3" ]; }
    border_pixel_is() { [ "$(border_pixel)" = "$1" ]; }
    colors_vary() { [ "$(count_colors)" -gt 1 ]; }
    wait_for 20 pixel_is 102030
    [ "$(pixel)" = 102030 ] || fail "theme reload: the first background is $(pixel), expected 102030"
    echo "PASS: theme reload: the theme file is in use"
    sed -i 's/^defcolor_back *=.*/defcolor_back = 0xFF304050;/' "$theme_file"
    "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    wait_for 20 pixel_is 304050
    [ "$(pixel)" = 304050 ] || fail "theme reload: after the write the background is $(pixel), expected 304050"
    echo "PASS: theme reload: a write to the file changed the colors"
    { echo 'version(99);'; sed 's/^defcolor_back *=.*/defcolor_back = 0xFF506070;/' "$theme_file"; } > "$theme_file.new"
    mv "$theme_file.new" "$theme_file"
    sleep 2
    "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    sleep 1
    [ "$(pixel)" = 304050 ] || fail "theme reload: a theme of version 99 changed the background to $(pixel)"
    echo "PASS: theme reload: a theme of a newer version changes nothing"
    sed -i 's/^defcolor_margin_active *=.*/defcolor_margin_active = 0xFFAA5500;/' "$theme_file"
    sed -i '/^version(99);/d' "$theme_file"
    sed -i 's/^defcolor_back *=.*/defcolor_back = 0xFF304050;/' "$theme_file"
    border_pixel() {
        grim -g "6,300 1x1" -t ppm - 2> /dev/null | tail -c 3 | od -An -tx1 | tr -d ' \n'
    }
    wait_for 20 border_pixel_is 304050
    [ "$(border_pixel)" = 304050 ] || fail "theme style: the pixel at x=6 is $(border_pixel) with the default border, expected 304050"
    echo 'style_panel_border = 12;' >> "$theme_file"
    "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    wait_for 20 border_pixel_is aa5500
    [ "$(border_pixel)" = aa5500 ] || fail "theme style: the pixel at x=6 is $(border_pixel) with style_panel_border = 12, expected aa5500"
    echo "PASS: theme style: style_panel_border changed the panel border"
    pixel_at() {
        grim -g "$1,$2 1x1" -t ppm - 2> /dev/null | tail -c 3 | od -An -tx1 | tr -d ' \n'
    }
    set_cursor_shape() {
        sed -i '/^style_cursor_shape/d' "$theme_file"
        echo "style_cursor_shape = $1;" >> "$theme_file"
        "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    }
    wait_for 20 pixel_at_is 17 36 00ee00
    [ "$(pixel_at 17 36)" = 00ee00 ] || fail "cursor shape: the block does not cover (17,36): $(pixel_at 17 36)"
    set_cursor_shape 2
    wait_for 20 pixel_at_is 17 49 00ee00
    [ "$(pixel_at 17 49)" = 00ee00 ] || fail "cursor shape: the underline is not at (17,49): $(pixel_at 17 49)"
    [ "$(pixel_at 17 36)" = 304050 ] || fail "cursor shape: the underline covers (17,36): $(pixel_at 17 36)"
    set_cursor_shape 1
    wait_for 20 pixel_at_is 17 49 304050
    [ "$(pixel_at 17 49)" = 304050 ] || fail "cursor shape: the bar covers (17,49): $(pixel_at 17 49)"
    [ "$(pixel_at 17 36)" = 304050 ] || fail "cursor shape: the bar covers (17,36): $(pixel_at 17 36)"
    [ "$(pixel_at 13 36)" != 304050 ] || fail "cursor shape: the bar is not at (13,36)"
    echo "PASS: theme style: style_cursor_shape gives a block, a line under, a bar"
    set_cursor_shape 0
    wait_for 20 pixel_at_is 17 36 00ee00
    sed -i '/^style_anim_cursor_ms/d' "$theme_file"
    echo "style_anim_cursor_ms = 1000;" >> "$theme_file"
    "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    sleep 1
    "$BUILD/wl_keys" Right || fail "wl_keys"
    sleep 0.1
    [ "$(pixel_at 29 36)" != 00ee00 ] || fail "cursor move: the cell at x 29 is covered 0.1 s into a 1 s move"
    wait_for 40 pixel_at_is 27 36 00ee00
    [ "$(pixel_at 27 36)" = 00ee00 ] || fail "cursor move: the cell to the right is not covered when the move ends: $(pixel_at 27 36)"
    [ "$(pixel_at 17 36)" != 00ee00 ] || fail "cursor move: the old cell is still covered when the move ends"
    sed -i '/^style_anim_cursor_ms/d' "$theme_file"
    echo "style_anim_cursor_ms = 0;" >> "$theme_file"
    "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    sleep 1
    "$BUILD/wl_keys" Left || fail "wl_keys"
    wait_for 20 pixel_at_is 17 36 00ee00
    echo "PASS: theme style: style_anim_cursor_ms eases the cursor move"
    reread_theme() {
        echo "" >> "$theme_file"
        "$BUILD/wl_keys" Shift_L || fail "wl_keys"
    }
    shader_dir=$WORK/config/5ed/themes/live
    [ "$(pixel)" = 304050 ] || fail "shaders: the background is $(pixel) before the shaders, expected 304050"
    mkdir -p "$shader_dir"
    sed 's/out_color = vec4(c.rgb\*v, c.a);/out_color = vec4(c.bgr, c.a);/' "$BUILD/shaders/post-vignette.frag" > "$shader_dir/post.frag"
    grep -q 'c.bgr' "$shader_dir/post.frag" || fail "could not make the post shader"
    wait_for 20 pixel_is 504030
    [ "$(pixel)" = 504030 ] || fail "post shader: the background is $(pixel) with a shader that swaps red and blue, expected 504030"
    echo "PASS: shaders: a new post shader changed the colors of the frame"
    printf '#version 330 core\nout vec4 out_color;\nvoid main(void){\n    out_color = nope;\n}\n' > "$shader_dir/post.frag"
    wait_for 20 pixel_is 304050
    [ "$(pixel)" = 304050 ] || fail "post shader: a shader that does not compile left the background at $(pixel), expected 304050"
    echo "PASS: shaders: a post shader that does not compile is dropped"
    rm "$shader_dir/post.frag"
    sed 's/out_color = vec4(fragment_color.xyz,/out_color = vec4(vec3(1.0) - fragment_color.xyz,/' "$BUILD/shaders/ui.frag" > "$shader_dir/ui.frag"
    grep -q 'vec3(1.0) - fragment_color' "$shader_dir/ui.frag" || fail "could not make the ui shader"
    wait_for 20 pixel_is cfbfaf
    [ "$(pixel)" = cfbfaf ] || fail "ui shader: the background is $(pixel) with a shader that inverts, expected cfbfaf"
    echo "PASS: shaders: a ui shader replaced the shader of rectangles and text"
    rm "$shader_dir/ui.frag"
    reread_theme
    wait_for 20 pixel_is 304050
    [ "$(pixel)" = 304050 ] || fail "ui shader: with the file gone the background is $(pixel), expected 304050"
    echo "PASS: shaders: with no shader file the plain look is back"
    printf '#version 330 core\nuniform sampler2D frame;\nuniform float time;\nin vec2 uv;\nout vec4 out_color;\nvoid main(void){\n    out_color = vec4(vec3(fract(time*2.0)), 1.0);\n}\n' > "$shader_dir/post.frag"
    count_colors() {
        seen=
        for _ in 1 2 3 4 5 6 7 8; do
            seen="$seen $(pixel)"
            sleep 0.13
        done
        echo "$seen" | tr ' ' '\n' | grep -v '^$' | sort -u | wc -l
    }
    wait_for 20 pixel_isnt 304050
    sleep 1
    [ "$(count_colors)" = 1 ] || fail "time: the picture changed with style_shader_fps off"
    echo "PASS: shaders: with style_shader_fps off the picture stays"
    echo 'style_shader_fps = 20;' >> "$theme_file"
    wait_for 20 colors_vary
    [ "$(count_colors)" -gt 1 ] || fail "time: the picture did not change with style_shader_fps = 20"
    echo "PASS: shaders: with style_shader_fps = 20 the time uniform runs"
    sed -i '/^style_shader_fps/d' "$theme_file"
    rm "$shader_dir/post.frag"
    reread_theme
    wait_for 20 pixel_is 304050
    [ "$(pixel)" = 304050 ] || fail "time: the background is $(pixel) after the shader is gone, expected 304050"
    quit_5ed "theme reload"
else
    echo "SKIP: theme reload: grim is not installed"
fi

mkdir -p "$WORK/nofont"
cp "$BUILD/5ed" "$WORK/nofont/5ed"
(cd "$WORK/nofont" && ./5ed -w 800 600) > "$WORK/5ed.log" 2>&1
status=$?
if [ "$status" -ne 1 ]; then
    fail "fatal error: exit status $status, expected 1"
fi
if ! grep -q '^Fatal Error: Unable to load font: ' "$WORK/5ed.log"; then
    fail "fatal error: no 'Fatal Error: Unable to load font' line on stderr"
fi
echo "PASS: fatal error: message on stderr and exit status 1"
exit 0
