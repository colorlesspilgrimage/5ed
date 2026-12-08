// Linux platform layer: the Wayland and EGL window backend.
//
// This file is included by linux_5ed.cpp. It defines the wayland_window_*
// functions that the window_* functions in linux_5ed.cpp call (see
// WAYLAND_PLAN.md). Wayland is the only window system of 5ed.

#include "platform/linux/linux_5ed_keysym.cpp"
#include "platform/linux/linux_5ed_xkb.cpp"

#define CSD_BORDER 6        // logical pixels of the border that resizes
#define CSD_TITLE 34        // logical height of the title bar
#define CSD_BUTTON_W 42     // logical width of a button

typedef i32 Csd_Hit;
enum{
    CsdHit_None,
    CsdHit_Title,
    CsdHit_Minimize,
    CsdHit_Maximize,
    CsdHit_Close,
    CsdHit_Top,
    CsdHit_Bottom,
    CsdHit_Left,
    CsdHit_Right,
    CsdHit_TopLeft,
    CsdHit_TopRight,
    CsdHit_BottomLeft,
    CsdHit_BottomRight,
};


enum{
    CsdPart_Top,
    CsdPart_Left,
    CsdPart_Right,
    CsdPart_Bottom,
    CsdPart_Count
};

// The mouse buttons of the kernel (linux/input-event-codes.h).
#define WAYLAND_BTN_LEFT 0x110
#define WAYLAND_BTN_RIGHT 0x111
#define WAYLAND_BTN_MIDDLE 0x112

#define WAYLAND_MAX_OUTPUTS 8
#define WAYLAND_MAX_SENDS 8

struct Wayland_Output {
    struct wl_output* output;
    i32 scale;      // whole-number scale the compositor reports
    b32 entered;    // the window is on this output
};

// A clipboard offer from another client, with the text types it has.
struct Wayland_Offer {
    struct wl_data_offer* offer;
    b32 utf8;           // text/plain;charset=utf-8
    b32 utf8_string;    // UTF8_STRING (X11 clients through XWayland)
    b32 plain;          // text/plain
};

// A clipboard write to a pipe of another client, finished when the pipe can take it.
struct Wayland_Send {
    int fd;
    char* data;
    size_t size;
    size_t done;
    b32 watched;
};

// One of the four rectangles around the window that make its decorations.
struct Wayland_Csd_Part {
    struct wl_surface* surface;
    struct wl_subsurface* subsurface;
    i32 x, y, w, h;     // logical rectangle, relative to the window; w is 0 when hidden
};

// The decorations the window draws itself (see linux_5ed_wayland_csd.cpp).
struct Wayland_Csd {
    Wayland_Csd_Part parts[CsdPart_Count];
    b32 wanted;         // the compositor wants the window to decorate itself (or has no say)
    b32 forced;         // 1: FIVEED_DECORATIONS=client, 2: =server
    b32 active;         // the decorations are drawn
    b32 activated;      // the window has the focus
    b32 maximized;
    b32 tiled;
    Csd_Hit hover;
    Csd_Hit pressed;
    i32 pointer_part;   // the part the pointer is in, or -1
    i32 pointer_x;
    i32 pointer_y;
    Csd_Hit last_click_hit;
    u32 last_click_time;
    FT_Library ft;
    FT_Face face;
    b32 font_failed;
    char title[256];
};

struct Wayland_Vars {
    struct wl_display* display;
    struct wl_registry* registry;
    struct wl_compositor* compositor;
    struct xdg_wm_base* wm_base;
    struct wl_shm* shm;
    u32 compositor_version;
    
    struct wl_surface* surface;
    struct xdg_surface* xdg_surface;
    struct xdg_toplevel* toplevel;
    struct wl_egl_window* egl_window;
    
    EGLDisplay egl_display;
    EGLConfig egl_config;
    EGLContext egl_context;
    EGLSurface egl_surface;
    
    // The size the compositor asked for, applied when the xdg_surface configure arrives.
    i32 pending_w;
    i32 pending_h;
    b32 pending_fullscreen;
    b32 pending_maximized;
    b32 pending_tiled;
    b32 pending_activated;
    b32 got_configure;
    
    b32 fullscreen;
    b32 should_step;
    
    // Scale. The window size in the compositor's units is logical_w by logical_h;
    // render_target is in pixels: logical times scale. A fractional scale (the
    // wp_fractional_scale protocol) is shown with a viewport. Without it the scale is a
    // whole number the compositor reports and the buffer scale is set to it.
    f32 scale;
    i32 integer_scale;
    b32 fractional;
    i32 logical_w;
    i32 logical_h;
    struct wp_viewporter* viewporter;
    struct wp_viewport* viewport;
    struct wp_fractional_scale_manager_v1* fractional_manager;
    struct wp_fractional_scale_v1* fractional_scale;
    Wayland_Output outputs[WAYLAND_MAX_OUTPUTS];
    
    // Decoration.
    struct wl_subcompositor* subcompositor;
    struct zxdg_decoration_manager_v1* decoration_manager;
    struct zxdg_toplevel_decoration_v1* toplevel_decoration;
    Wayland_Csd csd;
#if FIVEED_WAYLAND_ICON
    struct xdg_toplevel_icon_manager_v1* icon_manager;
#endif
    
    // Input.
    struct wl_seat* seat;
    u32 seat_version;
    struct wl_keyboard* keyboard;
    struct wl_pointer* pointer;
    struct xkb_context* xkb_context;
    struct xkb_keymap* xkb_keymap;
    struct xkb_state* xkb_state;
    xkb_layout_index_t xkb_layout;
    Key_Code key_physical[XKB_KEY_TABLE_SIZE];
    Key_Code key_language[XKB_KEY_TABLE_SIZE];
    
    // The key that repeats while it is held. The compositor sends no repeat events.
    xkb_keycode_t repeat_key;
    u64 repeat_next_time;  // microseconds, as system_now_time
    u64 repeat_interval;
    u64 repeat_delay;
    b32 repeat_enabled;
    // Dead keys and compose sequences.
    struct xkb_compose_state* compose_state;
    
    // The serial of the last keyboard or button event: the clipboard needs it.
    u32 input_serial;
    
    // Pointer and cursor.
    u32 pointer_serial;
    struct wl_surface* pointer_surface;
    struct wp_cursor_shape_manager_v1* cursor_shape_manager;
    struct wp_cursor_shape_device_v1* cursor_shape_device;
    struct wl_cursor_theme* cursor_theme;
    i32 cursor_theme_scale;
    struct wl_surface* cursor_surface;
    Application_Mouse_Cursor cursor;
    b32 cursor_hidden;
    
