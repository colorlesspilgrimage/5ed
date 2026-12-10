#!/bin/bash
set -euo pipefail

if [ $# -lt 2 ] || { [ "$1" != deb ] && [ "$1" != rpm ] && [ "$1" != tar ]; }; then
    echo "usage: scripts/package.sh deb|rpm|tar <out-dir> [build-dir]" >&2
    exit 2
fi
kind=$1
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
mkdir -p -- "$2"
out=$(cd -- "$2" && pwd)
build=${3:-$root/build-package-$kind}

prefix=/usr
if [ "$kind" = tar ]; then
    prefix=/usr/local
fi
cmake -S "$root" -B "$build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix"
cmake --build "$build" -j"$(nproc)" --target 5ed
version=$("$build/5ed" --version | sed -n 's/^5ed \([0-9][0-9.]*\)$/\1/p')
if [ -z "$version" ]; then
    echo "FAIL: could not read the version from $build/5ed --version" >&2
    exit 1
fi

case $kind in
    deb|rpm)
        generator=DEB
        if [ "$kind" = rpm ]; then
            generator=RPM
        fi
        (cd "$build" && cpack -G "$generator" -B "$out")
        rm -rf -- "$out/_CPack_Packages"
        ;;
    tar)
        name=5ed-$version-linux-x86_64
        stage=$build/stage
        rm -rf -- "$stage"
        cmake --install "$build" --prefix "$stage/$name" --strip
        tar -C "$stage" --sort=name --owner=0 --group=0 --numeric-owner \
            --mtime="@${SOURCE_DATE_EPOCH:-0}" -czf "$out/$name.tar.gz" "$name"
        ;;
esac
ls -l -- "$out"
