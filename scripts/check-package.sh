#!/bin/bash
set -uo pipefail

usage() {
    echo "usage: scripts/check-package.sh [--editor cpp|rust] [--install] <5ed .deb, .rpm or .tar.gz>" >&2
    echo "       FIVEED_EDITOR=rust selects the Rust editor too. The default is cpp." >&2
    exit 2
}
editor=${FIVEED_EDITOR:-cpp}
install=0
while [ $# -gt 0 ]; do
    case $1 in
        --install)
            install=1
            shift
            ;;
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
[ "$editor" = cpp ] || [ "$editor" = rust ] || usage
[ $# -eq 1 ] || usage
package=$(cd -- "$(dirname -- "$1")" && pwd)/$(basename -- "$1")
[ -f "$package" ] || usage

root=$(cd -- "$(dirname -- "$0")/.." && pwd)
app_id=$(sed -n 's/^#define APP_ID "\(.*\)"$/\1/p' "$root/src/base/5ed_version.h")
# $version is what --version prints and what the tarball directory uses. $pkg_version is the
# deb and rpm metadata form: the Rust workspace version 2.0.0-dev becomes 2.0.0~dev there.
if [ "$editor" = rust ]; then
    version=$(sed -n 's/^version = "\([0-9][0-9.]*\(-[0-9A-Za-z.]*\)\{0,1\}\)"$/\1/p' "$root/Cargo.toml" | head -n 1)
else
    version=$(awk '/^#define (MAJOR|MINOR|PATCH) /{ v = v (v == "" ? "" : ".") $3 } END { print v }' "$root/src/base/5ed_version.h")
fi
if [ -z "$version" ]; then
    echo "FAIL: cannot read the expected version" >&2
    exit 2
fi
pkg_version=${version//-/\~}
# Libraries the packages must name. The Rust editor opens the Wayland, xkbcommon and EGL libraries
# with dlopen, so neither shlibdeps nor rpm sees them and the packages list them by hand. It loads
# OpenGL through EGL and reads cursor themes itself, so it needs no libOpenGL or libwayland-cursor.
deb_libs="libc6 libwayland-client0 libwayland-egl1 libwayland-cursor0 libxkbcommon0 libfreetype6 libegl1 libopengl0"
rpm_libs="libwayland-client.so.0 libwayland-egl.so.1 libwayland-cursor.so.0 libxkbcommon.so.0 libfreetype.so.6 libEGL.so.1 libOpenGL.so.0"
dlopened_libs=
if [ "$editor" = rust ]; then
    deb_libs="libc6 libwayland-client0 libwayland-egl1 libxkbcommon0 libfreetype6 libegl1"
    rpm_libs="libwayland-client.so.0 libwayland-egl.so.1 libxkbcommon.so.0 libfreetype.so.6 libEGL.so.1"
    dlopened_libs="libwayland-client.so.0 libwayland-egl.so.1 libxkbcommon.so.0 libEGL.so.1"
fi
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
        [ "$(dpkg-deb -f "$package" Version)" = "$pkg_version" ] || fail "the package version is not $pkg_version"
        depends=$(dpkg-deb -f "$package" Depends)
        for lib in $deb_libs; do
            case ", $depends," in
                *", $lib "*|*", $lib,"*) ;;
                *) fail "Depends lacks $lib: $depends" ;;
            esac
        done
        ;;
    *.rpm)
        kind=rpm
        rpm -qpl "$package" > "$work/files"
        [ "$(rpm -qp --qf '%{NAME} %{VERSION}' "$package")" = "5ed $pkg_version" ] || fail "the package is not 5ed $pkg_version"
        requires=$(rpm -qp --requires "$package")
        for lib in $rpm_libs; do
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
    # ldd cannot see libraries that are opened at run time, so look them up in the loader cache.
    if [ -n "$dlopened_libs" ]; then
        ldconfig_bin=$(command -v ldconfig || ls /sbin/ldconfig /usr/sbin/ldconfig 2> /dev/null | head -n 1)
        if [ -z "$ldconfig_bin" ]; then
            fail "ldconfig is not available to look up the libraries opened at run time"
        else
            cache=$("$ldconfig_bin" -p 2> /dev/null)
            for lib in $dlopened_libs; do
                grep -Eq "^[[:space:]]*${lib//./\\.} \\(.*x86-64" <<< "$cache" || fail "the loader cannot find $lib, which 5ed opens at run time"
            done
        fi
    fi
fi

if [ "$failures" -ne 0 ]; then
    echo "$(basename -- "$package"): $failures checks failed"
    exit 1
fi
echo "PASS: $(basename -- "$package")"
