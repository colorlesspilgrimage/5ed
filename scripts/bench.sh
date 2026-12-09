#!/bin/bash
# Benchmarks: runs the real 5ed through fixed scenes in a headless sway and writes one table.
# Usage: scripts/bench.sh <build-dir> [result-file]
#        scripts/bench.sh --compare <old-result-file> <new-result-file>
# The build dir must hold 5ed and wl_keys (cmake --build <dir> --target build-tests). Use a
# Release build for numbers you compare. It needs sway, swaymsg and git (git only for the
# git panel scene). The table goes to standard output and to the result file (default
# ${TMPDIR:-/tmp}/5ed-bench.txt). A line is: scene, metric, value, unit.
#
# How it measures: 5ed writes one row per frame when FIVEED_BENCH=<file> is set (the wall
# clock time, the time of app_step and the time of the draw calls and the swap), and its peak
# resident size at the end. The script cuts the rows by the wall clock time of each action.
# The step and draw times are milliseconds of the main thread. The window is software
# rendered (Mesa llvmpipe), so the draw time is the time the program spends in the draw
# calls and not the time of a GPU. A key press is 150 ms apart in wl_keys, so the time of a
# scene is not a measure; read the frame times.
#
# The numbers depend on the machine. Compare two runs on one machine, one after the other,
# and run each twice: a change under 10 percent is noise. --compare prints both values and
# the ratio of two result files.
#
# Scenes: startup (an empty editor), open_large (a 200k line C++ file), scroll (page keys
# and the wheel), reload (the file changes on disk), search (incremental search), lister (the
# command lister filter), type, undo, idle_files (50 open files, nothing happening),
# code_tree (open_all_code_recursive on a tree), agent_output (an agent pane under 20 MB of
# output), git_panel (the git panel on a repository with 3000 files and 1500 commits).
# FIVEED_BENCH_SCENES="startup scroll" runs only those (open_large is needed by scroll, reload,
# search, lister, type and undo, and runs for them).
set -u

if [ "${1:-}" = "--compare" ]; then
    if [ "$#" -ne 3 ]; then
        echo "FAIL: usage scripts/bench.sh --compare <old-result-file> <new-result-file>"
        exit 1
    fi
    awk -F'\t' '
        NR == FNR { old[$1 "\t" $2] = $3; unit[$1 "\t" $2] = $4; next }
        {
            key = $1 "\t" $2
            if (key in old && old[key] + 0 > 0) {
                ratio = $3 / old[key]
                note = ""
                if (ratio > 1.10) note = "  slower"
                if (ratio < 0.90) note = "  faster"
                printf "%-14s %-26s %12s %12s %7.2fx %s%s\n", $1, $2, old[key], $3, ratio, unit[key], note
            } else {
                printf "%-14s %-26s %12s %12s %8s %s\n", $1, $2, (key in old) ? old[key] : "-", $3, "", $4
            }
        }' "$2" "$3"
    exit 0
fi

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "FAIL: usage scripts/bench.sh <build-dir> [result-file]"
    exit 1
fi
BUILD=$(cd -- "$1" && pwd)
RESULT=${2:-${TMPDIR:-/tmp}/5ed-bench.txt}
SELF=$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")
ROOT=$(cd -- "$(dirname -- "$SELF")/.." && pwd)
SCENES=${FIVEED_BENCH_SCENES:-"startup open_large scroll reload search lister type undo idle_files code_tree agent_output git_panel"}

for tool in sway swaymsg; do
    if ! command -v "$tool" > /dev/null 2>&1; then
        echo "SKIP: $tool is not installed"
        exit 77
    fi
done
for exe in 5ed wl_keys; do
    if [ ! -x "$BUILD/$exe" ]; then
        echo "FAIL: $BUILD/$exe is not built (cmake --build <dir> --target build-tests)"
        exit 1
    fi
done

WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-bench.XXXXXX")
chmod 700 "$WORK"
pid=
sway_pid=
cleanup() {
    [ -n "$pid" ] && kill -9 "$pid" 2> /dev/null
    if [ -n "$sway_pid" ]; then
        kill "$sway_pid" 2> /dev/null
        wait "$sway_pid" 2> /dev/null
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

fail() {
    echo "FAIL: $1"
    tail -n 5 "$WORK/5ed.log" 2> /dev/null
    exit 1
}

# ---------------------------------------------------------------------------
# A headless sway with no decorations (see smoke-gui.sh).
mkdir "$WORK/run" "$WORK/config" "$WORK/data" "$WORK/files"
chmod 700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
export XDG_CONFIG_HOME=$WORK/config
export XDG_DATA_HOME=$WORK/data
export HOME=$WORK
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0}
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
[ -n "${WAYLAND_DISPLAY:-}" ] && [ -n "$SWAYSOCK" ] || fail "sway did not start"

