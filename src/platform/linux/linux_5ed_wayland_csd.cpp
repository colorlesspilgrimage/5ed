// Linux platform layer: the window decorations of the Wayland backend.
//
// Included by linux_5ed_wayland.cpp. The window gets its title bar and borders from the
// compositor when it has the xdg-decoration protocol (KDE, wlroots, ...). GNOME has no
// server-side decorations, so 5ed draws its own: a title bar with the window title and
// the minimize, maximize and close buttons, and an invisible border to resize by.
// They are four subsurfaces around the window, drawn in software into shared memory.
// The window geometry (xdg_surface.set_window_geometry) is the window with them.
//
// FIVEED_DECORATIONS=client always draws them, =server never does (a compositor with
// no decorations of its own then shows a window with no title bar).

// A buffer lives until the compositor is done with it.
struct Wayland_Shm_Buffer{
    struct wl_buffer* buffer;
    void* memory;
    size_t size;
};

internal void
wayland_shm_buffer_release(void* data, struct wl_buffer* buffer){
    Wayland_Shm_Buffer* record = (Wayland_Shm_Buffer*)data;
    wl_buffer_destroy(buffer);
    munmap(record->memory, record->size);
    free(record);
}

// Makes a w by h ARGB buffer (alpha premultiplied) in shared memory. pixels is where to
// draw. With release the buffer is freed when the compositor is done with it; without,
// the caller keeps it.
internal struct wl_buffer*
wayland_shm_buffer_make(i32 w, i32 h, u32** pixels, b32 release){
    if (wlvars.shm == 0 || w <= 0 || h <= 0){
        return(0);
    }
    size_t stride = (size_t)w*4;
    size_t size = stride*(size_t)h;
    int fd = memfd_create("5ed-wayland", MFD_CLOEXEC);
    if (fd < 0){
        return(0);
    }
    if (ftruncate(fd, (off_t)size) != 0){
        close(fd);
        return(0);
    }
    void* memory = mmap(0, size, PROT_READ|PROT_WRITE, MAP_SHARED, fd, 0);
    if (memory == MAP_FAILED){
        close(fd);
        return(0);
    }
    struct wl_shm_pool* pool = wl_shm_create_pool(wlvars.shm, fd, (i32)size);
    struct wl_buffer* buffer = wl_shm_pool_create_buffer(pool, 0, w, h, (i32)stride, WL_SHM_FORMAT_ARGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    *pixels = (u32*)memory;
    if (release){
        Wayland_Shm_Buffer* record = (Wayland_Shm_Buffer*)calloc(1, sizeof(Wayland_Shm_Buffer));
        if (record == 0){
            wl_buffer_destroy(buffer);
            munmap(memory, size);
            return(0);
        }
        record->buffer = buffer;
        record->memory = memory;
        record->size = size;
        static struct wl_buffer_listener listener = {};
        listener.release = wayland_shm_buffer_release;
        wl_buffer_add_listener(buffer, &listener, record);
    }
    return(buffer);
}

////////////////////////////////
// Drawing

#define CSD_COLOR_BAR 0xFF2B2B2B
#define CSD_COLOR_BAR_INACTIVE 0xFF1E1E1E
#define CSD_COLOR_LINE 0xFF4A4A4A
#define CSD_COLOR_TEXT 0xFFD6D6D6
#define CSD_COLOR_TEXT_INACTIVE 0xFF808080
#define CSD_COLOR_HOVER 0xFF454545
#define CSD_COLOR_CLOSE_HOVER 0xFFC42B1C

internal void
csd_fill(u32* pixels, i32 pw, i32 ph, i32 x0, i32 y0, i32 x1, i32 y1, u32 color){
    x0 = clamp_bot(0, x0);
    y0 = clamp_bot(0, y0);
    x1 = clamp_top(x1, pw);
    y1 = clamp_top(y1, ph);
    for (i32 y = y0; y < y1; y += 1){
        for (i32 x = x0; x < x1; x += 1){
            pixels[y*pw + x] = color;
        }
    }
}

// A line of the thickness of one logical pixel at the buffer scale. Not smoothed.
internal void
csd_line(u32* pixels, i32 pw, i32 ph, i32 x0, i32 y0, i32 x1, i32 y1, i32 thick, u32 color){
    i32 steps = (x1 > x0)?(x1 - x0):(x0 - x1);
    i32 steps_y = (y1 > y0)?(y1 - y0):(y0 - y1);
    steps = (steps_y > steps)?steps_y:steps;
    if (steps == 0){
        steps = 1;
    }
    for (i32 i = 0; i <= steps; i += 1){
        i32 x = x0 + (x1 - x0)*i/steps;
        i32 y = y0 + (y1 - y0)*i/steps;
        csd_fill(pixels, pw, ph, x - thick/2, y - thick/2, x - thick/2 + thick, y - thick/2 + thick, color);
    }
}

internal void
csd_blend(u32* pixels, i32 pw, i32 ph, i32 x, i32 y, u8 alpha, u32 color){
    if (x < 0 || y < 0 || x >= pw || y >= ph || alpha == 0){
        return;
    }
    u32 dst = pixels[y*pw + x];
    u32 out = 0xFF000000;
    for (i32 shift = 0; shift <= 16; shift += 8){
        u32 c = (color >> shift) & 0xFF;
        u32 d = (dst >> shift) & 0xFF;
        out |= ((c*alpha + d*(255 - alpha))/255) << shift;
    }
    pixels[y*pw + x] = out;
}

// The face of the title: the font of the editor, made at the size of the screen.
internal b32
csd_font_ready(void){
    if (wlvars.csd.face != 0){
        return(true);
    }
    if (wlvars.csd.font_failed){
        return(false);
    }
    wlvars.csd.font_failed = true;
    Scratch_Block scratch(&linuxvars.tctx);
    String_Const_u8 binary = system_get_path(scratch, SystemPath_Binary);
    String_Const_u8 path = push_u8_stringf(scratch, "%.*sfonts/liberation-mono.ttf", string_expand(binary));
    if (FT_Init_FreeType(&wlvars.csd.ft) != 0){
        return(false);
    }
    if (FT_New_Face(wlvars.csd.ft, (char*)path.str, 0, &wlvars.csd.face) != 0){
        wlvars.csd.face = 0;
        return(false);
    }
    wlvars.csd.font_failed = false;
    return(true);
}

// The next code point of a UTF-8 string, and its length in bytes.
internal u32
csd_next_codepoint(const char* text, i32* length){
    const u8* p = (const u8*)text;
    if (p[0] < 0x80){
        *length = 1;
        return(p[0]);
    }
    i32 extra = ((p[0] & 0xE0) == 0xC0)?1:(((p[0] & 0xF0) == 0xE0)?2:(((p[0] & 0xF8) == 0xF0)?3:0));
    if (extra == 0){
        *length = 1;
        return(0xFFFD);
    }
    u32 code = p[0] & (0x3F >> extra);
    for (i32 i = 1; i <= extra; i += 1){
        if ((p[i] & 0xC0) != 0x80){
            *length = i;
            return(0xFFFD);
        }
        code = (code << 6) | (p[i] & 0x3F);
    }
    *length = extra + 1;
    return(code);
}

// Draws the title with its left edge at x. Stops at max_x.
internal void
csd_draw_title(u32* pixels, i32 pw, i32 ph, i32 scale, i32 x, i32 max_x, u32 color){
    if (wlvars.csd.title[0] == 0 || !csd_font_ready()){
        return;
    }
    FT_Face face = wlvars.csd.face;
    FT_Set_Pixel_Sizes(face, 0, (FT_UInt)(14*scale));
    i32 baseline = ph/2 + (i32)(face->size->metrics.ascender/64 + face->size->metrics.descender/64)/2;
    const char* text = wlvars.csd.title;
    while (*text != 0){
        i32 length = 1;
        u32 code = csd_next_codepoint(text, &length);
        text += length;
        if (FT_Load_Char(face, code, FT_LOAD_RENDER) != 0){
            continue;
        }
        FT_GlyphSlot glyph = face->glyph;
        i32 advance = (i32)(glyph->advance.x/64);
        if (x + advance > max_x){
            break;
        }
        for (u32 row = 0; row < glyph->bitmap.rows; row += 1){
            for (u32 col = 0; col < glyph->bitmap.width; col += 1){
                u8 alpha = glyph->bitmap.buffer[row*(u32)glyph->bitmap.pitch + col];
                csd_blend(pixels, pw, ph, x + glyph->bitmap_left + (i32)col, baseline - glyph->bitmap_top + (i32)row, alpha, color);
            }
        }
        x += advance;
    }
}

// The insets of the decorations around the window, in logical pixels. There are none
// in fullscreen, and no border where the window is maximized or tiled.
internal void
csd_insets(i32* left, i32* top, i32* right, i32* bottom){
    *left = 0;
    *top = 0;
    *right = 0;
    *bottom = 0;
    if (wlvars.csd.active && !wlvars.fullscreen){
        *top = CSD_TITLE;
        if (!wlvars.csd.maximized && !wlvars.csd.tiled){
            *left = CSD_BORDER;
            *right = CSD_BORDER;
            *bottom = CSD_BORDER;
        }
    }
}

// The button at x (logical, in the title bar of width w), or CsdHit_Title.
internal Csd_Hit
csd_button_at(i32 x, i32 w){
    i32 right = w - (wlvars.csd.maximized?0:CSD_BORDER);
    i32 first = right - 3*CSD_BUTTON_W;
    if (x >= first && x < right){
        i32 index = (x - first)/CSD_BUTTON_W;
        return((index == 0)?CsdHit_Minimize:((index == 1)?CsdHit_Maximize:CsdHit_Close));
    }
    return(CsdHit_Title);
}

internal void
csd_draw_buttons(u32* pixels, i32 pw, i32 ph, i32 scale, i32 w){
    i32 right = w - (wlvars.csd.maximized?0:CSD_BORDER);
    i32 first = right - 3*CSD_BUTTON_W;
    u32 color = wlvars.csd.activated?CSD_COLOR_TEXT:CSD_COLOR_TEXT_INACTIVE;
    for (i32 i = 0; i < 3; i += 1){
        Csd_Hit kind = CsdHit_Minimize + i;
        i32 x0 = (first + i*CSD_BUTTON_W)*scale;
        i32 x1 = x0 + CSD_BUTTON_W*scale;
        if (wlvars.csd.hover == kind){
            csd_fill(pixels, pw, ph, x0, 0, x1, ph, (kind == CsdHit_Close)?CSD_COLOR_CLOSE_HOVER:CSD_COLOR_HOVER);
        }
        i32 cx = (x0 + x1)/2;
        i32 cy = ph/2;
        i32 half = 5*scale;
        switch (kind){
            case CsdHit_Minimize:{
                csd_fill(pixels, pw, ph, cx - half, cy + half - scale, cx + half, cy + half, color);
            }break;
            case CsdHit_Maximize:{
                if (wlvars.csd.maximized){
                    // The restore symbol: a square in front of the corner of another.
                    i32 d = 2*scale;
                    csd_fill(pixels, pw, ph, cx - half + d, cy - half, cx + half, cy - half + scale, color);
                    csd_fill(pixels, pw, ph, cx + half - scale, cy - half, cx + half, cy + half - d, color);
                    csd_fill(pixels, pw, ph, cx - half, cy - half + d, cx + half - d, cy - half + d + scale, color);
                    csd_fill(pixels, pw, ph, cx - half, cy + half - scale, cx + half - d, cy + half, color);
                    csd_fill(pixels, pw, ph, cx - half, cy - half + d, cx - half + scale, cy + half, color);
                    csd_fill(pixels, pw, ph, cx + half - d - scale, cy - half + d, cx + half - d, cy + half, color);
                }
                else{
                    csd_fill(pixels, pw, ph, cx - half, cy - half, cx + half, cy - half + scale, color);
                    csd_fill(pixels, pw, ph, cx - half, cy + half - scale, cx + half, cy + half, color);
                    csd_fill(pixels, pw, ph, cx - half, cy - half, cx - half + scale, cy + half, color);
                    csd_fill(pixels, pw, ph, cx + half - scale, cy - half, cx + half, cy + half, color);
                }
            }break;
            case CsdHit_Close:{
                u32 close_color = (wlvars.csd.hover == CsdHit_Close)?0xFFFFFFFF:color;
                csd_line(pixels, pw, ph, cx - half, cy - half, cx + half, cy + half, scale, close_color);
                csd_line(pixels, pw, ph, cx - half, cy + half, cx + half, cy - half, scale, close_color);
            }break;
        }
    }
}

// Draws one of the four parts. w and h are its logical size.
internal void
csd_draw_part(i32 part, u32* pixels, i32 w, i32 h, i32 scale){
    i32 pw = w*scale;
    i32 ph = h*scale;
    // The borders are invisible apart from a line at the outer edge.
    csd_fill(pixels, pw, ph, 0, 0, pw, ph, 0x00000000);
    u32 bar = wlvars.csd.activated?CSD_COLOR_BAR:CSD_COLOR_BAR_INACTIVE;
    b32 bordered = !(wlvars.csd.maximized || wlvars.csd.tiled);
    switch (part){
        case CsdPart_Top:{
            csd_fill(pixels, pw, ph, 0, 0, pw, ph, bar);
            if (bordered){
                csd_fill(pixels, pw, ph, 0, 0, pw, scale, CSD_COLOR_LINE);
                csd_fill(pixels, pw, ph, 0, 0, scale, ph, CSD_COLOR_LINE);
                csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, CSD_COLOR_LINE);
            }
            csd_fill(pixels, pw, ph, 0, ph - scale, pw, ph, CSD_COLOR_LINE);
            i32 buttons_x = w - (bordered?CSD_BORDER:0) - 3*CSD_BUTTON_W;
            csd_draw_title(pixels, pw, ph, scale, (CSD_BORDER + 8)*scale, (buttons_x - 8)*scale,
                           wlvars.csd.activated?CSD_COLOR_TEXT:CSD_COLOR_TEXT_INACTIVE);
            csd_draw_buttons(pixels, pw, ph, scale, w);
        }break;
        case CsdPart_Left:{
            csd_fill(pixels, pw, ph, 0, 0, scale, ph, CSD_COLOR_LINE);
        }break;
        case CsdPart_Right:{
            csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, CSD_COLOR_LINE);
        }break;
        case CsdPart_Bottom:{
            csd_fill(pixels, pw, ph, 0, ph - scale, pw, ph, CSD_COLOR_LINE);
            csd_fill(pixels, pw, ph, 0, 0, scale, ph, CSD_COLOR_LINE);
            csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, CSD_COLOR_LINE);
        }break;
    }
}

