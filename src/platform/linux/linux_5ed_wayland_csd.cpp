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

internal u32
csd_mix(u32 color, u32 ground, f32 amount){
    u32 out = 0xFF000000;
    for (i32 shift = 0; shift <= 16; shift += 8){
        f32 c = (f32)((color >> shift) & 0xFF);
        f32 g = (f32)((ground >> shift) & 0xFF);
        out |= ((u32)(g + (c - g)*amount + 0.5f) & 0xFF) << shift;
    }
    return(out);
}

// A colour of the style over the ground, with its alpha as the amount.
internal u32
csd_over_ground(u32 color){
    return(csd_mix(color, wlvars.csd.style.ground, (f32)(color >> 24)/255.f));
}

// Coverage of a pixel by a rounded rectangle, from its signed distance: 1 inside, 0 outside, smooth over one pixel.
internal f32
csd_round_rect_cover(f32 px, f32 py, f32 x0, f32 y0, f32 x1, f32 y1, f32 r){
    f32 cx = (x0 + x1)*0.5f;
    f32 cy = (y0 + y1)*0.5f;
    f32 qx = fabsf(px - cx) - ((x1 - x0)*0.5f - r);
    f32 qy = fabsf(py - cy) - ((y1 - y0)*0.5f - r);
    f32 ox = (qx > 0.f)?qx:0.f;
    f32 oy = (qy > 0.f)?qy:0.f;
    f32 inside = (qx > qy)?qx:qy;
    inside = (inside < 0.f)?inside:0.f;
    f32 d = sqrtf(ox*ox + oy*oy) + inside - r;
    f32 cover = 0.5f - d;
    return((cover < 0.f)?0.f:((cover > 1.f)?1.f:cover));
}

// A framed square in the command deck's style: an outline of `thick` pixels at radius `r`, or filled.
internal void
csd_round_rect(u32* pixels, i32 pw, i32 ph, i32 x0, i32 y0, i32 x1, i32 y1, i32 r, i32 thick, b32 filled, u32 color){
    for (i32 y = y0; y < y1; y += 1){
        for (i32 x = x0; x < x1; x += 1){
            f32 px = (f32)x + 0.5f;
            f32 py = (f32)y + 0.5f;
            f32 cover = csd_round_rect_cover(px, py, (f32)x0, (f32)y0, (f32)x1, (f32)y1, (f32)r);
            if (!filled){
                f32 r_in = (f32)((r > thick)?(r - thick):0);
                cover -= csd_round_rect_cover(px, py, (f32)(x0 + thick), (f32)(y0 + thick), (f32)(x1 - thick),
                                              (f32)(y1 - thick), r_in);
            }
            if (cover > 0.f){
                csd_blend(pixels, pw, ph, x, y, (u8)(cover*255.f + 0.5f), color);
            }
        }
    }
}

// The command deck's buttons: 24 by 20 framed squares, 2px at radius 4, centred in the button cells. A hovered
// button is filled and its glyph drawn in the ground colour.
internal void
csd_draw_framed_buttons(u32* pixels, i32 pw, i32 ph, i32 scale, i32 w, u32 ink){
    Window_Chrome_Style* style = &wlvars.csd.style;
    i32 right = w - (wlvars.csd.maximized?0:CSD_BORDER);
    i32 first = right - 3*CSD_BUTTON_W;
    i32 bw = 24*scale;
    i32 bh = 20*scale;
    i32 line = 2*scale;
    i32 cy = (ph - line)/2;
    for (i32 i = 0; i < 3; i += 1){
        Csd_Hit kind = CsdHit_Minimize + i;
        u32 color = (kind == CsdHit_Close)?csd_over_ground(style->close):ink;
        if (!wlvars.csd.activated){
            color = csd_mix(color, style->ground, 0.5f);
        }
        i32 cx = (first + i*CSD_BUTTON_W)*scale + (CSD_BUTTON_W*scale)/2;
        i32 x0 = cx - bw/2;
        i32 y0 = cy - bh/2;
        b32 hover = (wlvars.csd.hover == kind);
        csd_round_rect(pixels, pw, ph, x0, y0, x0 + bw, y0 + bh, 4*scale, line, hover, color);
        u32 glyph = hover?(style->ground | 0xFF000000):color;
        i32 half = 4*scale;
        switch (kind){
            case CsdHit_Minimize:{
                csd_fill(pixels, pw, ph, cx - half, cy + half - line, cx + half, cy + half, glyph);
            }break;
            case CsdHit_Maximize:{
                csd_fill(pixels, pw, ph, cx - half, cy - half, cx + half, cy - half + line, glyph);
                csd_fill(pixels, pw, ph, cx - half, cy + half - scale, cx + half, cy + half, glyph);
                csd_fill(pixels, pw, ph, cx - half, cy - half, cx - half + scale, cy + half, glyph);
                csd_fill(pixels, pw, ph, cx + half - scale, cy - half, cx + half, cy + half, glyph);
            }break;
            case CsdHit_Close:{
                csd_line(pixels, pw, ph, cx - half, cy - half, cx + half, cy + half, line, glyph);
                csd_line(pixels, pw, ph, cx - half, cy + half, cx + half, cy - half, line, glyph);
            }break;
        }
    }
}

