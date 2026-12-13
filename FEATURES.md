# Features

Name: OpenGL 3.3 core context.

The editor draws with an OpenGL 3.3 core context made with EGL on Wayland.

Entry point: ./build/5ed

Use:

1. Run the Debug setup. Install the packages. Configure with g++. Build the tree.

        sudo apt-get update && sudo apt-get install -y g++ cmake pkg-config libfreetype-dev libwayland-dev wayland-protocols libxkbcommon-dev libegl-dev libopengl-dev && cmake -S . -B build -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_COMPILER=g++ -DFIVEED_EDITOR=cpp && cmake --build build -j

2. Run ./build/5ed from the build directory in a Wayland session (or start a headless compositor: WLR_BACKENDS=headless WLR_RENDERER=pixman sway). Use a private HOME.

3. Read the app id of the window with swaymsg -t get_tree.

Check:

Run scripts/check-release-link.sh "$PWD" "$PWD/build/release".
The output contains PASS: ipo-symbol-type.

Code and tests:

src/platform/opengl/5ed_opengl_context.h
src/platform/opengl/5ed_opengl_load.h
src/platform/opengl/5ed_opengl_render.cpp
src/platform/linux/linux_5ed.cpp
src/platform/linux/linux_5ed_keysym.cpp
src/platform/linux/linux_5ed_wayland.cpp
src/platform/linux/linux_5ed_xkb.cpp
src/platform/linux/linux_5ed_wayland_clipboard.cpp
src/platform/linux/linux_5ed_wayland_cursor.cpp
src/platform/linux/linux_5ed_wayland_csd.cpp
src/platform/linux/tests/5ed_wlpointer.c
src/platform/linux/tests/5ed_wl_keys.c
src/platform/linux/tests/protocol/virtual-keyboard-unstable-v1.xml
scripts/smoke-gui.sh
src/platform/linux/tests/protocol/wlr-virtual-pointer-unstable-v1.xml
scripts/smoke-wayland-input.sh
src/platform/linux/tests/5ed_xkb_test.cpp
scripts/smoke-wayland.sh
src/platform/linux/tests/5ed_gl_context_attribs_test.cpp
scripts/check-opengl.sh
scripts/check-release-link.sh
scripts/test-check-opengl.sh
