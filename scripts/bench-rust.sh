#!/bin/bash
# Run the frozen workloads in a disposable staging directory. Keep the
# development executable and CMake's 5ed in their original locations.
set -euo pipefail
if [ "$#" -ne 3 ]; then
    echo "usage: scripts/bench-rust.sh <5ed-rs> <wl_keys> <output.tsv>" >&2
    exit 1
fi
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -- "$1" "$work/5ed"
ln -s -- "$(realpath "$2")" "$work/wl_keys"
ln -s -- "$root"/ship_files/* "$work/"
"$root/scripts/bench-reference.sh" "$work" "$3"
awk -F '\t' '
    NF != 4 || $3 !~ /^[0-9]+([.][0-9]+)?$/ { print "invalid measurement: " $0 > "/dev/stderr"; bad=1 }
    END { if (NR==0 || bad) exit 1 }
' "$3"
