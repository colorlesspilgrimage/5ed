> **Historical record (point-in-time).** This design and plan record is retained for context and is not current build, usage or maintenance guidance. See [README](README.md) and [docs](docs/README.md).

# Native Wayland window: design and plan

Status: done. Wayland is the only window system of 5ed: the X11 backend (`linux_5ed_x11.cpp`), GLX, XIM, the `FIVEED_WAYLAND` option and `FIVEED_BACKEND` are removed. This file is the design and the history; the text below describes the X11 code as it was when the plan was written.
The plan was written when 5ed ran on Wayland through XWayland, which has costs: blurry output on fractional scale, an X11 clipboard bridge, XIM for input methods.

## Goal

- One binary. Pick the backend at start from the environment (`WAYLAND_DISPLAY` set and no override, else X11. The override is a command-line flag, name decided in Stage 3).
- Keep the OpenGL 3.3 core renderer. It is context-agnostic (`src/platform/opengl/5ed_opengl_render.cpp`).
- Keep the X11 backend working until Wayland has parity (done: the X11 backend was removed after stage 5).

## Where X11, GLX and XIM touch the code

All of it is under `src/platform/`. The core and custom layers have no window-system calls.

### `src/platform/linux/linux_5ed_x11.cpp` (moved here from `linux_5ed.cpp` in Stage 1)

- `Linux_Vars`: `dpy`, `win`, `xim`, `xic`, `xkb`, `xkb_event`, `xkb_group`, `prev_filtered_key`, `xcursors`, `hidden_cursor`, `atom_*`, `has_xfixes`, `xfixes_selection_event`.
- `linux_x11_init`: `XOpenDisplay`, atoms, window creation, `_NET_WM_*` and `WM_*` properties, `XMapWindow`, `XSetWMProtocols`, XFixes selection input, `setlocale`, `XOpenIM`, `XCreateIC`, `XSelectInput`, `XkbQueryExtension`, `XkbGetMap`, `XkbSetDetectableAutoRepeat`, cursor creation.
- `glx_init`, `glx_get_config`, `glx_create_context`, `glx_error_handler`: GLX 1.3 check, FBConfig choice, `glXCreateContextAttribsARB`, `glXMakeCurrent`, then `linux_gl_load_procs`.
- `linux_set_icon`: `_NET_WM_ICON` property.
- `linux_set_wm_state`, `linux_window_maximize`, `linux_window_fullscreen`: `_NET_WM_STATE` client messages.
- `linux_keycode_init`, `linux_keycode_init_common`, `linux_keycode_init_language`, `linux_keycode_init_physical`: XKB key names and `XkbKeycodeToKeysym` to `Key_Code` tables.
- `linux_numlock_convert`.
- `linux_clipboard_send`, `linux_clipboard_recv` (two overloads): X11 selection protocol (CLIPBOARD, UTF8_STRING, TARGETS).
- `system_get_clipboard`, `system_post_clipboard`: use the two above.
- `linux_handle_x11_events`: the whole event switch (key, button, motion, focus, enter/leave, configure, client message, selection, expose, XFixes, XKB state).
- `linux_epoll_init`: adds `ConnectionNumber(dpy)` to epoll as `EPOLL_X11`.
- `linux_epoll_process`: handles `EPOLL_X11`.
- The `window_*` functions (the seam, below).

### `src/platform/linux/linux_5ed_functions.cpp` (before Stage 1; these now call the `window_*` functions)

- `system_get_screen_scale_factor`: `DisplayWidth*` and `DisplayWidthMM*` (the XSETTINGS probe was removed in shrink phase 4d).
- `system_show_mouse_cursor`: `XDefineCursor`.
- `system_set_fullscreen`, `system_is_fullscreen`: `_NET_WM_STATE` property read.

### Fatal errors

- `system_fatal_error` (in `linux_5ed.cpp`): prints `Fatal Error: <text>` to stderr and exits with status 1. The hand-drawn Xlib error box was removed in shrink phase 4d, so there is nothing to port.