# ---------------------------------------------------------------------------
# Helpers.
: > "$RESULT"
now_ms() { echo $(( $(date +%s%N) / 1000000 )); }
now_us() { echo $(( $(date +%s%N) / 1000 )); }
mark() { MARK_US=$(now_us); }
KEYS=$BUILD/wl_keys

emit() {
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >> "$RESULT"
}

want() {
    case " $SCENES " in *" $1 "*) return 0;; esac
    return 1
}

window_mapped() { swaymsg -t get_tree 2> /dev/null | grep -q '"app_id": "5ed"'; }
window_gone() { ! window_mapped; }
wait_for() {
    limit=$1
    shift
    for _ in $(seq 1 "$limit"); do
        "$@" && return 0
        sleep 1
    done
    "$@"
}

cpu_ticks() { awk '{ print $14 + $15 }' "/proc/$pid/stat" 2> /dev/null; }

# settle <ref-ms> <ticks>: waits until the program has used no CPU for 1 s, polling each
# 100 ms (a CPU tick is 10 ms). SETTLE_MS is the time from ref-ms (a wall clock time in
# milliseconds) to the last CPU use, at most 120 s. ticks is the CPU time at ref-ms: 0 for the
# launch of the program, else the value of cpu_ticks taken at ref-ms. The window has to be
# mapped too.
settle() {
    ref=$1
    last=$2
    last_change=$ref
    start=$(now_ms)
    while :; do
        sleep 0.1
        cur=$(cpu_ticks)
        t=$(now_ms)
        [ -n "$cur" ] || break
        if [ "$cur" != "$last" ]; then
            last=$cur
            last_change=$t
        fi
        if [ $((t - last_change)) -ge 1000 ] && window_mapped; then
            break
        fi
        [ $((t - start)) -ge 120000 ] && break
    done
    SETTLE_MS=$((last_change - ref))
}
# settle_launch: after start_5ed. settle_now: after an action (the time is from now).
settle_launch() { settle $((LAUNCH_US / 1000)) 0; }
settle_now() { settle "$(now_ms)" "$(cpu_ticks)"; }

# start_5ed <dir> [argument...]: runs 5ed there. LAUNCH_US is the wall clock time of the launch.
start_5ed() {
    dir=$1
    shift
    rm -f "$WORK/frames.tsv"
    LAUNCH_US=$(now_us)
    (cd "$dir" && FIVEED_BENCH="$WORK/frames.tsv" exec "$BUILD/5ed" -w 800 600 "$@") > "$WORK/5ed.log" 2>&1 &
    pid=$!
}

quit_5ed() {
    # A busy machine can make the first key press arrive before the window takes keys, so
    # the key is sent a second time before the run is given up.
    for attempt in 1 2; do
        "$KEYS" alt+F4 || fail "wl_keys"
        for _ in $(seq 1 150); do
            kill -0 "$pid" 2> /dev/null || break
            sleep 0.1
        done
        kill -0 "$pid" 2> /dev/null || break
    done
    if kill -0 "$pid" 2> /dev/null; then
        [ -n "${FIVEED_BENCH_SHOT:-}" ] && command -v grim > /dev/null 2>&1 && grim "$FIVEED_BENCH_SHOT"
        fail "5ed did not end after Alt+F4"
    fi
    wait "$pid" 2> /dev/null
    pid=
    wait_for 10 window_gone
}

# The frame file is written when 5ed ends, so a window is noted with note_stats while the
# editor runs and read with flush_stats after quit_5ed.
NOTES=()
note_stats() { NOTES+=("$1 $2 $3 $4"); }
flush_stats() {
    for note in "${NOTES[@]+"${NOTES[@]}"}"; do
        # shellcheck disable=SC2086
        frame_stats $note
    done
    NOTES=()
}