////////////////////////////////
// The parts

internal i32
csd_buffer_scale(void){
    i32 scale = (i32)(wlvars.scale + 0.999f);
    return((scale < 1)?1:scale);
}

internal void
csd_part_hide(Wayland_Csd_Part* part){
    if (part->surface != 0){
        wl_surface_attach(part->surface, 0, 0, 0);
        wl_surface_commit(part->surface);
    }
    part->w = 0;
    part->h = 0;
}

internal void
csd_part_show(i32 index, i32 x, i32 y, i32 w, i32 h){
    Wayland_Csd_Part* part = &wlvars.csd.parts[index];
    if (w <= 0 || h <= 0){
        csd_part_hide(part);
        return;
    }
    if (part->surface == 0){
        part->surface = wl_compositor_create_surface(wlvars.compositor);
        part->subsurface = wl_subcompositor_get_subsurface(wlvars.subcompositor, part->surface, wlvars.surface);
        // Updates of the bar (a hovered button) show at once, not with the next frame.
        wl_subsurface_set_desync(part->subsurface);
    }
    i32 scale = csd_buffer_scale();
    u32* pixels = 0;
    struct wl_buffer* buffer = wayland_shm_buffer_make(w*scale, h*scale, &pixels, true);
    if (buffer == 0){
        return;
    }
    csd_draw_part(index, pixels, w, h, scale);
    part->x = x;
    part->y = y;
    part->w = w;
    part->h = h;
    wl_subsurface_set_position(part->subsurface, x, y);
    wl_surface_set_buffer_scale(part->surface, scale);
    wl_surface_attach(part->surface, buffer, 0, 0);
    wl_surface_damage_buffer(part->surface, 0, 0, w*scale, h*scale);
    wl_surface_commit(part->surface);
}

