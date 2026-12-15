cmake_minimum_required(VERSION 3.20)

# The release version lives in one place: version in [workspace.package] of Cargo.toml.
# Accept release and pre-release forms such as 2.0.0 and 2.0.0-dev.
file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml fiveed_cargo_version_line LIMIT_COUNT 1
     REGEX "^version = \"[0-9]+\\.[0-9]+\\.[0-9]+(-[0-9A-Za-z.]+)?\"$")
string(REGEX REPLACE "^version = \"(.*)\"$" "\\1" fiveed_version "${fiveed_cargo_version_line}")
if(fiveed_version STREQUAL "")
    message(FATAL_ERROR "Cargo.toml has no version = \"X.Y.Z\" line in [workspace.package]")
endif()
string(REGEX MATCH "^[0-9]+\\.[0-9]+\\.[0-9]+" fiveed_version_core "${fiveed_version}")
project(5ed VERSION ${fiveed_version_core} LANGUAGES C)

# The application id is the name of the single AppStream metainfo file in packaging/.
file(GLOB fiveed_metainfo "${CMAKE_CURRENT_SOURCE_DIR}/packaging/*.metainfo.xml")
list(LENGTH fiveed_metainfo fiveed_metainfo_count)
if(NOT fiveed_metainfo_count EQUAL 1)
    message(FATAL_ERROR "packaging/ must contain exactly one metainfo file")
endif()
get_filename_component(fiveed_metainfo_name "${fiveed_metainfo}" NAME)
string(REGEX REPLACE "\\.metainfo\\.xml$" "" FIVEED_APP_ID "${fiveed_metainfo_name}")
if(NOT FIVEED_APP_ID MATCHES "^[A-Za-z][A-Za-z0-9]*(\\.[A-Za-z][A-Za-z0-9]*)+$")
    message(FATAL_ERROR "packaging/ has no valid application id in its metainfo file name")
endif()

if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux" OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64)$")
    message(FATAL_ERROR "5ed supports x86-64 Linux only")
endif()
if(NOT CMAKE_C_COMPILER_ID STREQUAL "GNU")
    message(FATAL_ERROR "5ed requires GCC (found ${CMAKE_C_COMPILER_ID})")
endif()

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    set(CMAKE_BUILD_TYPE Debug CACHE STRING "Debug (default) or Release" FORCE)
endif()

set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})

find_package(Threads REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(FIVEED_WL REQUIRED IMPORTED_TARGET wayland-client wayland-cursor wayland-egl egl xkbcommon)
find_program(FIVEED_WAYLAND_SCANNER wayland-scanner REQUIRED)

# The virtual-keyboard and virtual-pointer test protocols, and the wl_keys and wlpointer
# helpers that drive them. The editor smoke tests and benchmarks use wl_keys for input.
set(FIVEED_WL_GEN ${CMAKE_BINARY_DIR}/wayland)
file(MAKE_DIRECTORY ${FIVEED_WL_GEN})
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

# CARGO names the cargo to run. Otherwise the first cargo on PATH or in ~/.cargo/bin is used.
if(DEFINED ENV{CARGO} AND NOT "$ENV{CARGO}" STREQUAL "")
    set(FIVEED_CARGO "$ENV{CARGO}" CACHE FILEPATH "cargo used to build the Rust editor")
endif()
find_program(FIVEED_CARGO cargo HINTS "$ENV{CARGO_HOME}/bin" "$ENV{HOME}/.cargo/bin" REQUIRED)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${PROJECT_SOURCE_DIR}/Cargo.toml)
# Packages link FreeType statically: freetype-sys needs FreeType 2.13.2 or newer,
# which Ubuntu 22.04, Debian 12 and AlmaLinux 9 do not have.
# Keep the cargo output in the build directory. Run from the source tree so that
# rustup finds rust-toolchain.toml and cargo finds the workspace.
set(FIVEED_RUST_TARGET_DIR ${CMAKE_BINARY_DIR}/cargo-target)
set(FIVEED_RUST_BINARY ${FIVEED_RUST_TARGET_DIR}/release/5ed-rs)
add_custom_target(5ed_rust ALL
    COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${FIVEED_RUST_TARGET_DIR}
            CARGO_PROFILE_RELEASE_STRIP=symbols
            ${FIVEED_CARGO} build --release --locked -p fiveed-app --features bundled-freetype
    BYPRODUCTS ${FIVEED_RUST_BINARY}
    WORKING_DIRECTORY ${PROJECT_SOURCE_DIR}
    COMMENT "Building the Rust editor with cargo"
    VERBATIM)