    // Clipboard.
    struct wl_data_device_manager* data_manager;
    struct wl_data_device* data_device;
    struct wl_data_source* data_source;
    Wayland_Offer* selection_offer;
    int read_fd;
    char* read_buf;
    size_t read_size;
    size_t read_cap;
    Wayland_Send sends[WAYLAND_MAX_SENDS];
    
    // Text input (input methods).
    struct zwp_text_input_manager_v3* text_input_manager;
    struct zwp_text_input_v3* text_input;
    char* text_input_commit;
};

global Wayland_Vars wlvars;

#include "platform/linux/linux_5ed_wayland_clipboard.cpp"
#include "platform/linux/linux_5ed_wayland_cursor.cpp"
#include "platform/linux/linux_5ed_wayland_csd.cpp"

internal void wayland_seat_capabilities(void* data, struct wl_seat* seat, u32 caps);
internal void wayland_seat_name(void* data, struct wl_seat* seat, const char* name);

////////////////////////////////
// Scale

internal void wayland_apply_geometry(void);

internal void wayland_output_geometry(void*, struct wl_output*, i32, i32, i32, i32, i32, const char*, const char*, i32){}
internal void wayland_output_mode(void*, struct wl_output*, u32, i32, i32, i32){}
internal void wayland_output_name(void*, struct wl_output*, const char*){}
internal void wayland_output_description(void*, struct wl_output*, const char*){}
internal void wayland_output_done(void*, struct wl_output*){}

internal void
wayland_output_scale(void* /*data*/, struct wl_output* output, i32 factor){
    for (i32 i = 0; i < WAYLAND_MAX_OUTPUTS; i += 1){
        if (wlvars.outputs[i].output == output){
            wlvars.outputs[i].scale = factor;
        }
    }
}

// Without the version 6 event, the scale is the largest of the outputs the window is on.
internal i32
wayland_integer_scale_from_outputs(void){
    i32 scale = 0;
    for (i32 i = 0; i < WAYLAND_MAX_OUTPUTS; i += 1){
        if (wlvars.outputs[i].output != 0 && wlvars.outputs[i].entered && wlvars.outputs[i].scale > scale){
            scale = wlvars.outputs[i].scale;
        }
    }
    return((scale > 0)?scale:1);
}

internal void
wayland_set_integer_scale(i32 scale){
    if (scale < 1){
        scale = 1;
    }
    if (scale != wlvars.integer_scale){
        wlvars.integer_scale = scale;
        if (!wlvars.fractional){
            wlvars.scale = (f32)scale;
            wayland_apply_geometry();
        }
    }
}

internal void
wayland_surface_enter(void* /*data*/, struct wl_surface* /*surface*/, struct wl_output* output){
    for (i32 i = 0; i < WAYLAND_MAX_OUTPUTS; i += 1){
        if (wlvars.outputs[i].output == output){
            wlvars.outputs[i].entered = true;
        }
    }
    if (wlvars.compositor_version < 6){
        wayland_set_integer_scale(wayland_integer_scale_from_outputs());
    }
}

internal void
wayland_surface_leave(void* /*data*/, struct wl_surface* /*surface*/, struct wl_output* output){
    for (i32 i = 0; i < WAYLAND_MAX_OUTPUTS; i += 1){
        if (wlvars.outputs[i].output == output){
            wlvars.outputs[i].entered = false;
        }
    }
    if (wlvars.compositor_version < 6){
        wayland_set_integer_scale(wayland_integer_scale_from_outputs());
    }
}

internal void
wayland_surface_preferred_buffer_scale(void* /*data*/, struct wl_surface* /*surface*/, i32 factor){
    wayland_set_integer_scale(factor);
}

internal void wayland_surface_preferred_buffer_transform(void*, struct wl_surface*, u32){}

// The scale in 120ths: 180 is 1.5.
internal void
wayland_fractional_preferred_scale(void* /*data*/, struct wp_fractional_scale_v1* /*fractional*/, u32 scale){
    wlvars.fractional = true;
    wlvars.scale = (f32)scale/120.0f;
    wayland_apply_geometry();
}

// The pixel size of the window follows the logical size and the scale. With a
// viewport the buffer is in pixels and the surface is shown at the logical size;
// without it the buffer scale does the same for a whole-number scale.
internal void
wayland_apply_geometry(void){
    i32 w = (i32)(wlvars.logical_w*wlvars.scale + 0.5f);
    i32 h = (i32)(wlvars.logical_h*wlvars.scale + 0.5f);
    w = clamp_bot(50, w);
    h = clamp_bot(50, h);
    if (w != render_target.width || h != render_target.height){
        wlvars.should_step = true;
        render_target.width = w;
        render_target.height = h;
        if (wlvars.egl_window != 0){
            wl_egl_window_resize(wlvars.egl_window, w, h, 0, 0);
        }
    }
    if (wlvars.surface != 0){
        if (wlvars.fractional && wlvars.viewport != 0){
            wl_surface_set_buffer_scale(wlvars.surface, 1);
            wp_viewport_set_destination(wlvars.viewport, wlvars.logical_w, wlvars.logical_h);
        }
        else{
            wl_surface_set_buffer_scale(wlvars.surface, wlvars.integer_scale);
        }
    }
}

////////////////////////////////
// Listeners