// Draws all the parts again (the size, the title, the focus, a hovered button). When the
// decorations are off the parts are hidden.
internal void
wayland_csd_update(void){
    if (wlvars.subcompositor == 0 || wlvars.shm == 0 || wlvars.compositor == 0){
        return;
    }
    i32 left, top, right, bottom;
    csd_insets(&left, &top, &right, &bottom);
    i32 lw = wlvars.logical_w;
    i32 lh = wlvars.logical_h;
    if (!wlvars.csd.active || wlvars.fullscreen){
        for (i32 i = 0; i < CsdPart_Count; i += 1){
            csd_part_hide(&wlvars.csd.parts[i]);
        }
        return;
    }
    csd_part_show(CsdPart_Top, -left, -top, lw + left + right, top);
    csd_part_show(CsdPart_Left, -left, 0, left, lh);
    csd_part_show(CsdPart_Right, lw, 0, right, lh);
    csd_part_show(CsdPart_Bottom, -left, lh, lw + left + right, bottom);
}

// Tells the compositor which rectangle is the window: the content with the decorations.
internal void
wayland_csd_set_geometry(void){
    i32 left, top, right, bottom;
    csd_insets(&left, &top, &right, &bottom);
    xdg_surface_set_window_geometry(wlvars.xdg_surface, -left, -top, wlvars.logical_w + left + right, wlvars.logical_h + top + bottom);
}

