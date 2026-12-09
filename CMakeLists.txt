cmake_minimum_required(VERSION 3.20)
project(5ed LANGUAGES CXX)

if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux" OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64)$")
    message(FATAL_ERROR "5ed supports x86-64 Linux only")
endif()
# 5ed_base_types.h accepts GCC on x86-64 Linux only.
if(NOT CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
    message(FATAL_ERROR "5ed requires GCC (found ${CMAKE_CXX_COMPILER_ID})")
endif()

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    set(CMAKE_BUILD_TYPE Debug CACHE STRING "Debug (default) or Release" FORCE)
endif()
set(CMAKE_CXX_FLAGS_DEBUG "-g -O0")
set(CMAKE_CXX_FLAGS_RELEASE "-O3 -g")

# The code base is C++11 and does not build as C++20 (its lerp() clashes with std::lerp).
set(CMAKE_CXX_STANDARD 11)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

# Release uses IPO. Debug does not use IPO.
include(CheckIPOSupported)
check_ipo_supported(RESULT fiveed_ipo_supported OUTPUT fiveed_ipo_error)
if(fiveed_ipo_supported)
    set(CMAKE_INTERPROCEDURAL_OPTIMIZATION_RELEASE ON)
endif()

# Put the executable in the build directory.
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})

# Old builds made a core library and a custom library. The editor does not use
# them now. Remove them and their object folders from an old build folder.
foreach(old_library 5ed_app custom_5ed)
    file(REMOVE ${CMAKE_BINARY_DIR}/${old_library}.so)
    file(REMOVE_RECURSE ${CMAKE_BINARY_DIR}/CMakeFiles/${old_library}.dir)
endforeach()

# FIVEED_GUI=OFF skips the window code and its libraries (Wayland, EGL, xkbcommon,
# FreeType). It builds the headless tests only. It is for machines without the
# -dev packages. Wayland is the only window system of 5ed (see WAYLAND_PLAN.md).
option(FIVEED_GUI "Build the 5ed executable (needs Wayland, EGL, xkbcommon, FreeType)" ON)

find_package(Threads REQUIRED)
if(FIVEED_GUI)
    enable_language(C)
    find_package(PkgConfig REQUIRED)
    find_package(Freetype REQUIRED)
    # libOpenGL (GLVND) holds the OpenGL 1.1 entry points without libGL, which pulls in libX11.
    find_package(OpenGL REQUIRED COMPONENTS OpenGL)
    pkg_check_modules(FIVEED_WL REQUIRED IMPORTED_TARGET wayland-client wayland-cursor wayland-egl egl xkbcommon)
    pkg_get_variable(FIVEED_WL_PROTOCOLS_DIR wayland-protocols pkgdatadir)
    find_program(FIVEED_WAYLAND_SCANNER wayland-scanner REQUIRED)
    if(NOT FIVEED_WL_PROTOCOLS_DIR)
        message(FATAL_ERROR "5ed needs the wayland-protocols package")
    endif()
endif()

# One include root: paths are base/, core/, custom/ and platform/.
add_library(5ed_common INTERFACE)
target_include_directories(5ed_common INTERFACE ${PROJECT_SOURCE_DIR}/src)
target_compile_definitions(5ed_common INTERFACE
    _GNU_SOURCE
    $<$<CONFIG:Debug>:FRED_INTERNAL>)
# -Wall -Wextra is on, with no -Wno flags: the build has zero warnings.
# -Wunused-function is on: a dead static function is a warning.
# -Wwrite-strings is on in C++ by default: string literals are const char*.
target_compile_options(5ed_common INTERFACE
    -Wall -Wextra)
target_link_libraries(5ed_common INTERFACE Threads::Threads)

# AddressSanitizer and UndefinedBehaviorSanitizer. Use a Debug build.
# Example: cmake -S . -B build-asan -DFIVEED_SANITIZE=ON
# Run with UBSAN_OPTIONS=print_stacktrace=1. A finding in a test fails the test.
option(FIVEED_SANITIZE "Build with -fsanitize=address,undefined" OFF)
if(FIVEED_SANITIZE)
    target_compile_options(5ed_common INTERFACE
        -fsanitize=address,undefined -fno-sanitize-recover=undefined -fno-omit-frame-pointer)
    target_link_options(5ed_common INTERFACE -fsanitize=address,undefined)