# frame_stats <scene> <label> <from-us> <to-us>: step and draw time of the frames in the window.
frame_stats() {
    scene=$1
    label=$2
    awk -F'\t' -v a="$3" -v b="$4" '!/^#/ && $1 >= a && $1 <= b { printf "%.3f %.3f\n", $2/1000, $3/1000 }' "$WORK/frames.tsv" > "$WORK/win.txt"
    n=$(wc -l < "$WORK/win.txt")
    emit "$scene" "${label}_frames" "$n" frames
    if [ "$n" -gt 0 ]; then
        for col in 1 2; do
            if [ "$col" = 1 ]; then what=step; else what=draw; fi
            awk -v c=$col '{ print $c }' "$WORK/win.txt" | sort -n > "$WORK/col.txt"
            p50=$(awk -v n="$n" 'NR == int((n + 1) / 2) { print; exit }' "$WORK/col.txt")
            p95=$(awk -v n="$n" 'BEGIN { k = int(0.95 * n + 0.999) } NR == k { print; exit }' "$WORK/col.txt")
            max=$(tail -n 1 "$WORK/col.txt")
            total=$(awk '{ s += $1 } END { printf "%.1f", s }' "$WORK/col.txt")
            emit "$scene" "${label}_${what}_p50" "$p50" ms
            emit "$scene" "${label}_${what}_p95" "${p95:-$max}" ms
            emit "$scene" "${label}_${what}_max" "$max" ms
            emit "$scene" "${label}_${what}_total" "$total" ms
        done
    fi
}

first_frame_ms() {
    first=$(awk -F'\t' '!/^#/ { print $1; exit }' "$WORK/frames.tsv")
    [ -n "$first" ] && echo $(( (first - LAUNCH_US) / 1000 ))
}

peak_rss_mb() {
    kb=$(awk '/^# peak_rss_kb/ { print $3 }' "$WORK/frames.tsv")
    [ -n "$kb" ] && echo $(( kb / 1024 ))
}

# ---------------------------------------------------------------------------
# Data.
# A C++ file of about 200,000 lines: the sources of this repository, repeated.
make_big() {
    : > "$WORK/files/big.cpp"
    sources=$(cd "$ROOT" && find src -name '*.cpp' -not -path '*/lexer_data/*' | sort)
    while [ "$(wc -l < "$WORK/files/big.cpp")" -lt 200000 ]; do
        for f in $sources; do
            cat "$ROOT/$f" >> "$WORK/files/big.cpp"
            [ "$(wc -l < "$WORK/files/big.cpp")" -ge 200000 ] && break
        done
    done
}

# ---------------------------------------------------------------------------
# startup
if want startup; then
    mkdir -p "$WORK/empty"
    start_5ed "$WORK/empty"
    settle_launch
    startup_settled=$SETTLE_MS
    quit_5ed
    emit startup first_frame "$(first_frame_ms)" ms
    emit startup settled "$startup_settled" ms
    emit startup peak_rss "$(peak_rss_mb)" MB
    echo "done: startup" >&2
fi

# ---------------------------------------------------------------------------
# The scenes that use the large file run in one editor, in order.
big_scenes=
for s in open_large scroll reload search lister type undo; do
    want "$s" && big_scenes=1
