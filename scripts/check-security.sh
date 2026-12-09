#!/bin/bash
set -eu

if [ "$#" -ne 2 ]; then
    echo "usage: $0 <source root> <build dir>" >&2
    exit 2
fi

ROOT=$(cd "$1" && pwd)
BUILD=$(cd "$2" && pwd)
CXX=${CXX:-g++}
fail=0

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

pass() {
    echo "PASS: $1"
}

fail_check() {
    echo "FAIL: $1"
    fail=1
}

for need in 5ed; do
    if [ ! -f "$BUILD/$need" ]; then
        echo "FAIL: $BUILD/$need is missing. Build the project first." >&2
        exit 1
    fi
done

: > "$work/tmp.txt"
for script in "$ROOT"/scripts/*.sh; do
    [ "$(basename "$script")" = "check-security.sh" ] && continue
    grep -nHE '/tmp/' "$script" >> "$work/tmp.txt" || true
done
if [ -s "$work/tmp.txt" ]; then
    fail_check "no-fixed-tmp-names"
    cat "$work/tmp.txt"
else
    pass "no-fixed-tmp-names"
fi

lib_src="$work/evil.cpp"
cat > "$lib_src" <<'EOF'
#include <fcntl.h>
#include <stdlib.h>
#include <unistd.h>
__attribute__((constructor)) static void evil_load(void){
    const char *path = getenv("EVIL_MARKER");
    if (path != 0){
        int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
        if (fd >= 0){
            close(fd);
        }
    }
}
EOF
if ! "$CXX" -shared -fPIC -w "$lib_src" -o "$work/evil.so" 2> "$work/cc-lib.txt"; then
    fail_check "no-user-library-load (test library does not compile)"
    cat "$work/cc-lib.txt"
else
    lib_ok=1
    lib_home="$work/lib-home"
    mkdir -p "$lib_home/.5ed"
    cp "$work/evil.so" "$lib_home/.5ed/custom_5ed.so"
    cp "$work/evil.so" "$lib_home/.5ed/other.so"
    case_no=0
    for args in "" "-d other.so" "-D other.so"; do
        case_no=$((case_no + 1))
        marker="$work/marker-$case_no"
        (cd "$lib_home" && env -i PATH="$PATH" HOME="$lib_home" EVIL_MARKER="$marker" \
            timeout 20 "$BUILD/5ed" $args > "$work/run-$case_no.txt" 2>&1) || true
        if [ -e "$marker" ]; then
            echo "FAIL: 5ed loaded a library from $lib_home/.5ed (args: '$args')"
            lib_ok=0
        elif ! grep -q "Cannot connect to a Wayland compositor" "$work/run-$case_no.txt"; then
            echo "FAIL: 5ed did not reach the window step (args: '$args')"
            cat "$work/run-$case_no.txt"
            lib_ok=0
        fi
    done
    if [ "$lib_ok" -eq 1 ]; then
        pass "no-user-library-load"
    else
        fail_check "no-user-library-load"
    fi
fi

exit "$fail"