endif()

################################################################################
# The 5ed executable: base, platform, core and custom are one translation unit
# (src/5ed.cpp includes them in dependency order).

if(FIVEED_GUI)
# The window icon is packaging/5ed.png: 48x48, 8-bit RGBA, its pixels in one
# stored (uncompressed) deflate block with no row filter, so CMake can read
# them. Save it that way after an edit. This writes the pixels as the
# array platform/linux/linux_icon.h in the build folder.
set(fiveed_icon ${PROJECT_SOURCE_DIR}/packaging/5ed.png)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${fiveed_icon})
file(READ ${fiveed_icon} fiveed_icon_hex HEX)
string(SUBSTRING "${fiveed_icon_hex}" 0 58 fiveed_icon_ihdr)
string(SUBSTRING "${fiveed_icon_hex}" 66 30 fiveed_icon_idat)
if(NOT fiveed_icon_ihdr STREQUAL "89504e470d0a1a0a0000000d4948445200000030000000300806000000" OR
   NOT fiveed_icon_idat STREQUAL "0000243b494441547801013024cfdb")
    message(FATAL_ERROR "${fiveed_icon} is not a 48x48 RGBA PNG with uncompressed pixels")
endif()
set(fiveed_icon_rows "")
foreach(row RANGE 47)
    math(EXPR offset "96 + ${row}*386")
    string(SUBSTRING "${fiveed_icon_hex}" ${offset} 386 fiveed_icon_row)
    if(NOT fiveed_icon_row MATCHES "^00")
        message(FATAL_ERROR "${fiveed_icon} row ${row} has a filter")
    endif()
    string(SUBSTRING "${fiveed_icon_row}" 2 -1 fiveed_icon_row)
    # RGBA bytes to 0xAARRGGBB.
    string(REGEX REPLACE "(..)(..)(..)(..)" " 0x\\4\\1\\2\\3," fiveed_icon_row "${fiveed_icon_row}")
    string(APPEND fiveed_icon_rows "   ${fiveed_icon_row}\n")
endforeach()
file(CONFIGURE OUTPUT ${CMAKE_BINARY_DIR}/generated/platform/linux/linux_icon.h
    CONTENT "/* Generated by CMakeLists.txt from packaging/5ed.png */\nstatic const unsigned long linux_icon[] = {\n    48, 48,\n${fiveed_icon_rows}};\n"
    @ONLY)

# The protocol glue is generated at build time (wayland-scanner), one header and one
# C file per protocol. The tablet protocol is only here because cursor-shape refers to it.
set(FIVEED_WL_GEN ${CMAKE_BINARY_DIR}/wayland)
file(MAKE_DIRECTORY ${FIVEED_WL_GEN})
set(FIVEED_WL_XMLS
    stable/xdg-shell/xdg-shell.xml
    stable/viewporter/viewporter.xml
    stable/tablet/tablet-v2.xml
    staging/cursor-shape/cursor-shape-v1.xml
    staging/fractional-scale/fractional-scale-v1.xml
    unstable/text-input/text-input-unstable-v3.xml
    unstable/xdg-decoration/xdg-decoration-unstable-v1.xml)
# xdg-toplevel-icon is newer (wayland-protocols 1.36). Without it the window icon
# comes from the desktop entry only.
set(FIVEED_WL_HAVE_ICON 0)
if(EXISTS ${FIVEED_WL_PROTOCOLS_DIR}/staging/xdg-toplevel-icon/xdg-toplevel-icon-v1.xml)
    list(APPEND FIVEED_WL_XMLS staging/xdg-toplevel-icon/xdg-toplevel-icon-v1.xml)
    set(FIVEED_WL_HAVE_ICON 1)
