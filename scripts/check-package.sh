#!/bin/bash
set -uo pipefail

usage() {
    echo "usage: scripts/check-package.sh [--install] <5ed .deb, .rpm or .tar.gz>" >&2
    exit 2
}
install=0
if [ "${1:-}" = --install ]; then
    install=1
    shift
fi
[ $# -eq 1 ] || usage
package=$(cd -- "$(dirname -- "$1")" && pwd)/$(basename -- "$1")
[ -f "$package" ] || usage

root=$(cd -- "$(dirname -- "$0")/.." && pwd)
app_id=$(sed -n 's/^#define APP_ID "\(.*\)"$/\1/p' "$root/src/base/5ed_version.h")
version=$(awk '/^#define (MAJOR|MINOR|PATCH) /{ v = v (v == "" ? "" : ".") $3 } END { print v }' "$root/src/base/5ed_version.h")
failures=0
fail() {
    echo "FAIL: $*"
    failures=$((failures + 1))
}

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

case $package in
    *.deb)
        kind=deb
        dpkg-deb -c "$package" | awk '{ sub(/^\./, "", $6); print $6 }' > "$work/files"
        [ "$(dpkg-deb -f "$package" Package)" = 5ed ] || fail "the package name is not 5ed"
        [ "$(dpkg-deb -f "$package" Version)" = "$version" ] || fail "the package version is not $version"
        depends=$(dpkg-deb -f "$package" Depends)
        for lib in libc6 libwayland-client0 libwayland-egl1 libwayland-cursor0 libxkbcommon0 libfreetype6 libegl1 libopengl0; do
            case ", $depends," in
                *", $lib "*|*", $lib,"*) ;;
                *) fail "Depends lacks $lib: $depends" ;;
            esac
        done
        ;;
    *.rpm)
        kind=rpm
        rpm -qpl "$package" > "$work/files"
        [ "$(rpm -qp --qf '%{NAME} %{VERSION}' "$package")" = "5ed $version" ] || fail "the package is not 5ed $version"
        requires=$(rpm -qp --requires "$package")
        for lib in libwayland-client.so.0 libwayland-egl.so.1 libwayland-cursor.so.0 libxkbcommon.so.0 libfreetype.so.6 libEGL.so.1 libOpenGL.so.0; do
            grep -q "^$lib()" <<< "$requires" || fail "Requires lacks $lib"
        done
        ;;
    *.tar.gz)
        kind=tar
        top=5ed-$version-linux-x86_64
        tar -tzf "$package" > "$work/list" || fail "cannot list the tarball"
        grep -v "^$top/" "$work/list" | grep -q . && fail "the tarball has entries outside $top/"
        sed -n "s|^$top||p" "$work/list" | sed 's|/$||' > "$work/files"
        ;;
    *)
        usage
        ;;
esac

expect() {
    grep -Eqx "$1" "$work/files" || fail "missing $1"
}
prefix='(/usr)?'
expect "$prefix/bin/5ed"
for f in 5ed config.5ed bindings.5ed fonts/LICENSES.txt fonts/liberation-mono.ttf fonts/adwaita-mono.ttf fonts/Inconsolata-Regular.ttf \
         fonts/BarlowCondensed-SemiBold.ttf fonts/MartianMono-Condensed.ttf \
         themes/theme-5ed.5ed shaders/ui.frag; do
    expect "$prefix/lib(64|/x86_64-linux-gnu)?/5ed/$f"
done
expect "$prefix/share/applications/$app_id.desktop"
expect "$prefix/share/metainfo/$app_id.metainfo.xml"
for size in 48 128 256; do
    expect "$prefix/share/icons/hicolor/${size}x${size}/apps/$app_id.png"
done
expect "$prefix/share/doc/5ed/(LICENSE|copyright)"
expect "$prefix/share/doc/5ed/wayland-protocols/xdg-shell.xml"

if [ "$install" = 1 ]; then
    case $kind in
        deb)
            export DEBIAN_FRONTEND=noninteractive
            apt-get install -y -qq "$package" > "$work/install.log" 2>&1 || { cat "$work/install.log"; fail "apt-get install failed"; }
            run=/usr/bin/5ed
            ;;
        rpm)
            if command -v dnf > /dev/null; then
                dnf install -y -q "$package" > "$work/install.log" 2>&1 || { cat "$work/install.log"; fail "dnf install failed"; }
            else
                zypper --non-interactive --no-gpg-checks install "$package" > "$work/install.log" 2>&1 || { cat "$work/install.log"; fail "zypper install failed"; }
            fi
            run=/usr/bin/5ed
            ;;
        tar)
            tar -xzf "$package" -C "$work" || fail "cannot extract the tarball"
            run=$work/$top/bin/5ed
            ;;
    esac
    shown=$("$run" --version 2>&1) || fail "$run --version failed: $shown"
    [ "$shown" = "5ed $version" ] || fail "$run --version printed '$shown'"
    if command -v ldd > /dev/null; then
        missing=$(ldd "$(readlink -f "$run")" 2>&1 | grep "not found")
        [ -z "$missing" ] || fail "missing libraries: $missing"
    fi
fi

if [ "$failures" -ne 0 ]; then
    echo "$(basename -- "$package"): $failures checks failed"
    exit 1
fi
echo "PASS: $(basename -- "$package")"