internal i32
wayland_csd_part_of(struct wl_surface* surface){
    if (surface == 0){
        return(-1);
    }
    for (i32 i = 0; i < CsdPart_Count; i += 1){
        if (wlvars.csd.parts[i].surface == surface){
            return(i);
        }
    }
    return(-1);
}

////////////////////////////////
// Pointer

// What is at (x, y) logical pixels in a part.
internal Csd_Hit
csd_hit(i32 part, i32 x, i32 y){
    Wayland_Csd_Part* p = &wlvars.csd.parts[part];
    b32 resizable = !(wlvars.csd.maximized || wlvars.csd.tiled || wlvars.fullscreen);
    i32 corner = 2*CSD_BORDER;
    switch (part){
        case CsdPart_Top:{
            if (resizable){
                if (y < CSD_BORDER){
                    return((x < corner)?CsdHit_TopLeft:((x >= p->w - corner)?CsdHit_TopRight:CsdHit_Top));
                }
                if (x < CSD_BORDER){
                    return(CsdHit_Left);
                }
                if (x >= p->w - CSD_BORDER){
                    return(CsdHit_Right);
                }
            }
            return(csd_button_at(x, p->w));
        }
        case CsdPart_Left:{
            return(CsdHit_Left);
        }
        case CsdPart_Right:{
            return(CsdHit_Right);
        }
        case CsdPart_Bottom:{
            return((x < corner)?CsdHit_BottomLeft:((x >= p->w - corner)?CsdHit_BottomRight:CsdHit_Bottom));
        }
    }
    return(CsdHit_None);
}