internal void
wayland_registry_global(void* /*data*/, struct wl_registry* registry, u32 name, const char* interface, u32 version){
    if (strcmp(interface, "wl_compositor") == 0){
        // Version 6 sends the preferred whole-number scale.
        u32 v = (version < 6)?version:6;
        wlvars.compositor_version = v;
        wlvars.compositor = (struct wl_compositor*)wl_registry_bind(registry, name, &wl_compositor_interface, v);
    }
    else if (strcmp(interface, "wl_subcompositor") == 0){
        wlvars.subcompositor = (struct wl_subcompositor*)wl_registry_bind(registry, name, &wl_subcompositor_interface, 1);
    }
#if FIVEED_WAYLAND_ICON
    else if (strcmp(interface, "xdg_toplevel_icon_manager_v1") == 0){
        wlvars.icon_manager = (struct xdg_toplevel_icon_manager_v1*)wl_registry_bind(registry, name, &xdg_toplevel_icon_manager_v1_interface, 1);
    }
#endif
    else if (strcmp(interface, "wl_shm") == 0){
        wlvars.shm = (struct wl_shm*)wl_registry_bind(registry, name, &wl_shm_interface, 1);
    }
    else if (strcmp(interface, "wl_output") == 0){
        for (i32 i = 0; i < WAYLAND_MAX_OUTPUTS; i += 1){
            if (wlvars.outputs[i].output == 0){
                u32 v = (version < 2)?version:2;
                wlvars.outputs[i].output = (struct wl_output*)wl_registry_bind(registry, name, &wl_output_interface, v);
                wlvars.outputs[i].scale = 1;
                static struct wl_output_listener output_listener = {};
                output_listener.geometry = wayland_output_geometry;
                output_listener.mode = wayland_output_mode;
                output_listener.done = wayland_output_done;
                output_listener.scale = wayland_output_scale;
                output_listener.name = wayland_output_name;
                output_listener.description = wayland_output_description;
                wl_output_add_listener(wlvars.outputs[i].output, &output_listener, 0);
                break;
            }
        }
    }
    else if (strcmp(interface, "wl_data_device_manager") == 0){
        u32 v = (version < 3)?version:3;
        wlvars.data_manager = (struct wl_data_device_manager*)wl_registry_bind(registry, name, &wl_data_device_manager_interface, v);
    }
    else if (strcmp(interface, "wp_cursor_shape_manager_v1") == 0){
        wlvars.cursor_shape_manager = (struct wp_cursor_shape_manager_v1*)wl_registry_bind(registry, name, &wp_cursor_shape_manager_v1_interface, 1);
    }
    else if (strcmp(interface, "wp_viewporter") == 0){
        wlvars.viewporter = (struct wp_viewporter*)wl_registry_bind(registry, name, &wp_viewporter_interface, 1);
    }
    else if (strcmp(interface, "wp_fractional_scale_manager_v1") == 0){
        wlvars.fractional_manager = (struct wp_fractional_scale_manager_v1*)wl_registry_bind(registry, name, &wp_fractional_scale_manager_v1_interface, 1);
    }
    else if (strcmp(interface, "zwp_text_input_manager_v3") == 0){
        wlvars.text_input_manager = (struct zwp_text_input_manager_v3*)wl_registry_bind(registry, name, &zwp_text_input_manager_v3_interface, 1);
    }
    else if (strcmp(interface, "zxdg_decoration_manager_v1") == 0){
        wlvars.decoration_manager = (struct zxdg_decoration_manager_v1*)wl_registry_bind(registry, name, &zxdg_decoration_manager_v1_interface, 1);
    }
    else if (strcmp(interface, "wl_seat") == 0){
        u32 v = (version < 5)?version:5;
        wlvars.seat_version = v;
        wlvars.seat = (struct wl_seat*)wl_registry_bind(registry, name, &wl_seat_interface, v);
        static struct wl_seat_listener seat_listener = {};
        seat_listener.capabilities = wayland_seat_capabilities;
        seat_listener.name = wayland_seat_name;
        wl_seat_add_listener(wlvars.seat, &seat_listener, 0);
    }
    else if (strcmp(interface, "xdg_wm_base") == 0){
        u32 v = (version < 2)?version:2;
        wlvars.wm_base = (struct xdg_wm_base*)wl_registry_bind(registry, name, &xdg_wm_base_interface, v);
    }
}

internal void
wayland_registry_global_remove(void* /*data*/, struct wl_registry* /*registry*/, u32 /*name*/){
}

internal void
wayland_wm_base_ping(void* /*data*/, struct xdg_wm_base* wm_base, u32 serial){
    xdg_wm_base_pong(wm_base, serial);
}

internal void
wayland_toplevel_configure(void* /*data*/, struct xdg_toplevel* /*toplevel*/, i32 width, i32 height, struct wl_array* states){
    wlvars.pending_w = width;
    wlvars.pending_h = height;
    wlvars.pending_fullscreen = false;
    wlvars.pending_maximized = false;
    wlvars.pending_tiled = false;
    wlvars.pending_activated = false;
    u32* state = (u32*)states->data;
    u32* state_end = (u32*)((u8*)states->data + states->size);
    for (; state < state_end; state += 1){
        switch (*state){
            case XDG_TOPLEVEL_STATE_FULLSCREEN: wlvars.pending_fullscreen = true; break;
            case XDG_TOPLEVEL_STATE_MAXIMIZED: wlvars.pending_maximized = true; break;
            case XDG_TOPLEVEL_STATE_ACTIVATED: wlvars.pending_activated = true; break;
            case XDG_TOPLEVEL_STATE_TILED_LEFT:
            case XDG_TOPLEVEL_STATE_TILED_RIGHT:
            case XDG_TOPLEVEL_STATE_TILED_TOP:
            case XDG_TOPLEVEL_STATE_TILED_BOTTOM: wlvars.pending_tiled = true; break;
        }
    }
}

internal void
wayland_toplevel_close(void* /*data*/, struct xdg_toplevel* /*toplevel*/){
    wlvars.should_step = true;
    linuxvars.input.trans.trying_to_kill = true;
}

// The size and the state are final after the xdg_surface configure. Width and
// height 0 mean the window picks its own size.
internal void
wayland_surface_configure(void* /*data*/, struct xdg_surface* xdg_surface, u32 serial){
    xdg_surface_ack_configure(xdg_surface, serial);
    wlvars.got_configure = true;
    wlvars.fullscreen = wlvars.pending_fullscreen;
    
    wlvars.csd.maximized = wlvars.pending_maximized;
    wlvars.csd.tiled = wlvars.pending_tiled;
    wlvars.csd.activated = wlvars.pending_activated;
    wayland_csd_apply_choice();
    // The size is in the compositor's units and is the size of the window with its
    // decorations. 0 keeps the size the window has.
    i32 left, top, right, bottom;
    csd_insets(&left, &top, &right, &bottom);
    if (wlvars.pending_w > 0){
        wlvars.logical_w = clamp_bot(50, wlvars.pending_w - left - right);
    }
    if (wlvars.pending_h > 0){
        wlvars.logical_h = clamp_bot(50, wlvars.pending_h - top - bottom);
    }
    wayland_apply_geometry();
    wayland_csd_set_geometry();
    wayland_csd_update();
    wlvars.should_step = true;
}

////////////////////////////////
// EGL

internal void*
wayland_gl_proc(const char* name){
    return((void*)eglGetProcAddress(name));
}

