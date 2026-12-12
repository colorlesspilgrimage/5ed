#!/bin/bash
# Preserve the workload even after the C++ editor is retired.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
revision=$(cat "$root/tests/reference/revision")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
git -C "$root" archive "$revision" src | tar -x -C "$work"
export FIVEED_BENCH_ROOT="$work"
"$root/scripts/bench.sh" "$@"