internal u32
csd_resize_edge(Csd_Hit hit){
    switch (hit){
        case CsdHit_Top: return(XDG_TOPLEVEL_RESIZE_EDGE_TOP);
        case CsdHit_Bottom: return(XDG_TOPLEVEL_RESIZE_EDGE_BOTTOM);
        case CsdHit_Left: return(XDG_TOPLEVEL_RESIZE_EDGE_LEFT);
        case CsdHit_Right: return(XDG_TOPLEVEL_RESIZE_EDGE_RIGHT);
        case CsdHit_TopLeft: return(XDG_TOPLEVEL_RESIZE_EDGE_TOP_LEFT);
        case CsdHit_TopRight: return(XDG_TOPLEVEL_RESIZE_EDGE_TOP_RIGHT);
        case CsdHit_BottomLeft: return(XDG_TOPLEVEL_RESIZE_EDGE_BOTTOM_LEFT);
        case CsdHit_BottomRight: return(XDG_TOPLEVEL_RESIZE_EDGE_BOTTOM_RIGHT);
    }
    return(XDG_TOPLEVEL_RESIZE_EDGE_NONE);
}

// The pointer is at (x, y) in a part (compositor units).
internal void
wayland_csd_pointer_at(i32 part, wl_fixed_t fx, wl_fixed_t fy){
    wlvars.csd.pointer_part = part;
    wlvars.csd.pointer_x = wl_fixed_to_int(fx);
    wlvars.csd.pointer_y = wl_fixed_to_int(fy);
    Csd_Hit hit = csd_hit(part, wlvars.csd.pointer_x, wlvars.csd.pointer_y);
    if (hit != wlvars.csd.hover){
        b32 buttons_changed = (hit >= CsdHit_Minimize && hit <= CsdHit_Close) || (wlvars.csd.hover >= CsdHit_Minimize && wlvars.csd.hover <= CsdHit_Close);
        wlvars.csd.hover = hit;
        wayland_cursor_apply();
        if (buttons_changed){
            wayland_csd_update();
        }
    }
}