endif()
set(FIVEED_WL_SOURCES)
foreach(xml ${FIVEED_WL_XMLS})
    get_filename_component(proto ${xml} NAME_WE)
    set(xml_path ${FIVEED_WL_PROTOCOLS_DIR}/${xml})
    add_custom_command(
        OUTPUT ${FIVEED_WL_GEN}/${proto}-client-protocol.h ${FIVEED_WL_GEN}/${proto}-protocol.c
        COMMAND ${FIVEED_WAYLAND_SCANNER} client-header ${xml_path} ${FIVEED_WL_GEN}/${proto}-client-protocol.h
        COMMAND ${FIVEED_WAYLAND_SCANNER} private-code ${xml_path} ${FIVEED_WL_GEN}/${proto}-protocol.c
        DEPENDS ${xml_path}
        VERBATIM)
    list(APPEND FIVEED_WL_SOURCES ${FIVEED_WL_GEN}/${proto}-protocol.c)
endforeach()
add_library(5ed_wayland_protocols STATIC ${FIVEED_WL_SOURCES})
target_include_directories(5ed_wayland_protocols PRIVATE ${FIVEED_WL_GEN})
target_link_libraries(5ed_wayland_protocols PRIVATE PkgConfig::FIVEED_WL)

# The protocols of wlroots that the test programs use to send keys and pointer
# events to the compositor (written out in the tests folder). Not part of ALL.
set(FIVEED_TEST_PROTOCOL_DIR ${PROJECT_SOURCE_DIR}/src/platform/linux/tests/protocol)
set(FIVEED_TEST_PROTOCOL_SOURCES)
foreach(proto wlr-virtual-pointer-unstable-v1 virtual-keyboard-unstable-v1)
    set(xml_path ${FIVEED_TEST_PROTOCOL_DIR}/${proto}.xml)
    add_custom_command(
        OUTPUT ${FIVEED_WL_GEN}/${proto}-client-protocol.h ${FIVEED_WL_GEN}/${proto}-protocol.c
        COMMAND ${FIVEED_WAYLAND_SCANNER} client-header ${xml_path} ${FIVEED_WL_GEN}/${proto}-client-protocol.h
        COMMAND ${FIVEED_WAYLAND_SCANNER} private-code ${xml_path} ${FIVEED_WL_GEN}/${proto}-protocol.c
        DEPENDS ${xml_path}
        VERBATIM)
    list(APPEND FIVEED_TEST_PROTOCOL_SOURCES ${FIVEED_WL_GEN}/${proto}-protocol.c)
endforeach()
add_library(5ed_test_protocols STATIC EXCLUDE_FROM_ALL ${FIVEED_TEST_PROTOCOL_SOURCES})
target_include_directories(5ed_test_protocols PRIVATE ${FIVEED_WL_GEN})
target_link_libraries(5ed_test_protocols PRIVATE PkgConfig::FIVEED_WL)
add_executable(wlpointer EXCLUDE_FROM_ALL src/platform/linux/tests/5ed_wlpointer.c)
add_executable(wl_keys EXCLUDE_FROM_ALL src/platform/linux/tests/5ed_wl_keys.c)
foreach(tool wlpointer wl_keys)
    target_include_directories(${tool} PRIVATE ${FIVEED_WL_GEN})
    target_compile_options(${tool} PRIVATE -Wall -Wextra)
    target_link_libraries(${tool} PRIVATE 5ed_test_protocols PkgConfig::FIVEED_WL)
endforeach()

add_executable(5ed src/5ed.cpp)
target_include_directories(5ed PRIVATE ${CMAKE_BINARY_DIR}/generated ${FIVEED_WL_GEN})
target_compile_definitions(5ed PRIVATE FIVEED_WAYLAND_ICON=${FIVEED_WL_HAVE_ICON})
target_link_libraries(5ed PRIVATE 5ed_common 5ed_wayland_protocols
    PkgConfig::FIVEED_WL OpenGL::OpenGL Freetype::Freetype m)
endif()

################################################################################
# Runtime files (fonts, themes, default config and bindings) beside the binary.

if(FIVEED_GUI)
add_custom_target(5ed_runtime_files ALL
    COMMAND ${CMAKE_COMMAND} -E copy_directory_if_different
            ${PROJECT_SOURCE_DIR}/ship_files ${CMAKE_BINARY_DIR}
    COMMENT "Copying ship_files"
    VERBATIM)