### `src/platform/opengl/`

- `5ed_opengl_context.h`: `GLX_CONTEXT_*_ARB` attribute list (3.3 core).
- `5ed_opengl_fail.h`: `glx_fail_cleanup`, GLX/Xlib types.
- `5ed_opengl_load.h`: `glXGetProcAddressARB` in `linux_gl_load_procs`.
- `5ed_opengl_render.cpp` has no GLX call. It stays.

### Build and tests

- `CMakeLists.txt`: `find_package(X11 ... Xfixes)`, `OpenGL::GL`.
- `src/platform/linux/tests/5ed_gl_context_attribs_test.cpp`, `5ed_glx_fail_test.cpp`, `scripts/check-opengl.sh`.

## The seam (stages 0 and 1 done)

`linux_5ed.cpp` declares the window functions. `linux_5ed_x11.cpp` defines them for X11 and holds all Xlib, XKB, XIM, XFixes and GLX code. A Wayland backend defines the same functions in `linux_5ed_wayland.cpp`.

- `window_init(argc, argv, settings)`: connect, create the window and the GL context, read the key tables.
- `window_event_fd()`: the descriptor for epoll.
- `window_has_pending_events()`, `window_handle_events()`
- `window_clipboard_needs_poll()`, `window_request_clipboard()`
- `window_set_title(char*)`, `window_set_cursor(Application_Mouse_Cursor)`, `window_show_cursor(i32)`
- `window_swap_buffers()`
- `window_get_scale()`
- `window_set_fullscreen(b32)`, `window_is_fullscreen()`

The system functions in `linux_5ed_functions.cpp` call these. The X11 types live in `X11_Vars` (`x11vars`), not in `Linux_Vars`. The X11 and GLX headers are still included at the top of `linux_5ed.cpp` (the OpenGL loader and the failure cleanup need the GLX types). A Wayland build moves them behind the backend choice in Stage 3.

## What replaces each piece