internal b32
wayland_egl_init(void){
    PFNEGLGETPLATFORMDISPLAYPROC get_platform_display = (PFNEGLGETPLATFORMDISPLAYPROC)eglGetProcAddress("eglGetPlatformDisplay");
    if (get_platform_display != 0){
        wlvars.egl_display = get_platform_display(EGL_PLATFORM_WAYLAND_KHR, wlvars.display, 0);
    }
    else{
        wlvars.egl_display = eglGetDisplay((EGLNativeDisplayType)wlvars.display);
    }
    if (wlvars.egl_display == EGL_NO_DISPLAY){
        return false;
    }
    EGLint major = 0;
    EGLint minor = 0;
    if (!eglInitialize(wlvars.egl_display, &major, &minor)){
        return false;
    }
    if (!eglBindAPI(EGL_OPENGL_API)){
        return false;
    }
    
    static const EGLint config_attrs[] = {
        EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
        EGL_RED_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_DEPTH_SIZE, 24,
        EGL_STENCIL_SIZE, 8,
        EGL_NONE
    };
    EGLint config_count = 0;
    if (!eglChooseConfig(wlvars.egl_display, config_attrs, &wlvars.egl_config, 1, &config_count) || config_count < 1){
        return false;
    }
    
    wlvars.egl_context = eglCreateContext(wlvars.egl_display, wlvars.egl_config, EGL_NO_CONTEXT, opengl_context_attrib_list());
    if (wlvars.egl_context == EGL_NO_CONTEXT){
        return false;
    }
    return true;
}

internal b32
wayland_egl_make_current(void){
    wlvars.egl_window = wl_egl_window_create(wlvars.surface, render_target.width, render_target.height);
    if (wlvars.egl_window == 0){
        return false;
    }
    wlvars.egl_surface = eglCreateWindowSurface(wlvars.egl_display, wlvars.egl_config, (EGLNativeWindowType)wlvars.egl_window, 0);
    if (wlvars.egl_surface == EGL_NO_SURFACE){
        return false;
    }
    if (!eglMakeCurrent(wlvars.egl_display, wlvars.egl_surface, wlvars.egl_surface, wlvars.egl_context)){
        return false;
    }
    // Never block in eglSwapBuffers: a hidden window gets no frame callbacks. The
    // step timer paces the frames.
    eglSwapInterval(wlvars.egl_display, 0);
    if (!linux_gl_load_procs(wayland_gl_proc)){
        linux_gl_clear_procs();
        eglMakeCurrent(wlvars.egl_display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        return false;
    }
    return true;
}

////////////////////////////////
// Text and key helpers

// Keeps the characters that go into a buffer: printable ASCII, tab, newline (from
// a carriage return) and every byte of UTF-8.
internal String_Const_u8
linux_filter_text(Arena* arena, u8* buf, int len) {
    u8* const result = push_array(arena, u8, len);
    u8* outp = result;
    
    for(int i = 0; i < len; ++i) {
        u8 c = buf[i];
        
        if(c == '\r') {
            *outp++ = '\n';
        } else if(c > 127 || (' ' <= c && c <= '~') || c == '\t') {
            *outp++ = c;
        }
    }
    
    return SCu8(result, outp - result);
}

// With Num Lock off the keypad keys are the navigation keys.
internal Key_Code
linux_numlock_convert(Key_Code in){
    static const Key_Code lookup[] = {
        KeyCode_Insert,
        KeyCode_End,
        KeyCode_Down,
        KeyCode_PageDown,
        KeyCode_Left,
        0,
        KeyCode_Right,
        KeyCode_Home,
        KeyCode_Up,
        KeyCode_PageUp,
        0, 0, 0,
        KeyCode_Delete,
    };
    
    if(in >= KeyCode_NumPad0 && in <= KeyCode_NumPadDot) {
        Key_Code ret = lookup[in - KeyCode_NumPad0];
        if(ret != 0) {
            return ret;
        }
    }
    
    return in;
}

////////////////////////////////
// Keyboard

internal void
wayland_clear_buttons_and_modifiers(void){
    linuxvars.input.pers.mouse_l = false;
    linuxvars.input.pers.mouse_r = false;
    linuxvars.input.pers.mouse_m = false;
    block_zero_struct(&linuxvars.input.pers.modifiers);
}

internal void
wayland_set_modifiers_from_state(void){
    Input_Modifier_Set_Fixed* mods = &linuxvars.input.pers.modifiers;
    struct xkb_state* state = wlvars.xkb_state;
    set_modifier(mods, KeyCode_Shift, xkb_state_mod_name_is_active(state, XKB_MOD_NAME_SHIFT, XKB_STATE_MODS_EFFECTIVE) > 0);
    set_modifier(mods, KeyCode_Control, xkb_state_mod_name_is_active(state, XKB_MOD_NAME_CTRL, XKB_STATE_MODS_EFFECTIVE) > 0);
    set_modifier(mods, KeyCode_CapsLock, xkb_state_mod_name_is_active(state, XKB_MOD_NAME_CAPS, XKB_STATE_MODS_EFFECTIVE) > 0);
    set_modifier(mods, KeyCode_Alt, xkb_state_mod_name_is_active(state, XKB_MOD_NAME_ALT, XKB_STATE_MODS_EFFECTIVE) > 0);
}

internal Key_Code
wayland_key_code(xkb_keycode_t key){
    Key_Code result = 0;
    if (key < XKB_KEY_TABLE_SIZE){
        if (linuxvars.key_mode == KeyMode_Physical){
            result = wlvars.key_physical[key];
        }
        else{
            result = wlvars.key_language[key];
        }
    }
    // num lock off -> convert KP keys to Insert, Home, End etc.
    if (wlvars.xkb_state != 0 && xkb_state_mod_name_is_active(wlvars.xkb_state, XKB_MOD_NAME_NUM, XKB_STATE_MODS_EFFECTIVE) <= 0){
        result = linux_numlock_convert(result);
    }
    return(result);
}

internal void
wayland_key_press(xkb_keycode_t key){
    wlvars.should_step = true;
    Input_Modifier_Set_Fixed* mods = &linuxvars.input.pers.modifiers;
    wayland_set_modifiers_from_state();
    
    // The text is the symbol of the key with no modifier but Shift: Control and
    // Alt do not change it.
    xkb_keysym_t sym = xkb_state_key_get_one_sym(wlvars.xkb_state, key);
    u8 buf[64] = {};
    i32 len = xkb_keysym_to_utf8(sym, (char*)buf, sizeof(buf));
    len = (len > 0)?(len - 1):0;
    
    if (sym == XKB_KEY_ISO_Left_Tab){
        add_modifier(mods, KeyCode_Shift);
    }
    
    // Dead keys and the compose key: the compose table turns a sequence such as
    // dead acute then a into one character. A key in the middle of a sequence has no
    // text. Control and Alt are shortcuts, which never compose.
    b32 composing = false;
    b32 shortcut = has_modifier(mods, KeyCode_Control) || has_modifier(mods, KeyCode_Alt);
    if (wlvars.compose_state != 0 && !shortcut){
        xkb_compose_state_feed(wlvars.compose_state, sym);
        switch (xkb_compose_state_get_status(wlvars.compose_state)){
            case XKB_COMPOSE_COMPOSING:{
                composing = true;
                len = 0;
            }break;
            case XKB_COMPOSE_COMPOSED:{
                i32 composed = xkb_compose_state_get_utf8(wlvars.compose_state, (char*)buf, sizeof(buf));
                len = (composed > 0)?composed:0;
                xkb_compose_state_reset(wlvars.compose_state);
            }break;
            case XKB_COMPOSE_CANCELLED:{
                // The key that does not fit the sequence ends it and is dropped.
                len = 0;
                xkb_compose_state_reset(wlvars.compose_state);
            }break;
            default: break;
        }
    }
    else if (wlvars.compose_state != 0){
        xkb_compose_state_reset(wlvars.compose_state);
    }
    // A held key that started a sequence does not repeat.
    if (composing && wlvars.repeat_key == key){
        wlvars.repeat_key = 0;
    }
    
    Key_Code code = wayland_key_code(key);
    b32 is_dead = composing || (sym >= XKB_KEY_dead_grave && sym <= XKB_KEY_dead_greek && len == 0);
    
    Input_Event* key_event = 0;
    if (code != 0){
        add_modifier(mods, code);
        key_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
        key_event->kind = InputEventKind_KeyStroke;
        key_event->key.code = code;
        key_event->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);
        key_event->key.flags = 0;
        if (is_dead){
            key_event->key.flags |= KeyFlag_IsDeadKey;
        }
    }
    
    Input_Event* text_event = 0;
    if (len > 0){
        String_Const_u8 str = linux_filter_text(&linuxvars.frame_arena, buf, len);
        if (str.size > 0){
            text_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
            text_event->kind = InputEventKind_TextInsert;
            text_event->text.string = str;
        }
    }
    if (key_event != 0 && text_event != 0){
        key_event->key.first_dependent_text = text_event;
    }
}