add_dependencies(5ed 5ed_runtime_files)
endif()

################################################################################
# install(). 5ed finds its fonts, themes and default config beside the real
# path of the binary (/proc/self/exe). The executable and ship_files/ go to
# <prefix>/lib/5ed/. <prefix>/bin/5ed is a symbolic link to it.
if(FIVEED_GUI)
    include(GNUInstallDirs)
    install(TARGETS 5ed RUNTIME DESTINATION ${CMAKE_INSTALL_LIBDIR}/5ed)
    install(DIRECTORY ${PROJECT_SOURCE_DIR}/ship_files/ DESTINATION ${CMAKE_INSTALL_LIBDIR}/5ed)
    # CMAKE_INSTALL_PREFIX is read when `cmake --install` runs.
    install(CODE "
        file(MAKE_DIRECTORY \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_BINDIR}\")
        file(CREATE_LINK \"../${CMAKE_INSTALL_LIBDIR}/5ed/5ed\"
             \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_BINDIR}/5ed\" SYMBOLIC)
    ")
    install(FILES ${PROJECT_SOURCE_DIR}/packaging/5ed.desktop
            DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
    install(FILES ${fiveed_icon}
            DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/48x48/apps)
endif()

################################################################################
# Developer targets are not part of the default build.

# Runs the command-list check and its tests. Not part of ALL.
add_custom_target(check-commands
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-commands.sh ${PROJECT_SOURCE_DIR}
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-commands.sh ${PROJECT_SOURCE_DIR}
    VERBATIM)

# Checks the user documentation (docs/) against the sources and its tests.
add_custom_target(check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-docs.sh ${PROJECT_SOURCE_DIR}
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-docs.sh ${PROJECT_SOURCE_DIR}
    VERBATIM)

if(FIVEED_GUI)
add_custom_target(check-structure
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-structure.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR}
    VERBATIM)
add_dependencies(check-structure 5ed)
endif()

# Parses this repo's project.5ed and the shipped config.5ed with the real
# config parser, and runs small config tests. Not part of ALL.
add_executable(test_project_file EXCLUDE_FROM_ALL
    src/custom/tests/5ed_project_file_test.cpp)
target_link_libraries(test_project_file PRIVATE 5ed_common)
add_custom_target(check-project-file
    COMMAND ${CMAKE_COMMAND} -E rm -rf ${CMAKE_BINARY_DIR}/test-project
    COMMAND ${CMAKE_COMMAND} -E make_directory ${CMAKE_BINARY_DIR}/test-project
    COMMAND test_project_file ${CMAKE_BINARY_DIR}/test-project
            ${PROJECT_SOURCE_DIR}/project.5ed ${PROJECT_SOURCE_DIR}/ship_files/config.5ed
    DEPENDS test_project_file
    VERBATIM)

# Parses command lines with the real core parser. Not part of ALL.
add_executable(test_command_line EXCLUDE_FROM_ALL
    src/core/tests/5ed_command_line_test.cpp)
target_link_libraries(test_command_line PRIVATE 5ed_common)
add_custom_target(check-command-line
    COMMAND test_command_line
    DEPENDS test_command_line
    VERBATIM)

# Headless regression tests: gap buffer, edit path, undo, redo, history merge.
# The test includes the core translation unit. Not part of ALL.
add_executable(test_buffer_undo EXCLUDE_FROM_ALL
    src/core/tests/5ed_buffer_undo_test.cpp)
target_link_libraries(test_buffer_undo PRIVATE 5ed_common)
add_custom_target(check-buffer-undo COMMAND test_buffer_undo DEPENDS test_buffer_undo VERBATIM)

# Reload test: buffer_reload_from_disk on buffers attached to real files. Not part of ALL.
add_executable(test_reload EXCLUDE_FROM_ALL
    src/core/tests/5ed_reload_test.cpp)
target_link_libraries(test_reload PRIVATE 5ed_common)

# Characterization test of the core API: results for invalid and valid ids
# against src/core/tests/api_golden.txt. Not part of ALL.
add_executable(test_api EXCLUDE_FROM_ALL
    src/core/tests/5ed_api_test.cpp)
target_link_libraries(test_api PRIVATE 5ed_common)

# Golden dumps of bindings.5ed, config.5ed, the themes and project.5ed, made by
# the real loaders. scripts/test-golden.sh compares them with
# src/custom/tests/golden/. Not part of ALL.
add_executable(test_golden EXCLUDE_FROM_ALL
    src/custom/tests/5ed_golden_test.cpp)
target_compile_definitions(test_golden PRIVATE FIVEED_TEST_FILE_SYSTEM)
target_link_libraries(test_golden PRIVATE 5ed_common)
add_custom_target(check-golden
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-golden.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR}
    DEPENDS test_golden
    VERBATIM)

