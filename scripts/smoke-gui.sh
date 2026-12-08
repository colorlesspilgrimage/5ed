#!/bin/bash
# GUI smoke test. It starts the real 5ed in a virtual X server (Xvfb), types a
# letter with the XTEST extension, saves with Ctrl+S, checks the saved file,
# then quits with Alt+F4 and checks that the process ends with status 0. A last
# step checks that a fatal startup error prints to stderr and exits with 1.
# Usage: scripts/smoke-gui.sh <build-dir>
# The build dir must hold 5ed and xtest_keys (target xtest_keys).
# It needs xvfb-run. Without xvfb-run or xtest_keys it exits with status 77
# (ctest reports a skipped test).
set -u

if [ "$#" -ne 1 ]; then
    echo "FAIL: usage scripts/smoke-gui.sh <build-dir>"
    exit 1
fi

BUILD=$(cd -- "$1" && pwd)
SELF=$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")

if [ -z "${FIVEED_SMOKE_INNER:-}" ]; then
    if ! command -v xvfb-run > /dev/null 2>&1; then
        echo "SKIP: xvfb-run is not installed"
        exit 77
    fi
    if [ ! -x "$BUILD/xtest_keys" ]; then
        echo "SKIP: $BUILD/xtest_keys is not built (cmake --build <dir> --target xtest_keys)"
        exit 77
    fi
    if [ ! -x "$BUILD/5ed" ]; then
        echo "FAIL: $BUILD/5ed is not built"
        exit 1
    fi
    FIVEED_SMOKE_INNER=1 exec xvfb-run -a -s "-screen 0 1280x800x24" "$SELF" "$BUILD"
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-smoke.XXXXXX")
pid=
cleanup() {
    if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
        kill -9 "$pid" 2> /dev/null
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

mkdir -p "$WORK/config" "$WORK/data" "$WORK/files"
printf 'abc\n' > "$WORK/files/hello.txt"

export XDG_CONFIG_HOME=$WORK/config
export XDG_DATA_HOME=$WORK/data
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}
export UBSAN_OPTIONS=${UBSAN_OPTIONS:-print_stacktrace=1}

fail() {
    echo "FAIL: $1"
    echo "---- 5ed output ----"
    cat "$WORK/5ed.log" 2> /dev/null
    exit 1
}

# wait_idle: waits until 5ed has used almost no CPU for 2 seconds in a row, so
# it has finished starting or handling the last keys. A fixed sleep was too
# short for the sanitizer build on a slow machine. It gives up after 90 s.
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

# wait_for <seconds> <command...>: polls the command until it succeeds.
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

# start_5ed <directory> [argument...]: runs 5ed there in the background.
start_5ed() {
    dir=$1
    shift
    (cd "$dir" && exec "$BUILD/5ed" -w 800 600 "$@") > "$WORK/5ed.log" 2>&1 &
    pid=$!
    # Wait for the window to be mapped (keys sent earlier are lost), then for
    # the editor to finish starting and opening the file.
    "$BUILD/xtest_keys" wait-window || fail "the 5ed window did not appear"
    wait_idle
    if ! kill -0 "$pid" 2> /dev/null; then
        fail "5ed ended before the first key"
    fi
}

# quit_5ed <label>: Alt+F4, then wait for the process to end with status 0.
quit_5ed() {
    "$BUILD/xtest_keys" alt+F4 || fail "xtest_keys"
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
    echo "PASS: $1: Alt+F4 quits with status 0"
}

# 1. Open a file, type a letter, save.
start_5ed "$WORK/files" "$WORK/files/hello.txt"
echo "PASS: open file: 5ed started and stays running"

saved_z() {
    [ "$(head -c 4 "$WORK/files/hello.txt")" = "Zabc" ]
}
"$BUILD/xtest_keys" Z ctrl+s || fail "xtest_keys"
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

# 2. setup_new_project in an empty folder (step D of the item 1/2 plan).
mkdir -p "$WORK/newproj"
start_5ed "$WORK/newproj"
# The command asks three questions: build target, output directory (empty means
# ".") and binary output. The binary output needs an answer.
project_written() {
    [ -f "$WORK/newproj/project.5ed" ] && [ -f "$WORK/newproj/build.sh" ]
}
"$BUILD/xtest_keys" alt+x type:setup_new_project Return || fail "xtest_keys"
wait_idle
"$BUILD/xtest_keys" type:main Return Return type:app Return || fail "xtest_keys"
wait_for 30 project_written
if ! kill -0 "$pid" 2> /dev/null; then
    fail "5ed ended during setup_new_project"
fi
if project_written; then
    echo "PASS: setup_new_project wrote project.5ed and build.sh"
else
    ls -la "$WORK/newproj"
    fail "setup_new_project did not write project.5ed and build.sh"
fi
if grep -q "version(2)" "$WORK/newproj/project.5ed"; then
    echo "PASS: setup_new_project wrote version(2)"
else
    fail "project.5ed has no version(2)"
fi
quit_5ed "setup_new_project"

# 3. load_project on this repo's project.5ed (step E of the item 1/2 plan).
# The test cannot read the *messages* buffer. It checks that 5ed lives on and
# that the command lister accepts the command. check-project-file parses the
# same file with the real parser and checks the result.
ROOT=$(cd -- "$(dirname -- "$SELF")/.." && pwd)
mkdir -p "$WORK/repo"
cp "$ROOT/project.5ed" "$WORK/repo/project.5ed"
start_5ed "$WORK/repo"
"$BUILD/xtest_keys" alt+x type:load_project Return || fail "xtest_keys"
wait_idle
if ! kill -0 "$pid" 2> /dev/null; then
    fail "5ed ended during load_project"
fi
echo "PASS: load_project ran and 5ed stays running"
quit_5ed "load_project"

# 4. Bound keys in both key modes. The keys go through the X keycode tables:
# the language table by default, the physical table with bind_by_physical_key.
# Navigation and editing keys, letters and a punctuation key with Ctrl edit
# keys.cpp; the result must be the same in both modes.
keys_result() {
    printf 'abc1\n//de\n2def\n'
}
run_keys() {
    label=$1
    mkdir -p "$WORK/keys"
    printf 'abc\ndef\n' > "$WORK/keys/keys.cpp"
    start_5ed "$WORK/keys" "$WORK/keys/keys.cpp"
    "$BUILD/xtest_keys" End type:1 Down Home type:2 ctrl+l Up Home Delete End BackSpace \
        ctrl+semicolon ctrl+z ctrl+y ctrl+s || fail "xtest_keys"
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

# 5. A fatal startup error prints to stderr and ends with status 1. A copy of
# the binary with no fonts folder next to it cannot load the fallback font.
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