internal void
wayland_key_release(xkb_keycode_t key){
    wlvars.should_step = true;
    Input_Modifier_Set_Fixed* mods = &linuxvars.input.pers.modifiers;
    wayland_set_modifiers_from_state();
    Key_Code code = wayland_key_code(key);
    if (code != 0){
        remove_modifier(mods, code);
        Input_Event* key_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
        key_event->kind = InputEventKind_KeyRelease;
        key_event->key.code = code;
        key_event->key.modifiers = copy_modifier_set(&linuxvars.frame_arena, mods);
    }
}

internal void
wayland_keyboard_keymap(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 format, i32 fd, u32 size){
    if (format != WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1){
        close(fd);
        return;
    }
    void* map = mmap(0, size, PROT_READ, MAP_PRIVATE, fd, 0);
    close(fd);
    if (map == MAP_FAILED){
        return;
    }
    struct xkb_keymap* keymap = xkb_keymap_new_from_string(wlvars.xkb_context, (const char*)map, XKB_KEYMAP_FORMAT_TEXT_V1, XKB_KEYMAP_COMPILE_NO_FLAGS);
    munmap(map, size);
    if (keymap == 0){
        return;
    }
    struct xkb_state* state = xkb_state_new(keymap);
    if (state == 0){
        xkb_keymap_unref(keymap);
        return;
    }
    if (wlvars.xkb_state != 0){
        xkb_state_unref(wlvars.xkb_state);
    }
    if (wlvars.xkb_keymap != 0){
        xkb_keymap_unref(wlvars.xkb_keymap);
    }
    wlvars.xkb_keymap = keymap;
    wlvars.xkb_state = state;
    wlvars.xkb_layout = 0;
    xkb_build_key_tables(keymap, state, wlvars.key_physical, wlvars.key_language);
}

internal void
wayland_keyboard_enter(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 serial, struct wl_surface* /*surface*/, struct wl_array* /*keys*/){
    wlvars.input_serial = serial;
    wayland_clear_buttons_and_modifiers();
    wlvars.should_step = true;
}

internal void
wayland_keyboard_leave(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 /*serial*/, struct wl_surface* /*surface*/){
    wayland_clear_buttons_and_modifiers();
    wlvars.repeat_key = 0;
    wlvars.should_step = true;
}

internal void
wayland_keyboard_key(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 serial, u32 /*time*/, u32 evdev_key, u32 state){
    wlvars.input_serial = serial;
    if (wlvars.xkb_state == 0){
        return;
    }
    xkb_keycode_t key = evdev_key + 8;
    if (state == WL_KEYBOARD_KEY_STATE_PRESSED){
        wayland_key_press(key);
        if (wlvars.repeat_enabled && xkb_keymap_key_repeats(wlvars.xkb_keymap, key)){
            wlvars.repeat_key = key;
            wlvars.repeat_next_time = system_now_time() + wlvars.repeat_delay;
        }
    }
    else{
        wayland_key_release(key);
        if (wlvars.repeat_key == key){
            wlvars.repeat_key = 0;
        }
    }
}

internal void
wayland_keyboard_modifiers(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 /*serial*/, u32 depressed, u32 latched, u32 locked, u32 group){
    if (wlvars.xkb_state == 0){
        return;
    }
    xkb_state_update_mask(wlvars.xkb_state, depressed, latched, locked, 0, 0, group);
    // A new layout (group) changes what the keys mean.
    xkb_layout_index_t layout = xkb_state_serialize_layout(wlvars.xkb_state, XKB_STATE_LAYOUT_EFFECTIVE);
    if (layout != wlvars.xkb_layout){
        wlvars.xkb_layout = layout;
        xkb_build_key_tables(wlvars.xkb_keymap, wlvars.xkb_state, wlvars.key_physical, wlvars.key_language);
    }
}

internal void
wayland_keyboard_repeat_info(void* /*data*/, struct wl_keyboard* /*keyboard*/, i32 rate, i32 delay){
    wlvars.repeat_enabled = (rate > 0);
    wlvars.repeat_interval = (rate > 0)?(Million(1)/(u64)rate):0;
    wlvars.repeat_delay = (u64)delay*Thousand(1);
}

// Sends the repeats of the held key that are due, and asks for the next step.
internal void
wayland_do_key_repeat(void){
    if (wlvars.repeat_key == 0 || wlvars.xkb_state == 0){
        return;
    }
    u64 now = system_now_time();
    // A stall must not send a burst: skip to the present after a few repeats.
    for (i32 count = 0; count < 8 && now >= wlvars.repeat_next_time; count += 1){
        wayland_key_press(wlvars.repeat_key);
        wlvars.repeat_next_time += wlvars.repeat_interval;
    }
    if (now >= wlvars.repeat_next_time){
        wlvars.repeat_next_time = now + wlvars.repeat_interval;
    }
    linux_schedule_step();
}

