#!/bin/bash
set -eu

if [ "$#" -ne 2 ]; then
    echo "FAIL: usage scripts/check-structure.sh <source-root> <build-dir>"
    exit 1
fi

# Make the paths absolute before the cd. A relative build dir is relative to
# the directory of the caller, not to the source root.
if ! ROOT=$(cd "$1" 2>/dev/null && pwd); then
    echo "FAIL: source root $1 does not exist"
    exit 1
fi
case "$2" in
    /*) BUILD=$2 ;;
    *) BUILD=$PWD/$2 ;;
esac
cd "$ROOT"
fail=0

# Each run uses its own scratch folder. Parallel runs do not share files.
TMP=$(mktemp -d "${TMPDIR:-/tmp}/5ed-check.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

# count_sym <file> <types> <symbol>
# Print the number of defined symbols with exactly this demangled name.
# Compiler clones (for example "[clone .constprop.0]") do not count.
count_sym() {
    nm -C --defined-only "$1" | awk -v types="$2" -v sym="$3" '
        /^[0-9a-fA-F]+ [A-Za-z] / {
            addr = $1
            type = $2
            $1 = ""; $2 = ""; sub(/^ +/, "")
            if (index(types, type) > 0 && $0 == sym) seen[addr] = 1
        }
        END { n = 0; for (a in seen) n++; print n + 0 }
    '
}

pass() {
    echo "PASS: $1"
}

fail_check() {
    echo "FAIL: $1"
    fail=1
}

require_no_grep() {
    name=$1
    shift
    out="$TMP/check-${name}.txt"
    if grep "$@" > "$out"; then
        fail_check "$name"
        cat "$out"
    else
        pass "$name"
    fi
}

# 1. no-removed-macros
require_no_grep no-removed-macros -rnE "\b(OS_WINDOWS|OS_MAC|OS_LINUX|OS_NAME|ARCH_X86|ARCH_X64|ARCH_ARM(32|64)|ARCH_(32|64)BIT|ARCH_NAME|COMPILER_(CL|GCC|CLANG|NAME)|CALL_CONVENTION|JUST_GUESS_INTS|FTECH_64_BIT|FCODER_TRANSITION_TO)\b" src CMakeLists.txt ship_files

# 2. no-bat-or-other-os
require_no_grep no-bat-or-other-os -rniE "default_(compiler|flags)_bat|setup_build_bat|prj_generate_bat|\.bat\b|(^|[^A-Za-z0-9_])\.(win|mac) *=" src ship_files CMakeLists.txt

# 3. no-ctm
ctm_hit=0
if grep -n "ctm" .gitignore CMakeLists.txt > "$TMP/check-3a.txt"; then
    ctm_hit=1
fi
if grep -rn "\.ctm" src ship_files > "$TMP/check-3b.txt"; then
    ctm_hit=1
fi
if [ "$ctm_hit" -eq 0 ]; then
    pass "no-ctm"
else
    fail_check "no-ctm"
    cat "$TMP/check-3a.txt" "$TMP/check-3b.txt" 2>/dev/null || true
fi

# 4. layout
layout_ok=1
for name in custom generated docs platform_linux platform_unix opengl; do
    if [ -e "$name" ]; then
        echo "FAIL: layout still has $name"
        layout_ok=0
    fi
done
if compgen -G "5ed*.cpp" > /dev/null || compgen -G "5ed*.h" > /dev/null; then
    echo "FAIL: layout still has root 5ed sources"
    layout_ok=0
fi
for name in src/base src/core src/custom src/platform; do
    if [ ! -d "$name" ]; then
        echo "FAIL: layout missing $name"
        layout_ok=0
    fi
done
if [ "$layout_ok" -eq 1 ]; then
    pass "layout"
else
    fail=1
fi

# 5. include-style
# src/base/tests/lexer_data/ holds frozen copies of sources as lexer test
# input. Their includes are data, so checks 5 to 7 skip that folder.
inc_bad=0
while IFS= read -r line; do
    file=${line%%:*}
    rest=${line#*:}
    inc=$(printf '%s\n' "$rest" | sed -n 's/.*#include "\([^"]*\)".*/\1/p')
    [ -n "$inc" ] || continue
    case "$inc" in
        base/*|core/*|custom/*|platform/*) ;;
        *)
            echo "FAIL: include-style $file $inc"
            inc_bad=1
            ;;
    esac
    case "$inc" in
        *../*)
            echo "FAIL: include-style parent $file $inc"
            inc_bad=1
            ;;
    esac
done < <(grep -rn --exclude-dir=lexer_data '#include "' src || true)
if [ "$inc_bad" -eq 0 ]; then
    pass "include-style"
else
    fail=1
fi

# 6. layer-direction
layer_bad=0
while IFS= read -r line; do
    file=${line%%:*}
    rest=${line#*:}
    inc=$(printf '%s\n' "$rest" | sed -n 's/.*#include "\([^"]*\)".*/\1/p')
    [ -n "$inc" ] || continue
    rel=${file#src/}
    layer=${rel%%/*}
    case "$rel" in
        base/generated/*) continue ;;
    esac
    top=${inc%%/*}
    ok=0
    case "$layer" in
        base) [ "$top" = "base" ] && ok=1 ;;
        custom) [ "$top" = "base" ] || [ "$top" = "custom" ] && ok=1 ;;
        core) [ "$top" = "base" ] || [ "$top" = "core" ] && ok=1 ;;
        platform) [ "$top" = "base" ] || [ "$top" = "core" ] || [ "$top" = "platform" ] && ok=1 ;;
    esac
    if [ "$ok" -eq 0 ]; then
        echo "FAIL: layer-direction $file -> $inc"
        layer_bad=1
    fi
done < <(grep -rn --exclude-dir=lexer_data '#include "' src || true)
if [ "$layer_bad" -eq 0 ]; then
    pass "layer-direction"
else
    fail=1
fi

# 7. base-cpp-not-included
once=(
    5ed_base_types.cpp
    5ed_stringf.cpp
    5ed_hash_functions.cpp
    5ed_table.cpp
    5ed_codepoint_map.cpp
    5ed_events.cpp
    5ed_string_match.cpp
    5ed_token.cpp
    5ed_buffer_seek_constructors.cpp
    5ed_layout_lookup.cpp
    5ed_log_helpers.cpp
    5ed_mem.cpp
    5ed_malloc_allocator.cpp
    5ed_stdio_file.cpp
    5ed_command_map.cpp
    5ed_lexer_cpp.cpp
    5ed_system_helpers.cpp
    5ed_system_allocator.cpp
)
cpp_bad=0
for name in "${once[@]}"; do
    if grep -rn --exclude-dir=lexer_data "#include \"base/${name}\"" src > "$TMP/check-7.txt"; then
        echo "FAIL: base-cpp-not-included $name"
        cat "$TMP/check-7.txt"
        cpp_bad=1
    fi
done
if [ "$cpp_bad" -eq 0 ]; then
    pass "base-cpp-not-included"
else
    fail=1
fi

# 8. define-once
if [ ! -f "$BUILD/lib5ed_base.a" ]; then
    fail_check "define-once missing $BUILD/lib5ed_base.a"
else
    nm -C --defined-only "$BUILD/lib5ed_base.a" > "$TMP/base-nm.txt"
    sym_ok=1
    for sym in \
        "i32_ceil32(float)" \
        "string_list_pushf(Arena*, List_String_Const_u8*, char*, ...)" \
        "table_hash_u8(unsigned char*, unsigned long)" \
        "layout_nearest_pos_to_xy(Layout_Item_List, Vec2_f32)" \
        "log_event(Arena*, String_Const_u8, String_Const_u8, int, int, int, int)"
    do
        count=$(count_sym "$BUILD/lib5ed_base.a" TW "$sym")
        if [ "$count" -ne 1 ]; then
            echo "FAIL: define-once archive count $count for $sym"
            sym_ok=0
        fi
    done
    awk '/^[0-9a-fA-F]+ [TWVDBR] / { $1=""; $2=""; sub(/^ +/, ""); print }' "$TMP/base-nm.txt" | grep -v '^DW\.' | sort -u > "$TMP/base-syms.txt"
    : > "$TMP/other-syms.txt"
    while IFS= read -r obj; do
        nm -C --defined-only "$obj" | awk '/^[0-9a-fA-F]+ [TtwWvVdDbBrR] / { $1=""; $2=""; sub(/^ +/, ""); print }'
    done < <(find "$BUILD/CMakeFiles" -name '*.o' -not -path "$BUILD/CMakeFiles/5ed_base.dir/*") | sort -u > "$TMP/other-syms.txt"
    if comm -12 "$TMP/base-syms.txt" "$TMP/other-syms.txt" | grep -q .; then
        echo "FAIL: define-once other objects define base symbols"
        comm -12 "$TMP/base-syms.txt" "$TMP/other-syms.txt" | head -20
        sym_ok=0
    fi
    # A Release build uses IPO. IPO inlines a small function and removes its
    # symbol. Zero copies is fine. More than one copy is a define-once break.
    for bin in "$BUILD/5ed"; do
        count=$(count_sym "$bin" TtWw "i32_ceil32(float)")
        if [ "$count" -gt 1 ]; then
            echo "FAIL: define-once $bin i32_ceil32 count $count"
            sym_ok=0
        fi
    done
    for sym in \
        "mapping_init(Thread_Context*, Mapping*)" \
        "Mutex_Lock::Mutex_Lock(Plat_Handle)" \
        "Scratch_Block::Scratch_Block(Application_Links*)" \
        "make_arena_system()" \
        "Profile_Block::Profile_Block(Application_Links*, String_Const_u8, String_Const_u8)" \
        "font_set_face_from_id(Font_Set*, unsigned int)"
    do
        count=$(count_sym "$BUILD/5ed" TtWw "$sym")
        if [ "$count" -gt 1 ]; then
            echo "FAIL: define-once $BUILD/5ed count $count for $sym"
            sym_ok=0
        fi
    done
    if [ "$sym_ok" -eq 1 ]; then
        pass "define-once"
    else
        fail=1
    fi
fi

# 9. ship-files
if grep -q "default_compiler_sh" ship_files/config.5ed && grep -q "default_flags_sh" ship_files/config.5ed; then
    pass "ship-files"
else
    fail_check "ship-files"
fi

# 10. no-shared-objects
# The editor is one executable. It does not load a core library or a custom library.
so_bad=0
if [ -e src/base/per_target ]; then
    echo "FAIL: no-shared-objects src/base/per_target exists"
    so_bad=1
fi
if grep -rn "5ed_app\.so\|custom_5ed\.so\|custom_dll\|CLAct_CustomDLL\|get_version\|init_apis" src CMakeLists.txt > "$TMP/so-src.txt"; then
    echo "FAIL: no-shared-objects source hit"
    cat "$TMP/so-src.txt"
    so_bad=1
fi
if grep -rn "per-target" CMakeLists.txt src > "$TMP/so-pt.txt"; then
    echo "FAIL: no-shared-objects per-target text"
    cat "$TMP/so-pt.txt"
    so_bad=1
fi
if readelf -d "$BUILD/5ed" | grep -E '5ed_app\.so|custom_5ed\.so' > "$TMP/so-need.txt"; then
    echo "FAIL: no-shared-objects NEEDED"
    cat "$TMP/so-need.txt"
    so_bad=1
fi
for so in "$BUILD/5ed_app.so" "$BUILD/custom_5ed.so"; do
    if [ -e "$so" ]; then
        echo "FAIL: no-shared-objects stale $so"
        so_bad=1
    fi
done
if [ "$so_bad" -eq 0 ]; then
    pass "no-shared-objects"
else
    fail=1
fi

# 11. no-generators
require_no_grep no-generators -rnE "META_PASS|CUSTOM_DOC|CUSTOM_ID\\(|STATIC_LINK_API|DYNAMIC_LINK_API|API_VTable|api_read_vtable|api_fill_vtable|\\bapi\\((custom|system|font|graphics)\\)" src CMakeLists.txt
# 5ed_event_codes.h is checked in. No tool generates it.
gen_bad=0
if [ -e src/core/tools ]; then
    echo "FAIL: no-generators src/core/tools exists"
    gen_bad=1
fi
for f in src/base/generated/*; do
    base=$(basename "$f")
    case "$base" in
        5ed_event_codes.h) ;;
        *)
            echo "FAIL: no-generators extra file $f"
            gen_bad=1
            ;;
    esac
done
if [ "$gen_bad" -ne 0 ]; then
    fail=1
fi

exit "$fail"