done
if [ -n "$big_scenes" ]; then
    make_big
    emit open_large file_lines "$(wc -l < "$WORK/files/big.cpp")" lines
    emit open_large file_size "$(( $(wc -c < "$WORK/files/big.cpp") / 1024 ))" KB
    start_5ed "$WORK/files" big.cpp
    settle_launch
    SETTLE_OPEN=$SETTLE_MS
    open_end=$(now_us)
    echo "done: open_large (load)" >&2

    # scroll: Control+PageUp goes to the start, then 40 PageDown keys and 30 wheel steps.
    if want scroll; then
        args=(ctrl+Page_Up)
        for _ in $(seq 1 40); do args+=(Page_Down); done
        args+=(mouse:move:400,300)
        for _ in $(seq 1 30); do args+=(mouse:wheel:down); done
        mark; t0=$MARK_US
        "$KEYS" "${args[@]}" || fail "wl_keys"
        settle_now
        note_stats scroll scroll "$t0" "$(now_us)"
        echo "done: scroll" >&2
    fi

    # reload: the file changes on disk (a line added at the end). The buffer has no changes.
    if want reload; then
        mark; t0=$MARK_US
        echo "// bench reload" >> "$WORK/files/big.cpp"
        settle_now
        note_stats reload reload "$t0" "$(now_us)"
        emit reload settled "$SETTLE_MS" ms
        echo "done: reload" >&2
    fi

    # search: Control+F, a word that is common, then Escape.
    if want search; then
        mark; t0=$MARK_US
        "$KEYS" ctrl+Page_Up ctrl+f type:static Return Return Return Escape || fail "wl_keys"
        settle_now
        note_stats search search "$t0" "$(now_us)"
        echo "done: search" >&2
    fi

    # lister: the command lister, a filter, Escape.
    if want lister; then
        mark; t0=$MARK_US
        "$KEYS" alt+x type:line BackSpace BackSpace type:ne Escape || fail "wl_keys"
        settle_now
        note_stats lister lister "$t0" "$(now_us)"
        echo "done: lister" >&2
    fi

    # type: 120 characters in the large file, one at a time.
    if want type || want undo; then
        mark; t0=$MARK_US
        args=()
        for _ in 1 2 3 4 5 6; do args+=(type:hello_world_this_is_text); done
        "$KEYS" ctrl+Page_Up Down Down Down "${args[@]}" || fail "wl_keys"
        settle_now
        want type && note_stats type type "$t0" "$(now_us)"
        echo "done: type" >&2
    fi

    # undo: 40 undo keys.
    if want undo; then
        args=()
        for _ in $(seq 1 40); do args+=(ctrl+z); done
        mark; t0=$MARK_US
        "$KEYS" "${args[@]}" || fail "wl_keys"
        settle_now
        note_stats undo undo "$t0" "$(now_us)"
        echo "done: undo" >&2
    fi

    # The typing left unsaved changes: save, so that Alt+F4 ends the program.
    "$KEYS" ctrl+s || fail "wl_keys"
    settle_now
    quit_5ed
    emit open_large first_frame "$(first_frame_ms)" ms
    emit open_large settled "$SETTLE_OPEN" ms
    frame_stats open_large load "$LAUNCH_US" "$open_end"
    flush_stats
    emit open_large peak_rss "$(peak_rss_mb)" MB
fi

# ---------------------------------------------------------------------------
# idle_files: 50 files open, nothing happens. The CPU time of the process over 8 s.
if want idle_files; then
    mkdir -p "$WORK/many"
    for i in $(seq 1 50); do
        sed -n '1,200p' "$ROOT/src/custom/5ed_helper.cpp" > "$WORK/many/f$i.cpp"
    done
    start_5ed "$WORK/many" f1.cpp f2.cpp f3.cpp f4.cpp f5.cpp f6.cpp f7.cpp f8.cpp f9.cpp f10.cpp f11.cpp f12.cpp f13.cpp f14.cpp f15.cpp f16.cpp f17.cpp f18.cpp f19.cpp f20.cpp f21.cpp f22.cpp f23.cpp f24.cpp f25.cpp f26.cpp f27.cpp f28.cpp f29.cpp f30.cpp f31.cpp f32.cpp f33.cpp f34.cpp f35.cpp f36.cpp f37.cpp f38.cpp f39.cpp f40.cpp f41.cpp f42.cpp f43.cpp f44.cpp f45.cpp f46.cpp f47.cpp f48.cpp f49.cpp f50.cpp
    settle_launch
    emit idle_files settled "$SETTLE_MS" ms
    a=$(cpu_ticks)
    sleep 8
    b=$(cpu_ticks)
    emit idle_files cpu_per_second "$(( (b - a) * 10 / 8 ))" ms
    quit_5ed
    emit idle_files peak_rss "$(peak_rss_mb)" MB
    echo "done: idle_files" >&2
fi

# ---------------------------------------------------------------------------
# code_tree: open_all_code_recursive on a tree of 600 C++ files (the repository sources, copied).
if want code_tree; then
    mkdir -p "$WORK/tree"
    n=0
    for copy in 1 2 3; do
        for f in $(cd "$ROOT" && find src -name '*.cpp' -o -name '*.h' | grep -v lexer_data); do
            d="$WORK/tree/c$copy/$(dirname "$f")"
            mkdir -p "$d"
            cp "$ROOT/$f" "$d/"
            n=$((n + 1))
        done
    done
    emit code_tree files "$n" files
    start_5ed "$WORK/tree"
    settle_launch
    mark; t0=$MARK_US
    "$KEYS" alt+x type:open_all_code_recursive Return || fail "wl_keys"
    settle_now
    emit code_tree settled "$SETTLE_MS" ms
    note_stats code_tree open_all "$t0" "$(now_us)"
    quit_5ed
    flush_stats
    emit code_tree peak_rss "$(peak_rss_mb)" MB
    echo "done: code_tree" >&2