internal void
wayland_csd_pointer_leave(void){
    if (wlvars.csd.hover != CsdHit_None){
        b32 buttons_changed = (wlvars.csd.hover >= CsdHit_Minimize && wlvars.csd.hover <= CsdHit_Close);
        wlvars.csd.hover = CsdHit_None;
        wlvars.csd.pointer_part = -1;
        if (buttons_changed){
            wayland_csd_update();
        }
    }
    wlvars.csd.pointer_part = -1;
}

internal void
wayland_csd_toggle_maximized(void){
    if (wlvars.csd.maximized){
        xdg_toplevel_unset_maximized(wlvars.toplevel);
    }
    else{
        xdg_toplevel_set_maximized(wlvars.toplevel);
    }
}

// A button of the mouse on a decoration. A press on the bar moves the window, on a
// border resizes it, and a click on a button does what the button says on release.
internal void
wayland_csd_pointer_button(u32 serial, u32 time, u32 button, u32 state){
    if (wlvars.csd.pointer_part < 0){
        return;
    }
    Csd_Hit hit = csd_hit(wlvars.csd.pointer_part, wlvars.csd.pointer_x, wlvars.csd.pointer_y);
    Wayland_Csd_Part* part = &wlvars.csd.parts[wlvars.csd.pointer_part];
    b32 pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED);
    if (button == WAYLAND_BTN_RIGHT && pressed && hit == CsdHit_Title){
        xdg_toplevel_show_window_menu(wlvars.toplevel, wlvars.seat, serial, part->x + wlvars.csd.pointer_x, part->y + wlvars.csd.pointer_y);
        return;
    }
    if (button != WAYLAND_BTN_LEFT){
        return;
    }
    if (pressed){
        wlvars.csd.pressed = hit;
        if (hit == CsdHit_Title){
            // A second click on the bar soon after the first maximizes or restores.
            if (wlvars.csd.last_click_hit == CsdHit_Title && time - wlvars.csd.last_click_time < 400){
                wlvars.csd.last_click_hit = CsdHit_None;
                wayland_csd_toggle_maximized();
            }
            else{
                wlvars.csd.last_click_hit = CsdHit_Title;
                wlvars.csd.last_click_time = time;
                xdg_toplevel_move(wlvars.toplevel, wlvars.seat, serial);
            }
        }
        else if (hit >= CsdHit_Top){
            xdg_toplevel_resize(wlvars.toplevel, wlvars.seat, serial, csd_resize_edge(hit));
        }
    }
    else{
        if (hit == wlvars.csd.pressed){
            switch (hit){
                case CsdHit_Minimize:{
                    xdg_toplevel_set_minimized(wlvars.toplevel);
                }break;
                case CsdHit_Maximize:{
                    wayland_csd_toggle_maximized();
                }break;
                case CsdHit_Close:{
                    linuxvars.input.trans.trying_to_kill = true;
                    wlvars.should_step = true;
                }break;
            }
        }
        wlvars.csd.pressed = CsdHit_None;
    }
}

