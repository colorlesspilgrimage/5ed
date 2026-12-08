// Linux platform layer: the Wayland and EGL window backend.
//
// This file is included by linux_5ed.cpp when the build option FIVEED_WAYLAND is
// on. It defines the wayland_window_* functions that the window_* functions in
// linux_5ed.cpp call when the backend is Wayland (see WAYLAND_PLAN.md).

#include "platform/linux/linux_5ed_xkb.cpp"

struct Wayland_Vars {
    struct wl_display* display;
    struct wl_registry* registry;
    struct wl_compositor* compositor;
    struct xdg_wm_base* wm_base;
    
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
    b32 got_configure;
    
    b32 fullscreen;
    b32 should_step;
    
    // Input.
    struct wl_seat* seat;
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
};

global Wayland_Vars wlvars;

internal void wayland_seat_capabilities(void* data, struct wl_seat* seat, u32 caps);
internal void wayland_seat_name(void* data, struct wl_seat* seat, const char* name);

////////////////////////////////
// Listeners

internal void
wayland_registry_global(void* /*data*/, struct wl_registry* registry, u32 name, const char* interface, u32 version){
    if (strcmp(interface, "wl_compositor") == 0){
        u32 v = (version < 4)?version:4;
        wlvars.compositor = (struct wl_compositor*)wl_registry_bind(registry, name, &wl_compositor_interface, v);
    }
    else if (strcmp(interface, "wl_seat") == 0){
        u32 v = (version < 5)?version:5;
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
    u32* state = (u32*)states->data;
    u32* state_end = (u32*)((u8*)states->data + states->size);
    for (; state < state_end; state += 1){
        if (*state == XDG_TOPLEVEL_STATE_FULLSCREEN){
            wlvars.pending_fullscreen = true;
        }
        else if (*state == XDG_TOPLEVEL_STATE_MAXIMIZED){
            wlvars.pending_maximized = true;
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
    
    i32 w = (wlvars.pending_w > 0)?wlvars.pending_w:render_target.width;
    i32 h = (wlvars.pending_h > 0)?wlvars.pending_h:render_target.height;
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
    
    static const EGLint context_attrs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 3,
        EGL_CONTEXT_OPENGL_PROFILE_MASK, EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
        EGL_NONE
    };
    wlvars.egl_context = eglCreateContext(wlvars.egl_display, wlvars.egl_config, EGL_NO_CONTEXT, context_attrs);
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
    // Alt do not change it, as in the X11 backend.
    xkb_keysym_t sym = xkb_state_key_get_one_sym(wlvars.xkb_state, key);
    u8 buf[16] = {};
    i32 len = xkb_keysym_to_utf8(sym, (char*)buf, sizeof(buf));
    len = (len > 0)?(len - 1):0;
    
    if (sym == XKB_KEY_ISO_Left_Tab){
        add_modifier(mods, KeyCode_Shift);
    }
    
    Key_Code code = wayland_key_code(key);
    b32 is_dead = (sym >= XKB_KEY_dead_grave && sym <= XKB_KEY_dead_greek && len == 0);
    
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
wayland_keyboard_enter(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 /*serial*/, struct wl_surface* /*surface*/, struct wl_array* /*keys*/){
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
wayland_keyboard_key(void* /*data*/, struct wl_keyboard* /*keyboard*/, u32 /*serial*/, u32 /*time*/, u32 evdev_key, u32 state){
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
// Pointer

internal void
wayland_pointer_enter(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*serial*/, struct wl_surface* /*surface*/, wl_fixed_t x, wl_fixed_t y){
    linuxvars.input.pers.mouse_out_of_window = 0;
    linuxvars.input.pers.mouse = { clamp(0, wl_fixed_to_int(x), render_target.width - 1), clamp(0, wl_fixed_to_int(y), render_target.height - 1) };
    wlvars.should_step = true;
}

internal void
wayland_pointer_leave(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*serial*/, struct wl_surface* /*surface*/){
    linuxvars.input.pers.mouse_out_of_window = 1;
    wlvars.should_step = true;
}

internal void
wayland_pointer_motion(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*time*/, wl_fixed_t x, wl_fixed_t y){
    linuxvars.input.pers.mouse = { clamp(0, wl_fixed_to_int(x), render_target.width - 1), clamp(0, wl_fixed_to_int(y), render_target.height - 1) };
    wlvars.should_step = true;
}

#define WAYLAND_BTN_LEFT 0x110
#define WAYLAND_BTN_RIGHT 0x111
#define WAYLAND_BTN_MIDDLE 0x112

internal void
wayland_pointer_button(void* /*data*/, struct wl_pointer* /*pointer*/, u32 /*serial*/, u32 /*time*/, u32 button, u32 state){
    wlvars.should_step = true;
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
    render_target.width = w;
    render_target.height = h;
    
    if (!wayland_egl_init()){
        system_fatal_error("Unable to create an EGL context. OpenGL 3.3 core is required.");
    }
    
    wlvars.surface = wl_compositor_create_surface(wlvars.compositor);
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
    xdg_toplevel_set_app_id(wlvars.toplevel, "5ed");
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
    wayland_do_key_repeat();
    if (wlvars.should_step){
        wlvars.should_step = false;
        linux_schedule_step();
    }
}

// The compositor announces clipboard changes. Nothing is polled.
internal b32
wayland_window_clipboard_needs_poll(void){
    return false;
}

internal void
wayland_window_request_clipboard(void){
}

internal void
wayland_window_set_clipboard_owner(void){
}

internal void
wayland_window_set_title(char* title){
    xdg_toplevel_set_title(wlvars.toplevel, title);
}

internal void
wayland_window_set_cursor(Application_Mouse_Cursor /*cursor*/){
}

internal void
wayland_window_show_cursor(i32 /*show*/){
}

internal void
wayland_window_swap_buffers(void){
    eglSwapBuffers(wlvars.egl_display, wlvars.egl_surface);
}

internal f32
wayland_window_get_scale(void){
    return(1.0f);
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