include(GNUInstallDirs)
set(FIVEED_INSTALL_PKGDIR ${CMAKE_INSTALL_LIBDIR}/5ed)
install(PROGRAMS ${FIVEED_RUST_BINARY} DESTINATION ${FIVEED_INSTALL_PKGDIR} RENAME 5ed)
install(DIRECTORY ${PROJECT_SOURCE_DIR}/ship_files/ DESTINATION ${FIVEED_INSTALL_PKGDIR})
install(CODE "
    file(MAKE_DIRECTORY \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_BINDIR}\")
    file(CREATE_LINK \"../${FIVEED_INSTALL_PKGDIR}/5ed\"
         \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_BINDIR}/5ed\" SYMBOLIC)
")
install(FILES ${PROJECT_SOURCE_DIR}/packaging/${FIVEED_APP_ID}.desktop
        DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES ${PROJECT_SOURCE_DIR}/packaging/${FIVEED_APP_ID}.metainfo.xml
        DESTINATION ${CMAKE_INSTALL_DATADIR}/metainfo)
set(fiveed_icon ${PROJECT_SOURCE_DIR}/packaging/5ed.png)
install(FILES ${fiveed_icon}
        DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/48x48/apps RENAME ${FIVEED_APP_ID}.png)
foreach(size 128 256)
    install(FILES ${PROJECT_SOURCE_DIR}/packaging/icon-${size}.png
            DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/${size}x${size}/apps RENAME ${FIVEED_APP_ID}.png)
endforeach()
install(FILES ${PROJECT_SOURCE_DIR}/LICENSE ${PROJECT_SOURCE_DIR}/README.md
        DESTINATION ${CMAKE_INSTALL_DOCDIR})
install(FILES ${PROJECT_SOURCE_DIR}/LICENSE DESTINATION ${CMAKE_INSTALL_DOCDIR} RENAME copyright)

set(CPACK_PACKAGE_NAME 5ed)
set(CPACK_PACKAGE_VENDOR "5ed contributors")
set(CPACK_PACKAGE_CONTACT "Sam Hood <samjdhood@gmail.com>")
set(CPACK_PACKAGE_HOMEPAGE_URL "https://github.com/colorlesspilgrimage/5ed")
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "Fast, keyboard-driven code editor for Wayland")
set(CPACK_PACKAGE_DESCRIPTION "5ed is a code editor for Linux on Wayland, derived from 4coder. It has a code index, build and jump to errors, project commands, a git panel, terminal and agent panes, and themes.")
set(CPACK_RESOURCE_FILE_LICENSE ${PROJECT_SOURCE_DIR}/LICENSE)
set(CPACK_PACKAGING_INSTALL_PREFIX /usr)
set(CPACK_STRIP_FILES ON)
set(CPACK_SOURCE_GENERATOR "")
set(CPACK_DEBIAN_FILE_NAME DEB-DEFAULT)
set(CPACK_DEBIAN_PACKAGE_SECTION editors)
set(CPACK_DEBIAN_PACKAGE_SHLIBDEPS ON)
set(CPACK_RPM_FILE_NAME RPM-DEFAULT)
set(CPACK_RPM_PACKAGE_RELEASE 1)
set(CPACK_RPM_PACKAGE_LICENSE "MIT AND OFL-1.1 AND GPL-2.0-only WITH Font-exception-2.0")
set(CPACK_RPM_PACKAGE_GROUP "Applications/Editors")
set(CPACK_RPM_PACKAGE_URL "${CPACK_PACKAGE_HOMEPAGE_URL}")
set(CPACK_RPM_PACKAGE_DESCRIPTION "${CPACK_PACKAGE_DESCRIPTION}")
set(CPACK_RPM_PACKAGE_AUTOREQ yes)
set(CPACK_RPM_PACKAGE_AUTOPROV no)
# Debian and RPM sort 2.0.0~dev before 2.0.0, so a pre-release version keeps its meaning.
string(REPLACE "-" "~" CPACK_PACKAGE_VERSION "${fiveed_version}")
# The Rust editor opens these with dlopen, so shlibdeps and rpm cannot see them.
# It needs no libwayland-cursor or libOpenGL: it reads cursor themes itself and loads GL through EGL.
set(CPACK_DEBIAN_PACKAGE_DEPENDS "libwayland-client0, libwayland-egl1, libxkbcommon0, libegl1")
set(CPACK_RPM_PACKAGE_REQUIRES
    "libwayland-client.so.0()(64bit), libwayland-egl.so.1()(64bit), libxkbcommon.so.0()(64bit), libEGL.so.1()(64bit)")
set(CPACK_RPM_SPEC_MORE_DEFINE "%define _build_id_links none")
set(CPACK_RPM_EXCLUDE_FROM_AUTO_FILELIST_ADDITION
    /usr/share/applications /usr/share/metainfo /usr/share/doc
    /usr/share/icons /usr/share/icons/hicolor
    /usr/share/icons/hicolor/48x48 /usr/share/icons/hicolor/48x48/apps
    /usr/share/icons/hicolor/128x128 /usr/share/icons/hicolor/128x128/apps
    /usr/share/icons/hicolor/256x256 /usr/share/icons/hicolor/256x256/apps)
include(CPack)

add_custom_target(check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-docs.sh ${PROJECT_SOURCE_DIR}
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-docs.sh ${PROJECT_SOURCE_DIR}
    VERBATIM)

enable_testing()
add_test(NAME check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/check-docs.sh ${PROJECT_SOURCE_DIR})
add_test(NAME test-check-docs
    COMMAND ${PROJECT_SOURCE_DIR}/scripts/test-check-docs.sh ${PROJECT_SOURCE_DIR})