////////////////////////////////
// The decoration protocol

internal void
wayland_decoration_configure(void* /*data*/, struct zxdg_toplevel_decoration_v1* /*decoration*/, u32 mode){
    wlvars.csd.wanted = (mode == ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE);
}

// Asks the compositor to decorate the window. A compositor with no such protocol leaves
// the decorations to the window. FIVEED_DECORATIONS overrides what the compositor says.
internal void wayland_csd_apply_choice(void);

internal void
wayland_csd_init(void){
    wlvars.csd.wanted = true;
    if (wlvars.decoration_manager != 0){
        wlvars.toplevel_decoration = zxdg_decoration_manager_v1_get_toplevel_decoration(wlvars.decoration_manager, wlvars.toplevel);
        static struct zxdg_toplevel_decoration_v1_listener listener = {};
        listener.configure = wayland_decoration_configure;
        zxdg_toplevel_decoration_v1_add_listener(wlvars.toplevel_decoration, &listener, 0);
        zxdg_toplevel_decoration_v1_set_mode(wlvars.toplevel_decoration, ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
        // Until it answers the window is not drawn with its own.
        wlvars.csd.wanted = false;
    }
    const char* choice = getenv("FIVEED_DECORATIONS");
    if (choice != 0 && strcmp(choice, "client") == 0){
        wlvars.csd.forced = 1;
    }
    else if (choice != 0 && strcmp(choice, "server") == 0){
        wlvars.csd.forced = 2;
    }
    wayland_csd_apply_choice();
}

// The decorations are drawn by the window when the compositor wants that, when it has
// no say, or when the user forced it.
internal void
wayland_csd_apply_choice(void){
    b32 active = wlvars.csd.wanted;
    if (wlvars.csd.forced == 1){
        active = true;
    }
    else if (wlvars.csd.forced == 2){
        active = false;
    }
    wlvars.csd.active = active;
}

internal void
wayland_csd_set_title(const char* title){
    snprintf(wlvars.csd.title, sizeof(wlvars.csd.title), "%s", title);
    if (wlvars.csd.active){
        wayland_csd_update();
    }
}

////////////////////////////////
// The window icon

// With the xdg-toplevel-icon protocol the compositor shows the icon of the window in
// its bar and task switcher. Without it the icon comes from the desktop entry
// (the app id is 5ed). The pixels are the same as the X11 icon.
#if FIVEED_WAYLAND_ICON
internal void
wayland_set_icon(void){
    if (wlvars.icon_manager == 0){
        return;
    }
    i32 w = (i32)linux_icon[0];
    i32 h = (i32)linux_icon[1];
    u32* pixels = 0;
    struct wl_buffer* buffer = wayland_shm_buffer_make(w, h, &pixels, false);
    if (buffer == 0){
        return;
    }
    // The array is not premultiplied, the buffer is.
    for (i32 i = 0; i < w*h; i += 1){
        u32 argb = (u32)linux_icon[2 + i];
        u32 a = argb >> 24;
        u32 r = ((argb >> 16) & 0xFF)*a/255;
        u32 g = ((argb >> 8) & 0xFF)*a/255;
        u32 b = (argb & 0xFF)*a/255;
        pixels[i] = (a << 24) | (r << 16) | (g << 8) | b;
    }
    struct xdg_toplevel_icon_v1* icon = xdg_toplevel_icon_manager_v1_create_icon(wlvars.icon_manager);
    xdg_toplevel_icon_v1_add_buffer(icon, buffer, 1);
    xdg_toplevel_icon_manager_v1_set_icon(wlvars.icon_manager, wlvars.toplevel, icon);
    xdg_toplevel_icon_v1_destroy(icon);
}
#else
internal void
wayland_set_icon(void){
}
#endif
