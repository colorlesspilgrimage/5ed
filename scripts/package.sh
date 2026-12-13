#!/bin/bash
set -euo pipefail

usage() {
    echo "usage: scripts/package.sh [--editor cpp|rust] deb|rpm|tar <out-dir> [build-dir]" >&2
    echo "       FIVEED_EDITOR=cpp selects the legacy C++ editor too. The default is rust." >&2
    exit 2
}
editor=${FIVEED_EDITOR:-rust}
while [ $# -gt 0 ]; do
    case $1 in
        --editor)
            [ $# -ge 2 ] || usage
            editor=$2
            shift 2
            ;;
        --editor=*)
            editor=${1#--editor=}
            shift
            ;;
        *)
            break
            ;;
    esac
done
if [ "$editor" != cpp ] && [ "$editor" != rust ]; then
    echo "scripts/package.sh: the editor must be cpp or rust, not '$editor'" >&2
    exit 2
fi
if [ $# -lt 2 ] || { [ "$1" != deb ] && [ "$1" != rpm ] && [ "$1" != tar ]; }; then
    usage
fi
kind=$1
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
mkdir -p -- "$2"
out=$(cd -- "$2" && pwd)
default_build=$root/build-package-$kind
if [ "$editor" = rust ]; then
    default_build=$root/build-package-$kind-rust
fi
build=${3:-$default_build}

prefix=/usr
if [ "$kind" = tar ]; then
    prefix=/usr/local
fi
cmake -S "$root" -B "$build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DFIVEED_EDITOR="$editor"
if [ "$editor" = rust ]; then
    # The default target builds cargo's release binary and skips the C++ editor.
    cmake --build "$build" -j"$(nproc)"
    binary=$build/cargo-target/release/5ed-rs
    # Accept 2.0.0 and pre-release forms such as 2.0.0-dev.
    version_pattern='[0-9][0-9.]*\(-[0-9A-Za-z.]*\)\{0,1\}'
else
    cmake --build "$build" -j"$(nproc)" --target 5ed
    binary=$build/5ed
    version_pattern='[0-9][0-9.]*'
fi
version=$("$binary" --version | sed -n "s/^5ed \\($version_pattern\\)\$/\\1/p")
if [ -z "$version" ]; then
    echo "FAIL: could not read the version from $binary --version" >&2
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
