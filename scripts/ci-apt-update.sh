#!/bin/sh
# apt-get update for GitHub's hosted runners. The runner image ships with
# packages.microsoft.com as a source, which 5ed does not use and which
# sometimes answers 403, failing the whole job. Drop that source, and retry
# the rest a few times.
set -eu
for source in /etc/apt/sources.list.d/*; do
    if [ -f "$source" ] && grep -q 'packages\.microsoft\.com' "$source"; then
        sudo rm -f "$source"
    fi
done
for attempt in 1 2 3; do
    if sudo apt-get -o Acquire::Retries=3 update; then
        exit 0
    fi
    echo "apt-get update failed (attempt $attempt of 3)" >&2
    sleep $((attempt * 10))
done
exit 1