////////////////////////////////
// Text input (input methods)
//
// The compositor sends the text an input method (IME) composed as a commit. It is
// the same as typed text. Preedit text is not shown: the input method shows its own
// candidate window. The window does not tell where the text cursor is, so the
// candidate window is placed at the pointer.

internal void
wayland_text_input_update_rectangle(void){
    if (wlvars.text_input == 0){
        return;
    }
    i32 x = (i32)(linuxvars.input.pers.mouse.x/wlvars.scale);
    i32 y = (i32)(linuxvars.input.pers.mouse.y/wlvars.scale);
    zwp_text_input_v3_set_cursor_rectangle(wlvars.text_input, x, y, 1, (i32)(20/wlvars.scale + 1));
    zwp_text_input_v3_commit(wlvars.text_input);
}

internal void
wayland_text_input_enter(void* /*data*/, struct zwp_text_input_v3* text_input, struct wl_surface* /*surface*/){
    zwp_text_input_v3_enable(text_input);
    zwp_text_input_v3_set_content_type(text_input, ZWP_TEXT_INPUT_V3_CONTENT_HINT_NONE, ZWP_TEXT_INPUT_V3_CONTENT_PURPOSE_NORMAL);
    wayland_text_input_update_rectangle();
    zwp_text_input_v3_commit(text_input);
}

internal void
wayland_text_input_leave(void* /*data*/, struct zwp_text_input_v3* text_input, struct wl_surface* /*surface*/){
    zwp_text_input_v3_disable(text_input);
    zwp_text_input_v3_commit(text_input);
}

internal void wayland_text_input_preedit_string(void*, struct zwp_text_input_v3*, const char*, i32, i32){}
internal void wayland_text_input_delete_surrounding_text(void*, struct zwp_text_input_v3*, u32, u32){}

internal void
wayland_text_input_commit_string(void* /*data*/, struct zwp_text_input_v3* /*text_input*/, const char* text){
    free(wlvars.text_input_commit);
    wlvars.text_input_commit = (text != 0)?strdup(text):0;
}

// All the events since the last done are one change.
internal void
wayland_text_input_done(void* /*data*/, struct zwp_text_input_v3* /*text_input*/, u32 /*serial*/){
    if (wlvars.text_input_commit != 0){
        i32 len = (i32)strlen(wlvars.text_input_commit);
        if (len > 0){
            String_Const_u8 str = linux_filter_text(&linuxvars.frame_arena, (u8*)wlvars.text_input_commit, len);
            if (str.size > 0){
                Input_Event* text_event = push_input_event(&linuxvars.frame_arena, &linuxvars.input.trans.event_list);
                text_event->kind = InputEventKind_TextInsert;
                text_event->text.string = str;
                wlvars.should_step = true;
            }
        }
        free(wlvars.text_input_commit);
        wlvars.text_input_commit = 0;
    }
}

internal void
wayland_text_input_init(void){
    if (wlvars.text_input_manager == 0 || wlvars.seat == 0){
        return;
    }
    wlvars.text_input = zwp_text_input_manager_v3_get_text_input(wlvars.text_input_manager, wlvars.seat);
    static struct zwp_text_input_v3_listener listener = {};
    listener.enter = wayland_text_input_enter;
    listener.leave = wayland_text_input_leave;
    listener.preedit_string = wayland_text_input_preedit_string;
    listener.commit_string = wayland_text_input_commit_string;
    listener.delete_surrounding_text = wayland_text_input_delete_surrounding_text;
    listener.done = wayland_text_input_done;
    zwp_text_input_v3_add_listener(wlvars.text_input, &listener, 0);
}

internal void
wayland_compose_init(void){
    const char* locale = getenv("LC_ALL");
    if (locale == 0 || locale[0] == 0){
        locale = getenv("LC_CTYPE");
    }
    if (locale == 0 || locale[0] == 0){
        locale = getenv("LANG");
    }
    if (locale == 0 || locale[0] == 0){
        locale = "C";
    }
    struct xkb_compose_table* table = xkb_compose_table_new_from_locale(wlvars.xkb_context, locale, XKB_COMPOSE_COMPILE_NO_FLAGS);
    if (table != 0){
        wlvars.compose_state = xkb_compose_state_new(table, XKB_COMPOSE_STATE_NO_FLAGS);
        xkb_compose_table_unref(table);
    }
}

////////////////////////////////
// Pointer

// A pointer position of the compositor is in logical units, the window is in pixels.
internal Vec2_i32
wayland_pointer_position(wl_fixed_t x, wl_fixed_t y){
    i32 px = (i32)(wl_fixed_to_double(x)*wlvars.scale);
    i32 py = (i32)(wl_fixed_to_double(y)*wlvars.scale);
    Vec2_i32 result = { clamp(0, px, render_target.width - 1), clamp(0, py, render_target.height - 1) };
    return(result);
}

internal void
wayland_pointer_enter(void* /*data*/, struct wl_pointer* /*pointer*/, u32 serial, struct wl_surface* surface, wl_fixed_t x, wl_fixed_t y){
    wlvars.pointer_serial = serial;
    wlvars.pointer_surface = surface;
    i32 part = wayland_csd_part_of(surface);
    if (part >= 0){
        // On a decoration the pointer is out of the editor.
        linuxvars.input.pers.mouse_out_of_window = 1;
        wlvars.should_step = true;
        wayland_csd_pointer_at(part, x, y);
        wayland_cursor_apply();
        return;
    }
    linuxvars.input.pers.mouse_out_of_window = 0;
    linuxvars.input.pers.mouse = wayland_pointer_position(x, y);
    wlvars.should_step = true;
    // The cursor of the window is forgotten each time the pointer leaves it.
    wayland_cursor_apply();
}

internal void
wayland_pointer_leave(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*serial*/, struct wl_surface* surface){
    if (wayland_csd_part_of(surface) >= 0){
        wayland_csd_pointer_leave();
    }
    wlvars.pointer_surface = 0;
    linuxvars.input.pers.mouse_out_of_window = 1;
    wlvars.should_step = true;
}

internal void
wayland_pointer_motion(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*time*/, wl_fixed_t x, wl_fixed_t y){
    i32 part = wayland_csd_part_of(wlvars.pointer_surface);
    if (part >= 0){
        wayland_csd_pointer_at(part, x, y);
        return;
    }
    linuxvars.input.pers.mouse = wayland_pointer_position(x, y);
    wlvars.should_step = true;
}

