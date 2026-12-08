// Linux platform layer: the Wayland mouse cursor.
//
// Included by linux_5ed_wayland.cpp. A compositor with the cursor-shape protocol draws
// the cursor from a name (the shape follows the desktop theme). Without it, 5ed loads the
// cursor theme itself (wayland-cursor) and attaches the image to a surface.

// The cursor names of the theme, best first, for each cursor 5ed uses.
internal const char* const*
wayland_cursor_names(Application_Mouse_Cursor cursor){
    static const char* const arrow[] = { "left_ptr", "default", 0 };
    static const char* const ibeam[] = { "xterm", "text", "ibeam", 0 };
    static const char* const leftright[] = { "sb_h_double_arrow", "ew-resize", "col-resize", "h_double_arrow", 0 };
    static const char* const updown[] = { "sb_v_double_arrow", "ns-resize", "row-resize", "v_double_arrow", 0 };
    switch (cursor){
        case APP_MOUSE_CURSOR_IBEAM: return(ibeam);
        case APP_MOUSE_CURSOR_LEFTRIGHT: return(leftright);
        case APP_MOUSE_CURSOR_UPDOWN: return(updown);
    }
    return(arrow);
}

internal u32
wayland_cursor_shape(Application_Mouse_Cursor cursor){
    switch (cursor){
        case APP_MOUSE_CURSOR_IBEAM: return(WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_TEXT);
        case APP_MOUSE_CURSOR_LEFTRIGHT: return(WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_EW_RESIZE);
        case APP_MOUSE_CURSOR_UPDOWN: return(WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NS_RESIZE);
    }
    return(WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_DEFAULT);
}

// Sets the cursor of the pointer. The compositor forgets it each time the pointer
// enters the window, so this runs again then (with the serial of the enter).
internal void
wayland_cursor_apply(void){
    if (wlvars.pointer == 0 || wlvars.pointer_serial == 0){
        return;
    }
    if (wlvars.cursor_hidden){
        wl_pointer_set_cursor(wlvars.pointer, wlvars.pointer_serial, 0, 0, 0);
        return;
    }
    if (wlvars.cursor_shape_device != 0){
        wp_cursor_shape_device_v1_set_shape(wlvars.cursor_shape_device, wlvars.pointer_serial, wayland_cursor_shape(wlvars.cursor));
        return;
    }
    if (wlvars.shm == 0 || wlvars.compositor == 0){
        return;
    }
    // The theme has to match the scale. A theme size of 24 is the usual arrow.
    i32 scale = (wlvars.integer_scale > 0)?wlvars.integer_scale:1;
    if (wlvars.cursor_theme == 0 || wlvars.cursor_theme_scale != scale){
        if (wlvars.cursor_theme != 0){
            wl_cursor_theme_destroy(wlvars.cursor_theme);
        }
        wlvars.cursor_theme = wl_cursor_theme_load(0, 24*scale, wlvars.shm);
        wlvars.cursor_theme_scale = scale;
    }
    if (wlvars.cursor_theme == 0){
        return;
    }
    struct wl_cursor* cursor = 0;
    const char* const* names = wayland_cursor_names(wlvars.cursor);
    for (; *names != 0 && cursor == 0; names += 1){
        cursor = wl_cursor_theme_get_cursor(wlvars.cursor_theme, *names);
    }
    if (cursor == 0 || cursor->image_count < 1){
        return;
    }
    struct wl_cursor_image* image = cursor->images[0];
    struct wl_buffer* buffer = wl_cursor_image_get_buffer(image);
    if (buffer == 0){
        return;
    }
    if (wlvars.cursor_surface == 0){
        wlvars.cursor_surface = wl_compositor_create_surface(wlvars.compositor);
    }
    wl_surface_set_buffer_scale(wlvars.cursor_surface, scale);
    wl_surface_attach(wlvars.cursor_surface, buffer, 0, 0);
    wl_surface_damage_buffer(wlvars.cursor_surface, 0, 0, (i32)image->width, (i32)image->height);
    wl_surface_commit(wlvars.cursor_surface);
    wl_pointer_set_cursor(wlvars.pointer, wlvars.pointer_serial, wlvars.cursor_surface, (i32)image->hotspot_x/scale, (i32)image->hotspot_y/scale);
}

internal void
wayland_window_set_cursor(Application_Mouse_Cursor cursor){
    if (cursor != wlvars.cursor){
        wlvars.cursor = cursor;
        wayland_cursor_apply();
    }
}

internal void
wayland_window_show_cursor(i32 show){
    b32 hidden = !show;
    if (hidden != wlvars.cursor_hidden){
        wlvars.cursor_hidden = hidden;
        wayland_cursor_apply();
    }
}