# Layout rules of the custom layer and the scrolling of a view, headless. Not part of ALL.
add_executable(test_layout_view EXCLUDE_FROM_ALL
    src/custom/tests/5ed_layout_view_test.cpp)
target_compile_definitions(test_layout_view PRIVATE FIVEED_TEST_FILE_SYSTEM)
target_link_libraries(test_layout_view PRIVATE 5ed_common)

# Characterization test of the code index parser: nests and notes of the
# lexer corpus and the screen samples against
# src/custom/tests/code_index_golden.txt. Not part of ALL.
add_executable(test_code_index EXCLUDE_FROM_ALL
    src/custom/tests/5ed_code_index_test.cpp)
target_compile_definitions(test_code_index PRIVATE FIVEED_TEST_FILE_SYSTEM)
target_link_libraries(test_code_index PRIVATE 5ed_common)

# Differential test of code_index_shift (the lazy subtree shift) against the plain
# shift of every nest, on seeded random edits. Not part of ALL.
add_executable(test_code_index_shift EXCLUDE_FROM_ALL
    src/custom/tests/5ed_code_index_shift_test.cpp)
target_compile_definitions(test_code_index_shift PRIVATE FIVEED_TEST_FILE_SYSTEM)
target_link_libraries(test_code_index_shift PRIVATE 5ed_common)

# Headless lexer test. Not part of ALL.
add_executable(test_lexer EXCLUDE_FROM_ALL
    src/base/tests/5ed_lexer_test.cpp)
target_link_libraries(test_lexer PRIVATE 5ed_common)
add_custom_target(check-lexer COMMAND test_lexer DEPENDS test_lexer VERBATIM)

# Headless checks of layout_nearest_pos_to_xy against a reference copy. Not part of ALL.
add_executable(test_layout_lookup EXCLUDE_FROM_ALL
    src/base/tests/5ed_layout_lookup_test.cpp)
target_link_libraries(test_layout_lookup PRIVATE 5ed_common)

# Golden lexer test: token digests of the frozen corpus in
# src/base/tests/lexer_data/ and of seeded fuzz inputs, whole and in chunks,
# against src/base/tests/lexer_golden.txt (from the old generated lexer).
# Not part of ALL.
add_executable(test_lexer_golden EXCLUDE_FROM_ALL
    src/base/tests/5ed_lexer_golden_test.cpp)
target_link_libraries(test_lexer_golden PRIVATE 5ed_common)

# Terminal emulator test: byte streams, the screen dump against
# src/base/tests/term_golden.txt, key encoding and fuzz. Not part of ALL.
add_executable(test_term EXCLUDE_FROM_ALL
    src/base/tests/5ed_term_test.cpp)
target_link_libraries(test_term PRIVATE 5ed_common)

# Pseudo terminal test: runs shell programs through linux_5ed_pty.cpp. Not part of ALL.
add_executable(test_pty EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_pty_test.cpp)
target_link_libraries(test_pty PRIVATE 5ed_common)

if(FIVEED_GUI)
# Key symbol test: the display-free key tables of linux_5ed_keysym.cpp. Not part of ALL.
add_executable(test_keysym EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_keysym_test.cpp)
target_link_libraries(test_keysym PRIVATE 5ed_common PkgConfig::FIVEED_WL)

# xkb key table test: the tables of linux_5ed_xkb.cpp from keymaps made with xkbcommon. Not part of ALL.
add_executable(test_xkb EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_xkb_test.cpp)
target_link_libraries(test_xkb PRIVATE 5ed_common PkgConfig::FIVEED_WL)
endif()

