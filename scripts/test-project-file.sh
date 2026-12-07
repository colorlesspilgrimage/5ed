#!/bin/bash
# Runs test_project_file in a fresh scratch folder.
# Usage: scripts/test-project-file.sh <source-root> <build-dir>
set -eu

if [ "$#" -ne 2 ]; then
    echo "FAIL: usage scripts/test-project-file.sh <source-root> <build-dir>"
    exit 1
fi

ROOT=$(cd -- "$1" && pwd)
BUILD=$(cd -- "$2" && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/5ed-project-file.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

"$BUILD/test_project_file" "$WORK" "$ROOT/project.5ed" "$ROOT/ship_files/config.5ed"
