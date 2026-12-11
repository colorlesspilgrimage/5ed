global int headless_event_fd = -1;
global char headless_title[512];
global i32 headless_title_count;
global Application_Mouse_Cursor headless_cursor;
global i32 headless_frames;
global b32 headless_closed;

internal void
window_init(int, char**, Plat_Settings *settings){
    i32 w = 800;
    i32 h = 600;
    if (settings->set_window_size){
        w = settings->window_w;
        h = settings->window_h;
    }
    render_target.width = w;
    render_target.height = h;
    headless_event_fd = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
}

internal int window_event_fd(void){ return(headless_event_fd); }
internal b32 window_has_pending_events(void){ return(false); }
internal void window_handle_events(void){}
internal b32 window_clipboard_needs_poll(void){ return(false); }
internal b32 window_has_focus(void){ return(true); }
internal void window_request_clipboard(void){}
internal void window_set_clipboard_owner(void){}

internal void
window_set_title(char *title){
    i32 n = (i32)strlen(title);
    if (n > (i32)sizeof(headless_title) - 1){
        n = (i32)sizeof(headless_title) - 1;
    }
    memcpy(headless_title, title, n);
    headless_title[n] = 0;
    headless_title_count += 1;
}

internal void window_set_chrome(Window_Chrome_Style*){}
internal void window_set_cursor(Application_Mouse_Cursor cursor){ headless_cursor = cursor; }
internal void window_show_cursor(i32){}
internal f32 window_get_scale(void){ return(1.0f); }
internal b32 window_set_fullscreen(b32 full_screen){ return(full_screen); }
internal b32 window_is_fullscreen(void){ return(false); }
internal void window_swap_buffers(void){}
internal void window_render_frame(void){ headless_frames += 1; }

u32
graphics_get_texture(Vec3_i32, Texture_Kind){
    static u32 next = 1;
    return(next++);
}

b32
graphics_fill_texture(Texture_Kind, u32, Vec3_i32, Vec3_i32, void*){
    return(true);
}