# Git model test: parsers on canned output, then real repositories in a temporary directory. Not part of ALL.
add_executable(test_git EXCLUDE_FROM_ALL
    src/custom/tests/5ed_git_test.cpp)
target_link_libraries(test_git PRIVATE 5ed_common)

# Run test: programs run to their end through linux_5ed_run.cpp. Not part of ALL.
add_executable(test_run EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_run_test.cpp)
target_link_libraries(test_run PRIVATE 5ed_common)

# Directory watch test: files written under a directory, through linux_5ed_dirwatch.cpp. Not part of ALL.
add_executable(test_dirwatch EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_dirwatch_test.cpp)
target_link_libraries(test_dirwatch PRIVATE 5ed_common)

# Base unit tests: each compares a rewritten base function with a copy of the
# code it replaced. Not part of ALL.
foreach(unit table date_time escapes)
    add_executable(test_${unit} EXCLUDE_FROM_ALL
        src/base/tests/5ed_${unit}_test.cpp)
    target_link_libraries(test_${unit} PRIVATE 5ed_common)
endforeach()

# Security regression checks. See scripts/check-security.sh.
if(FIVEED_GUI)
add_custom_target(check-security
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-security.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR}
    DEPENDS 5ed
    VERBATIM)

# Checks the OpenGL 3.3 core context list and the loader source.
add_executable(test_opengl_context EXCLUDE_FROM_ALL
    src/platform/linux/tests/5ed_gl_context_attribs_test.cpp)
target_link_libraries(test_opengl_context PRIVATE 5ed_common PkgConfig::FIVEED_WL)

# Compiles the shaders of 5ed and the shipped ones with the driver, with no window.
add_executable(test_shaders EXCLUDE_FROM_ALL src/platform/linux/tests/5ed_shader_test.cpp)
target_link_libraries(test_shaders PRIVATE 5ed_common PkgConfig::FIVEED_WL OpenGL::OpenGL)

# Checks the generated icon array against the checked-in header it replaced.
add_executable(test_icon EXCLUDE_FROM_ALL src/platform/linux/tests/5ed_icon_test.cpp)
target_include_directories(test_icon PRIVATE ${CMAKE_BINARY_DIR}/generated)
add_custom_target(check-opengl
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-opengl.sh ${PROJECT_SOURCE_DIR}
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-opengl.sh ${PROJECT_SOURCE_DIR}
    COMMAND test_opengl_context
    DEPENDS test_opengl_context
    VERBATIM)
endif()

################################################################################
# ctest. Build the test programs first: cmake --build <dir> --target build-tests
# The scripts that read the 5ed binary run only with FIVEED_GUI=ON.

enable_testing()
add_custom_target(build-tests)
add_dependencies(build-tests test_project_file test_command_line test_buffer_undo test_reload test_api test_code_index test_code_index_shift test_lexer test_layout_lookup test_layout_view test_golden test_lexer_golden test_term test_pty test_run test_git test_dirwatch test_table test_date_time test_escapes)