internal void
wayland_pointer_button(void* /*data*/, struct wl_pointer* /*pointer*/, u32 serial, u32 time, u32 button, u32 state){
    wlvars.input_serial = serial;
    wlvars.should_step = true;
    if (wayland_csd_part_of(wlvars.pointer_surface) >= 0){
        wayland_csd_pointer_button(serial, time, button, state);
        return;
    }
    wayland_text_input_update_rectangle();
    b32 pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED);
    // The compositor gives an implicit grab while a button is down, so drags
    // outside the window still arrive.
    switch (button){
        case WAYLAND_BTN_LEFT:{
            if (pressed){ linuxvars.input.trans.mouse_l_press = true; } else{ linuxvars.input.trans.mouse_l_release = true; }
            linuxvars.input.pers.mouse_l = pressed;
        }break;
        case WAYLAND_BTN_MIDDLE:{
            if (pressed){ linuxvars.input.trans.mouse_m_press = true; } else{ linuxvars.input.trans.mouse_m_release = true; }
            linuxvars.input.pers.mouse_m = pressed;
        }break;
        case WAYLAND_BTN_RIGHT:{
            if (pressed){ linuxvars.input.trans.mouse_r_press = true; } else{ linuxvars.input.trans.mouse_r_release = true; }
            linuxvars.input.pers.mouse_r = pressed;
        }break;
    }
}

// One wheel notch is 10 units of value on the vertical axis and a step of 100 in 5ed.
internal void
wayland_pointer_axis(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*time*/, u32 axis, wl_fixed_t value){
    if (axis == WL_POINTER_AXIS_VERTICAL_SCROLL){
        i32 step = (i32)(wl_fixed_to_double(value)*10.0);
        i32 wheel = (i32)linuxvars.input.trans.mouse_wheel + step;
        linuxvars.input.trans.mouse_wheel = (i8)clamp(-127, wheel, 127);
        wlvars.should_step = true;
    }
}

internal void wayland_pointer_frame(void*, struct wl_pointer*){}
internal void wayland_pointer_axis_source(void*, struct wl_pointer*, u32){}
internal void wayland_pointer_axis_stop(void*, struct wl_pointer*, u32, u32){}
internal void wayland_pointer_axis_discrete(void*, struct wl_pointer*, u32, i32){}

////////////////////////////////
// Seat

// A keyboard or mouse can come and go (a USB keyboard, a virtual keyboard of a
// remote desktop). Each time the capability comes back there is a new device that
// sends its own keymap.
internal void
wayland_seat_capabilities(void* /*data*/, struct wl_seat* seat, u32 caps){
    if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) && wlvars.keyboard == 0){
        wlvars.keyboard = wl_seat_get_keyboard(seat);
        static struct wl_keyboard_listener listener = {};
        listener.keymap = wayland_keyboard_keymap;
        listener.enter = wayland_keyboard_enter;
        listener.leave = wayland_keyboard_leave;
        listener.key = wayland_keyboard_key;
        listener.modifiers = wayland_keyboard_modifiers;
        listener.repeat_info = wayland_keyboard_repeat_info;
        wl_keyboard_add_listener(wlvars.keyboard, &listener, 0);
    }
    else if (!(caps & WL_SEAT_CAPABILITY_KEYBOARD) && wlvars.keyboard != 0){
        if (wlvars.seat_version >= WL_KEYBOARD_RELEASE_SINCE_VERSION){
            wl_keyboard_release(wlvars.keyboard);
        }
        else{
            wl_keyboard_destroy(wlvars.keyboard);
        }
        wlvars.keyboard = 0;
        wlvars.repeat_key = 0;
        wayland_clear_buttons_and_modifiers();
    }
    if ((caps & WL_SEAT_CAPABILITY_POINTER) && wlvars.pointer == 0){
        wlvars.pointer = wl_seat_get_pointer(seat);
        static struct wl_pointer_listener listener = {};
        listener.enter = wayland_pointer_enter;
        listener.leave = wayland_pointer_leave;
        listener.motion = wayland_pointer_motion;
        listener.button = wayland_pointer_button;
        listener.axis = wayland_pointer_axis;
        listener.frame = wayland_pointer_frame;
        listener.axis_source = wayland_pointer_axis_source;
        listener.axis_stop = wayland_pointer_axis_stop;
        listener.axis_discrete = wayland_pointer_axis_discrete;
        wl_pointer_add_listener(wlvars.pointer, &listener, 0);
        if (wlvars.cursor_shape_manager != 0){
            wlvars.cursor_shape_device = wp_cursor_shape_manager_v1_get_pointer(wlvars.cursor_shape_manager, wlvars.pointer);
        }
    }
    else if (!(caps & WL_SEAT_CAPABILITY_POINTER) && wlvars.pointer != 0){
        if (wlvars.cursor_shape_device != 0){
            wp_cursor_shape_device_v1_destroy(wlvars.cursor_shape_device);
            wlvars.cursor_shape_device = 0;
        }
        if (wlvars.seat_version >= WL_POINTER_RELEASE_SINCE_VERSION){
            wl_pointer_release(wlvars.pointer);
        }
        else{
            wl_pointer_destroy(wlvars.pointer);
        }
        wlvars.pointer = 0;
        wlvars.pointer_serial = 0;
        wlvars.pointer_surface = 0;
        linuxvars.input.pers.mouse_out_of_window = 1;
        wayland_clear_buttons_and_modifiers();
    }
}

internal void
wayland_seat_name(void* /*data*/, struct wl_seat* /*seat*/, const char* /*name*/){
}

////////////////////////////////
// The window_* functions of the Wayland backend.