| X11 / GLX / XIM piece | Wayland replacement |
| --- | --- |
| `XOpenDisplay`, `ConnectionNumber` in epoll | `wl_display_connect`, `wl_display_get_fd`. Use `wl_display_prepare_read`, `wl_display_read_events`, `wl_display_dispatch_pending` when epoll reports the fd. Call `wl_display_flush` before each `epoll_wait`. |
| Window and `_NET_WM_*`, `WM_*`, title, app id | `wl_compositor`, `wl_surface`, `xdg_wm_base`, `xdg_surface`, `xdg_toplevel`. `xdg_toplevel_set_title`, `set_app_id("5ed")`, `set_min_size`. |
| `WM_DELETE_WINDOW` | `xdg_toplevel.close`. |
| `_NET_WM_PING` | `xdg_wm_base.ping` and `pong`. |
| Maximize, fullscreen, `system_is_fullscreen` | `xdg_toplevel_set_maximized`, `set_fullscreen`. Read state from the `xdg_toplevel.configure` state array. |
| Window position (the window-position command-line option) | Not available. Ignore it on Wayland and print a note. |
| `ConfigureNotify` | `xdg_toplevel.configure` plus `xdg_surface.configure` and `ack_configure`. Size 0x0 means "pick your own". |
| GLX FBConfig, `glXCreateContextAttribsARB` | EGL: `eglGetPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR)`, `eglChooseConfig`, `eglBindAPI(EGL_OPENGL_API)`, `eglCreateContext` with `EGL_CONTEXT_MAJOR_VERSION 3`, `MINOR 3`, `EGL_CONTEXT_OPENGL_PROFILE_MASK` core. |
| Window drawable | `wl_egl_window_create`, `eglCreateWindowSurface`. `wl_egl_window_resize` on configure. |
| `glXSwapBuffers`, swap interval | `eglSwapBuffers`, `eglSwapInterval(1)`. |
| `glXGetProcAddressARB` | `eglGetProcAddress`. |
| `glx_fail_cleanup` | EGL equivalent: `eglMakeCurrent(NO_CONTEXT)`, `eglDestroyContext`, `eglTerminate`. Same shape, so the existing failure tests can be copied. |
| XKB map, `XkbKeycodeToKeysym`, key name tables | `xkbcommon`: `xkb_context`, `xkb_keymap_new_from_buffer` (keymap fd from `wl_keyboard.keymap`), `xkb_state`. Keycode is evdev code plus 8. The physical table uses `xkb_keymap_key_get_name` (names like `AE01`). The language table uses `xkb_state_key_get_one_sym`. |
| XKB layout group change | `wl_keyboard.modifiers` carries the group. Update `xkb_state_update_mask`, then rebuild the tables. |
| `XkbSetDetectableAutoRepeat` | Wayland sends no repeat events. The client repeats from `wl_keyboard.repeat_info` with a `timerfd` in the existing epoll set. |
| `XLookupString`, XIM, dead keys | `xkb_state_key_get_utf8` for plain text. For compose use `xkb_compose_table` and `xkb_compose_state` (dead keys). For IME use `zwp_text_input_v3` (enable on focus, handle `commit_string`, `preedit_string`, `done`). |
| Mouse buttons and wheel | `wl_pointer.button` (evdev `BTN_LEFT`, `BTN_RIGHT`), `wl_pointer.axis` and `axis_discrete` (wheel step of 100 to match X11 buttons 4 and 5). |
| `XGrabPointer` during drag | Not needed. Wayland gives an implicit grab while a button is down. |
| Enter and leave | `wl_pointer.enter`, `leave`, `wl_keyboard.enter`, `leave` (clear buttons and modifiers on keyboard leave). |
| `XDefineCursor`, hidden cursor | `wl_cursor_theme` (`libwayland-cursor`) plus a cursor surface, or `wp_cursor_shape_v1` when offered. Hidden is `wl_pointer.set_cursor` with a null surface. |
| CLIPBOARD selection, XFixes | `wl_data_device_manager`: `wl_data_device.selection` event gives the offer (`text/plain;charset=utf-8`). Receive with `wl_data_offer_receive` into a pipe and read the pipe from epoll. Send with `wl_data_source` and the `send` event. Selection events replace XFixes notification, so `window_clipboard_needs_poll()` returns false. |
| `_NET_WM_ICON` | The `xdg-toplevel-icon-v1` protocol where offered. Else the desktop file `app_id` match. |
| DPI (the `_XSETTINGS` probe is gone; today it is the X server's reported screen size) | `wl_output.scale` (integer) and `wp_fractional_scale_v1` with `wp_viewporter`. Render at buffer scale. `system_get_screen_scale_factor` returns that scale. |
| Title bar | `zxdg_decoration_manager_v1` for server-side decoration. If the compositor lacks it (GNOME), the window has no title bar until a client-side drawing stage exists. |

## New dependencies

- Build-time: `wayland-scanner` (generate protocol glue from `xdg-shell.xml`, `text-input-unstable-v3.xml`, `fractional-scale-v1.xml`, `viewporter.xml`, `xdg-decoration-unstable-v1.xml`, `cursor-shape-v1.xml`), `wayland-protocols` XML.
- Link: `wayland-client`, `wayland-egl`, `wayland-cursor`, `egl`, `xkbcommon`.
- All Wayland deps stay behind a CMake option (`FIVEED_WAYLAND`, default OFF until Stage 4). With it OFF the build is the same as today.

## Staged plan

Each stage must leave the tree building and the X11 editor launching.

### Stage 0: seam in `main` (done)

- Seven `window_*` functions. The loop in `main` has no Xlib call.

### Stage 1: finish the seam (done)

- Add `window_init(argc, argv, settings)`, `window_event_fd()` (for epoll), `window_get_scale()`, `window_set_fullscreen()`, `window_is_fullscreen()`, `window_show_cursor()`.
- Make `system_*` functions in `linux_5ed_functions.cpp` call these. Remove `dpy` and `win` use from that file.
- Move the X11 code into `src/platform/linux/linux_5ed_x11.cpp` (one included file, same single-TU build). Move the GLX code with it.
- Move `linux_epoll_init`'s X11 fd registration behind `window_event_fd()`.
- Check: Debug and Release build, launch under Xvfb, `scripts/check-structure.sh`, `check-opengl`.
- Risk: the file moves conflict with other edits to `linux_5ed.cpp`. Do this when no other branch is open on that file.

### Stage 2: neutral input layer (tables done)

- Make keycode tables, `Key_Code` mapping and modifier handling take `xkb_keysym_t`. X11 gets keysyms from Xlib. Wayland gets them from xkbcommon. X11 keysym values equal xkbcommon keysym values, so the tables port without change.
- Option: use xkbcommon in the X11 backend too (`xkb_x11_keymap_new_from_device`). That gives one key path. Test it under Xvfb first.
- Add a test that maps known keysyms to `Key_Code` without a display. Done: `linux_5ed_keysym.cpp` holds the display-free tables and `test_keysym` tests them. The X11 backend calls them.

### Stage 3: Wayland backend, window only (done; input untested in a real compositor)

- `linux_5ed_wayland.cpp`: connect, registry, `xdg_toplevel`, EGL context (3.3 core), `eglSwapBuffers`, resize, close, title.
- Keyboard through xkbcommon with key repeat from the step timer (no timerfd: `system_now_time` and `linux_schedule_step`). Pointer buttons, motion, wheel.
- Backend choice at start (`window_init`): `FIVEED_BACKEND=wayland|x11` forces one (a forced Wayland with no compositor is fatal). Otherwise Wayland is tried first when `WAYLAND_DISPLAY` is set, and X11 is the fallback.
- Needs a Wayland session to test. Use a headless compositor (`weston --backend=headless`, `sway` with `WLR_BACKENDS=headless`) in CI. Rendering needs a software EGL (`mesa` llvmpipe).

### Stage 4: clipboard, cursor, scale, text input (done; text input untested with a real input method)

- `wl_data_device` clipboard with a pipe read from epoll.
- Cursor shapes and hide.
- Fractional scale and viewport.
- `zwp_text_input_v3` for IME and `xkb_compose` for dead keys.
- Fullscreen and maximize from settings.
- Turn `FIVEED_WAYLAND` on by default when tests pass. Done, and then more: the X11 backend and the option are removed.

### Stage 5: polish (decorations and icon done)

- Client-side decoration fallback (GNOME): done (`linux_5ed_wayland_csd.cpp`).
- `xdg-toplevel-icon-v1`: done where wayland-protocols has it.
- Drop XWayland-only workarounds: nothing to drop (the Wayland backend never had any).
- Optional: drop XIM from the X11 backend if Stage 2 made xkbcommon the single path. Done by removing the X11 backend.

## Risks and open points

- IME: `text-input-v3` needs the cursor rectangle for candidate windows (`set_cursor_rectangle`). The core does not expose the text cursor position yet. Without it candidates show at a fixed place.
- GNOME has no server-side decoration. A window without a title bar is not usable. Stage 5 is needed for GNOME.
- Window position (the window-position command-line option) and `XMoveWindow` have no Wayland equivalent.
- Global pointer position and `XGrabPointer` behaviour differ. Selection drag outside the window needs a test.
- The step timer and epoll loop stay as is. The Wayland fd joins it like the X11 fd does. Call `wl_display_flush` before blocking and handle `EAGAIN`.
- EGL vsync: `eglSwapBuffers` can block when the surface is hidden. Use frame callbacks (`wl_surface.frame`) to throttle, as the compositor stops callbacks for a hidden window.
- Link check: `libwayland-client` and `libxkbcommon` pull no extra system dependency beyond the ones listed.
