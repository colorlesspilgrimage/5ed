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
    # src/5ed.cpp puts the layers in order. The test programs build their own
    # translation unit from several layers. Neither is a layer.
    case "$rel" in
        base/generated/*|5ed.cpp|*/tests/*) continue ;;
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

# 7. cpp-included-once
# The 5ed executable is one translation unit: src/5ed.cpp includes every layer.
# Each other .cpp file is included by exactly one file of the product (a test
# program builds its own translation unit and is not counted). A file that is
# included twice defines its functions twice. A file that nobody includes is
# dead code.
cpp_bad=0
while IFS= read -r cpp; do
    rel=${cpp#src/}
    n=$(grep -rl --exclude-dir=lexer_data --exclude-dir=tests "#include \"$rel\"" src | wc -l)
    if [ "$n" -ne 1 ]; then
        echo "FAIL: cpp-included-once $rel is included by $n files"
        cpp_bad=1
    fi
done < <(find src -name '*.cpp' -not -path '*/tests/*' -not -path 'src/5ed.cpp' | sort)
if [ "$cpp_bad" -eq 0 ]; then
    pass "cpp-included-once"
else
    fail=1
fi

# 8. define-once
# One translation unit gives one object file. A function that is defined in two
# places does not compile, so this check looks at the build: only the object
# of src/5ed.cpp is there, and a few functions of each layer are defined at
# most once in the binary. A Release build uses IPO. IPO inlines a small
# function and removes its symbol. Zero copies is fine. More than one is not.
if [ ! -f "$BUILD/5ed" ]; then
    fail_check "define-once missing $BUILD/5ed"
else
    sym_ok=1
    objs=$(find "$BUILD/CMakeFiles/5ed.dir" -name '*.o' | wc -l)
    if [ "$objs" -ne 1 ] || [ ! -f "$BUILD/CMakeFiles/5ed.dir/src/5ed.cpp.o" ]; then
        echo "FAIL: define-once $objs object files for the 5ed target, want only src/5ed.cpp.o"
        sym_ok=0
    fi
    for sym in \
        "i32_ceil32(float)" \
        "string_list_pushf(Arena*, List_String_Const_u8*, char*, ...)" \
        "table_hash_u8(unsigned char*, unsigned long)" \
        "layout_nearest_pos_to_xy(Layout_Item_List, Vec2_f32)" \
        "log_event(Arena*, String_Const_u8, String_Const_u8, int, int, int, int)" \
        "mapping_init(Thread_Context*, Mapping*)" \
        "Mutex_Lock::Mutex_Lock(Plat_Handle)" \
        "Scratch_Block::Scratch_Block(Application_Links*)" \
        "make_arena_system(unsigned long, unsigned long)" \
        "Profile_Block::Profile_Block(Application_Links*, String_Const_u8, String_Const_u8)" \
        "font_set_face_from_id(Font_Set*, unsigned int)" \
        "system_now_time()" \
        "custom_layer_init(Application_Links*)" \
        "app_step(Thread_Context*, Render_Target*, void*, Application_Step_Input*)"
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