// Connects to the compositor and opens the window. Returns false, with nothing
// left open, when there is no compositor to connect to. Any later failure is fatal.
internal b32
wayland_window_init(int /*argc*/, char** /*argv*/, Plat_Settings* settings){
    wlvars.display = wl_display_connect(0);
    if (wlvars.display == 0){
        return false;
    }
    // Text, dates and numbers follow the locale.
    setlocale(LC_ALL, "");
    wlvars.scale = 1.0f;
    wlvars.integer_scale = 1;
    
    wlvars.registry = wl_display_get_registry(wlvars.display);
    // The first member is named global, which the base layer has as a macro.
    static struct wl_registry_listener registry_listener = { wayland_registry_global, wayland_registry_global_remove };
    wl_registry_add_listener(wlvars.registry, &registry_listener, 0);
    wl_display_roundtrip(wlvars.display);
    // The seat announces its devices, then the keyboard sends its keymap.
    wlvars.xkb_context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    if (wlvars.xkb_context == 0){
        system_fatal_error("Unable to create an xkbcommon context.");
    }
    wayland_compose_init();
    wayland_clipboard_init();
    wayland_text_input_init();
    wl_display_roundtrip(wlvars.display);
    wl_display_roundtrip(wlvars.display);
    
    if (wlvars.compositor == 0 || wlvars.wm_base == 0){
        system_fatal_error("The Wayland compositor has no wl_compositor or xdg_wm_base.");
    }
    
    static struct xdg_wm_base_listener wm_base_listener = {};
    wm_base_listener.ping = wayland_wm_base_ping;
    xdg_wm_base_add_listener(wlvars.wm_base, &wm_base_listener, 0);
    
    int w = 800;
    int h = 600;
    // -w WIDTH HEIGHT
    if (settings->set_window_size){
        if (settings->window_w >= 50 && settings->window_w <= 16384){
            w = settings->window_w;
        }
        if (settings->window_h >= 50 && settings->window_h <= 16384){
            h = settings->window_h;
        }
    }
    // The size from the command line is in the units of the compositor.
    wlvars.logical_w = w;
    wlvars.logical_h = h;
    render_target.width = w;
    render_target.height = h;
    
    if (!wayland_egl_init()){
        system_fatal_error("Unable to create an EGL context. OpenGL 3.3 core is required.");
    }
    
    wlvars.surface = wl_compositor_create_surface(wlvars.compositor);
    static struct wl_surface_listener surface_events = {};
    surface_events.enter = wayland_surface_enter;
    surface_events.leave = wayland_surface_leave;
    surface_events.preferred_buffer_scale = wayland_surface_preferred_buffer_scale;
    surface_events.preferred_buffer_transform = wayland_surface_preferred_buffer_transform;
    wl_surface_add_listener(wlvars.surface, &surface_events, 0);
    if (wlvars.fractional_manager != 0 && wlvars.viewporter != 0){
        wlvars.viewport = wp_viewporter_get_viewport(wlvars.viewporter, wlvars.surface);
        wlvars.fractional_scale = wp_fractional_scale_manager_v1_get_fractional_scale(wlvars.fractional_manager, wlvars.surface);
        static struct wp_fractional_scale_v1_listener fractional_listener = {};
        fractional_listener.preferred_scale = wayland_fractional_preferred_scale;
        wp_fractional_scale_v1_add_listener(wlvars.fractional_scale, &fractional_listener, 0);
    }
    wlvars.xdg_surface = xdg_wm_base_get_xdg_surface(wlvars.wm_base, wlvars.surface);
    static struct xdg_surface_listener surface_listener = {};
    surface_listener.configure = wayland_surface_configure;
    xdg_surface_add_listener(wlvars.xdg_surface, &surface_listener, 0);
    
    wlvars.toplevel = xdg_surface_get_toplevel(wlvars.xdg_surface);
    static struct xdg_toplevel_listener toplevel_listener = {};
    toplevel_listener.configure = wayland_toplevel_configure;
    toplevel_listener.close = wayland_toplevel_close;
    xdg_toplevel_add_listener(wlvars.toplevel, &toplevel_listener, 0);
    xdg_toplevel_set_title(wlvars.toplevel, WINDOW_NAME);
    wayland_csd_set_title(WINDOW_NAME);
    xdg_toplevel_set_app_id(wlvars.toplevel, "5ed");
    wayland_csd_init();
    wayland_set_icon();
    xdg_toplevel_set_min_size(wlvars.toplevel, 50, 50);
    if (settings->maximize_window){
        xdg_toplevel_set_maximized(wlvars.toplevel);
    }
    else if (settings->fullscreen_window){
        xdg_toplevel_set_fullscreen(wlvars.toplevel, 0);
    }
    // The first commit has no buffer. The compositor answers with a configure.
    wl_surface_commit(wlvars.surface);
    while (!wlvars.got_configure){
        if (wl_display_dispatch(wlvars.display) == -1){
            system_fatal_error("The Wayland connection closed before the window was configured.");
        }
    }
    // The scale of the window is announced about when it is configured. The fonts are
    // made for the scale at start, so it has to be known now.
    wl_display_roundtrip(wlvars.display);
    wayland_apply_geometry();
    
    if (!wayland_egl_make_current()){
        system_fatal_error("Unable to make the EGL context current.");
    }
    return true;
}

internal int
wayland_window_event_fd(void){
    return(wl_display_get_fd(wlvars.display));
}

// The loop calls this each pass, so it flushes the requests of the last step
// before the loop blocks in epoll_wait.
internal b32
wayland_window_has_pending_events(void){
    return true;
}

internal void
wayland_window_handle_events(void){
    // The epoll registration is edge-triggered: read until nothing is left.
    for (i32 pass = 0; pass < 64; pass += 1){
        while (wl_display_prepare_read(wlvars.display) != 0){
            wl_display_dispatch_pending(wlvars.display);
        }
        wl_display_flush(wlvars.display);
        
        struct pollfd pfd = {};
        pfd.fd = wl_display_get_fd(wlvars.display);
        pfd.events = POLLIN;
        int ready = poll(&pfd, 1, 0);
        if (ready > 0 && (pfd.revents & POLLIN)){
            if (wl_display_read_events(wlvars.display) == -1){
                system_fatal_error("The Wayland connection failed.");
            }
            wl_display_dispatch_pending(wlvars.display);
        }
        else{
            wl_display_cancel_read(wlvars.display);
            break;
        }
    }
    wayland_clipboard_service_read();
    wayland_clipboard_service_sends();
    wayland_do_key_repeat();
    if (wlvars.should_step){
        wlvars.should_step = false;
        linux_schedule_step();
    }
}

internal void
wayland_window_set_title(char* title){
    xdg_toplevel_set_title(wlvars.toplevel, title);
    wayland_csd_set_title(title);
}

internal void
wayland_window_swap_buffers(void){
    eglSwapBuffers(wlvars.egl_display, wlvars.egl_surface);
}

internal f32
wayland_window_get_scale(void){
    return(wlvars.scale);
}

internal b32
wayland_window_set_fullscreen(b32 full_screen){
    if (full_screen){
        xdg_toplevel_set_fullscreen(wlvars.toplevel, 0);
    }
    else{
        xdg_toplevel_unset_fullscreen(wlvars.toplevel);
    }
    return true;
}

internal b32
wayland_window_is_fullscreen(void){
    return(wlvars.fullscreen);
}