// The title bar in the command deck's style: the ground colour, hairline edges, a 2px rule along the bottom, the
// title in the ink colour and framed buttons.
internal void
csd_draw_part_framed(i32 part, u32* pixels, i32 w, i32 h, i32 scale){
    Window_Chrome_Style* style = &wlvars.csd.style;
    i32 pw = w*scale;
    i32 ph = h*scale;
    u32 ground = style->ground | 0xFF000000;
    u32 ink = csd_over_ground(style->ink | 0xFF000000);
    if (!wlvars.csd.activated){
        ink = csd_mix(ink, ground, 0.5f);
    }
    u32 hair = csd_mix(ink, ground, 0.3f);
    u32 rule = csd_over_ground(style->rule);
    b32 bordered = !(wlvars.csd.maximized || wlvars.csd.tiled);
    csd_fill(pixels, pw, ph, 0, 0, pw, ph, 0x00000000);
    switch (part){
        case CsdPart_Top:{
            csd_fill(pixels, pw, ph, 0, 0, pw, ph, ground);
            if (bordered){
                csd_fill(pixels, pw, ph, 0, 0, pw, scale, hair);
                csd_fill(pixels, pw, ph, 0, 0, scale, ph, hair);
                csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, hair);
            }
            csd_fill(pixels, pw, ph, 0, ph - 2*scale, pw, ph, rule);
            i32 buttons_x = w - (bordered?CSD_BORDER:0) - 3*CSD_BUTTON_W;
            csd_draw_title(pixels, pw, ph - 2*scale, scale, (CSD_BORDER + 8)*scale, (buttons_x - 8)*scale, ink);
            csd_draw_framed_buttons(pixels, pw, ph, scale, w, ink);
        }break;
        case CsdPart_Left:{
            csd_fill(pixels, pw, ph, 0, 0, scale, ph, hair);
        }break;
        case CsdPart_Right:{
            csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, hair);
        }break;
        case CsdPart_Bottom:{
            csd_fill(pixels, pw, ph, 0, ph - scale, pw, ph, hair);
            csd_fill(pixels, pw, ph, 0, 0, scale, ph, hair);
            csd_fill(pixels, pw, ph, pw - scale, 0, pw, ph, hair);
        }break;
    }
}

internal void
csd_draw_part(i32 part, u32* pixels, i32 w, i32 h, i32 scale){
    if (wlvars.csd.style.framed){
        csd_draw_part_framed(part, pixels, w, h, scale);
        return;
    }
    i32 pw = w*scale;
    i32 ph = h*scale;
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

internal void
wayland_decoration_configure(void* , struct zxdg_toplevel_decoration_v1* , u32 mode){
    wlvars.csd.wanted = (mode == ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE);
}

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

internal void
wayland_csd_set_style(Window_Chrome_Style* style){
    if (block_match_struct(&wlvars.csd.style, style)){
        return;
    }
    wlvars.csd.style = *style;
    if (wlvars.csd.active){
        wayland_csd_update();
    }
}

#if FIVEED_WAYLAND_ICON
#include "platform/linux/linux_icon.h"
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