add_test(NAME check-commands
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-commands.sh ${PROJECT_SOURCE_DIR})
add_test(NAME test-check-commands
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-commands.sh ${PROJECT_SOURCE_DIR})
add_test(NAME check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-docs.sh ${PROJECT_SOURCE_DIR})
add_test(NAME test-check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-docs.sh ${PROJECT_SOURCE_DIR})
add_test(NAME project-file
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-project-file.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
add_test(NAME command-line COMMAND test_command_line)
add_test(NAME buffer-undo COMMAND test_buffer_undo)
add_test(NAME reload COMMAND test_reload)
add_test(NAME api COMMAND test_api ${PROJECT_SOURCE_DIR}/src/core/tests/api_golden.txt)
add_test(NAME code-index COMMAND test_code_index
    ${PROJECT_SOURCE_DIR}/src/custom/tests/code_index_golden.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/base_types.h.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/code_index.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/config.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/linux_5ed.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/torture.cpp.txt
    ${PROJECT_SOURCE_DIR}/scripts/screens/sample.cpp
    ${PROJECT_SOURCE_DIR}/scripts/screens/sample.h)
add_test(NAME code-index-shift COMMAND test_code_index_shift
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/base_types.h.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/code_index.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/config.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/linux_5ed.cpp.txt
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data/torture.cpp.txt
    ${PROJECT_SOURCE_DIR}/scripts/screens/sample.cpp
    ${PROJECT_SOURCE_DIR}/scripts/screens/sample.h)
add_test(NAME lexer COMMAND test_lexer)
add_test(NAME term
    COMMAND test_term -streams ${PROJECT_SOURCE_DIR}/src/base/tests/term_streams ${PROJECT_SOURCE_DIR}/src/base/tests/term_golden.txt)
add_test(NAME layout-lookup COMMAND test_layout_lookup)
add_test(NAME layout-view COMMAND test_layout_view)
add_test(NAME golden
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-golden.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
add_test(NAME lexer-golden COMMAND test_lexer_golden
    ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_data ${PROJECT_SOURCE_DIR}/src/base/tests/lexer_golden.txt)
add_test(NAME table COMMAND test_table)
add_test(NAME date-time COMMAND test_date_time)
add_test(NAME escapes COMMAND test_escapes)
if(FIVEED_SANITIZE)
    # The test programs never free their arenas.
    set_tests_properties(project-file command-line buffer-undo api code-index code-index-shift lexer layout-lookup layout-view lexer-golden golden table date-time escapes PROPERTIES
        ENVIRONMENT "ASAN_OPTIONS=detect_leaks=0;UBSAN_OPTIONS=print_stacktrace=1")
endif()

if(FIVEED_GUI)
    add_dependencies(build-tests 5ed test_opengl_context test_shaders test_icon test_keysym test_xkb wlpointer wl_keys)
    # GUI smoke tests: they start 5ed in a headless Wayland compositor (sway, or weston for the
    # first one) and send keys and pointer events with the virtual keyboard and pointer protocols
    # (wl_keys, wlpointer). Each is skipped (status 77) when the compositor is not installed.
    add_test(NAME gui-smoke
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/smoke-gui.sh ${CMAKE_BINARY_DIR})
    set_tests_properties(gui-smoke PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 400)
    # Wayland smoke test: starts 5ed in headless weston. Skipped without weston.
    add_test(NAME wayland-smoke
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/smoke-wayland.sh ${CMAKE_BINARY_DIR})
    set_tests_properties(wayland-smoke PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 120)
    # Wayland input smoke test: keyboard, compose, clipboard, scale, pointer and decorations
    # in headless sway. Skipped without sway, wtype and wl-clipboard.
    add_test(NAME wayland-input-smoke
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/smoke-wayland-input.sh ${CMAKE_BINARY_DIR})
    set_tests_properties(wayland-input-smoke PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 300)
    add_test(NAME check-opengl
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-opengl.sh ${PROJECT_SOURCE_DIR})
    add_test(NAME test-check-opengl
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-opengl.sh ${PROJECT_SOURCE_DIR})
    add_test(NAME opengl-context COMMAND test_opengl_context)
    add_test(NAME shaders COMMAND test_shaders ${PROJECT_SOURCE_DIR})
    set_tests_properties(shaders PROPERTIES SKIP_RETURN_CODE 77)
    add_test(NAME icon COMMAND test_icon)
    add_test(NAME pty COMMAND test_pty)
    add_test(NAME keysym COMMAND test_keysym)
    add_test(NAME xkb COMMAND test_xkb)
    add_test(NAME run COMMAND test_run)
    add_test(NAME git COMMAND test_git)
    add_test(NAME dirwatch COMMAND test_dirwatch)
    add_test(NAME check-structure
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-structure.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
    add_test(NAME test-check-structure
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-structure.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
    add_test(NAME check-security
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-security.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
    add_test(NAME test-check-security
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-security.sh ${PROJECT_SOURCE_DIR} ${CMAKE_BINARY_DIR})
else()
    add_test(NAME check-opengl
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-opengl.sh ${PROJECT_SOURCE_DIR})
    add_test(NAME test-check-opengl
        COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-opengl.sh ${PROJECT_SOURCE_DIR})
endif()