fi

# ---------------------------------------------------------------------------
# agent_output: an agent pane under 20 MB of output. The agent prints the file, writes a
# marker file and waits.
if want agent_output; then
    mkdir -p "$WORK/agent" "$WORK/config/5ed"
    awk 'BEGIN { for (i = 1; i <= 250000; i++) printf "line %d the quick brown fox jumps over the lazy dog and keeps running 0123456789\n", i }' > "$WORK/agent/output.txt"
    sed '/^agents = {/,$d' "$BUILD/config.5ed" > "$WORK/config/5ed/config.5ed"
    cat >> "$WORK/config/5ed/config.5ed" << CONF
agents = {
    .bench = { .command = "sh", .args = { "-c", "cat $WORK/agent/output.txt; touch $WORK/agent/done; sleep 600" } },
};
CONF
    printf 'x\n' > "$WORK/agent/a.txt"
    start_5ed "$WORK/agent" a.txt
    settle_launch
    mark; t0=$MARK_US
    "$KEYS" alt+a Return || fail "wl_keys"
    agent_done() { [ -e "$WORK/agent/done" ]; }
    wait_for 120 agent_done
    done_ms=$(( ($(now_us) - t0) / 1000 ))
    settle_now
    emit agent_output output_size "$(( $(wc -c < "$WORK/agent/output.txt") / 1024 / 1024 ))" MB
    emit agent_output time_to_print "$done_ms" ms
    emit agent_output settled "$SETTLE_MS" ms
    note_stats agent_output output "$t0" "$(now_us)"
    quit_5ed
    flush_stats
    emit agent_output peak_rss "$(peak_rss_mb)" MB
    rm -rf "$WORK/config/5ed"
    echo "done: agent_output" >&2
fi

# ---------------------------------------------------------------------------
# git_panel: a repository with 3000 files and 1500 commits, then Alt+G.
if want git_panel; then
    if command -v git > /dev/null 2>&1; then
        mkdir -p "$WORK/repo"
        (
            cd "$WORK/repo" || exit 1
            export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Bench GIT_AUTHOR_EMAIL=b@example.com GIT_COMMITTER_NAME=Bench GIT_COMMITTER_EMAIL=b@example.com
            git init -q -b main . || exit 1
            {
                for c in $(seq 1 1500); do
                    printf 'commit refs/heads/main\ncommitter Bench <b@example.com> %d +0000\ndata 12\ncommit %05d\n' $((1700000000 + c * 60)) "$c"
                    if [ "$c" -eq 1 ]; then
                        for f in $(seq 1 3000); do
                            printf 'M 100644 inline dir%d/file%d.txt\ndata 15\nfile %05d one\n' $((f % 60)) "$f" "$f"
                        done
                    else
                        printf 'M 100644 inline dir%d/file%d.txt\ndata 21\nfile %05d rev %05d\n' $((c % 60)) "$c" "$c" "$c"
                    fi
                done
            } | git fast-import --quiet 2> /dev/null || exit 1
            git checkout -q -f main 2> /dev/null || exit 1
            echo "changed" >> dir1/file1.txt
        ) || fail "git panel: could not make the repository"
        emit git_panel commits "$(cd "$WORK/repo" && git rev-list --count HEAD)" commits
        emit git_panel files "$(cd "$WORK/repo" && git ls-files | wc -l)" files
        start_5ed "$WORK/repo" dir1/file1.txt
        settle_launch
        mark; t0=$MARK_US
        "$KEYS" alt+g || fail "wl_keys"
        settle_now
        emit git_panel settled "$SETTLE_MS" ms
        note_stats git_panel open "$t0" "$(now_us)"
        mark; t0=$MARK_US
        "$KEYS" 4 j j j j j j j j || fail "wl_keys"
        settle_now
        note_stats git_panel browse "$t0" "$(now_us)"
        quit_5ed
        flush_stats
        emit git_panel peak_rss "$(peak_rss_mb)" MB
        echo "done: git_panel" >&2
    else
        echo "skip: git_panel (git is not installed)" >&2
    fi
fi

# ---------------------------------------------------------------------------
echo
printf '%-14s %-26s %12s  %s\n' scene metric value unit
awk -F'\t' '{ printf "%-14s %-26s %12s  %s\n", $1, $2, $3, $4 }' "$RESULT"
exit 0
