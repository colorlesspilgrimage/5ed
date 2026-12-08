# Features

Name: OpenGL 3.3 core context.

The editor draws with an OpenGL 3.3 core context on X11 and GLX.

Entry point: ./build/5ed

Use:

1. Run the Debug setup. Install the packages. Configure with g++. Build the tree.

        sudo apt-get update && sudo apt-get install -y g++ cmake pkg-config libgl-dev mesa-common-dev libx11-dev libxfixes-dev libfreetype-dev && cmake -S . -B build -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_COMPILER=g++ && cmake --build build -j

2. Run ./build/5ed from the build directory. Use a private HOME. Save XAUTHORITY before you change HOME.

3. Read the window name with xwininfo.

Check:

Run scripts/check-release-link.sh "$PWD" "$PWD/build/release".
The output contains PASS: ipo-symbol-type.

Code and tests:

src/platform/opengl/5ed_opengl_context.h
src/platform/opengl/5ed_opengl_load.h
src/platform/opengl/5ed_opengl_fail.h
src/platform/opengl/5ed_opengl_render.cpp
src/platform/linux/linux_5ed.cpp
src/platform/linux/linux_5ed_x11.cpp
src/platform/linux/linux_5ed_wayland.cpp
src/platform/linux/linux_5ed_xkb.cpp
src/platform/linux/linux_5ed_wayland_clipboard.cpp
src/platform/linux/linux_5ed_wayland_cursor.cpp
src/platform/linux/linux_5ed_wayland_csd.cpp
src/platform/linux/tests/5ed_wlpointer.c
src/platform/linux/tests/protocol/wlr-virtual-pointer-unstable-v1.xml
scripts/smoke-wayland-input.sh
src/platform/linux/tests/5ed_xkb_test.cpp
scripts/smoke-wayland.sh
src/platform/linux/tests/5ed_gl_context_attribs_test.cpp
src/platform/linux/tests/5ed_glx_fail_test.cpp
scripts/check-opengl.sh
scripts/check-release-link.sh
scripts/test-check-opengl.sh
