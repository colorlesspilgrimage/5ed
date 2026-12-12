function void
draw_text_layout_default(Application_Links *app, Text_Layout_ID layout_id){
    ARGB_Color special_color = finalize_color(defcolor_special_character, 0);
    ARGB_Color ghost_color = finalize_color(defcolor_ghost_character, 0);
    draw_text_layout(app, layout_id, special_color, ghost_color);
}

function FColor
get_item_margin_color(i32 level, i32 sub_id = 0){
    FColor margin = fcolor_zero();
    switch (level){
        default:
        case UIHighlight_None:
        {
            margin = fcolor_id(defcolor_list_item, sub_id);
        }break;
        case UIHighlight_Hover:
        {
            margin = fcolor_id(defcolor_list_item_hover, sub_id);
        }break;
        case UIHighlight_Active:
        {
            margin = fcolor_id(defcolor_list_item_active, sub_id);
        }break;
    }
    return(margin);
}
function FColor
get_panel_margin_color(i32 level){
    FColor margin = fcolor_zero();
    switch (level){
        default:
        case UIHighlight_None:
        {
            margin = fcolor_id(defcolor_margin);
        }break;
        case UIHighlight_Hover:
        {
            margin = fcolor_id(defcolor_margin_hover);
        }break;
        case UIHighlight_Active:
        {
            margin = fcolor_id(defcolor_margin_active);
        }break;
    }
    return(margin);
}

function void
draw_rectangle_fcolor(Application_Links *app, Rect_f32 rect, f32 roundness, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_rectangle(app, rect, roundness, argb);
}

function void
draw_selection_chevron(Application_Links *app, Vec2_f32 center, FColor color){
    f32 x = f32_floor32(center.x) - 2.f;
    f32 y = f32_floor32(center.y);
    for (i32 step = 0; step < 4; step += 1){
        f32 offset = (f32)(3 - step);
        draw_rectangle_fcolor(app, Rf32(x, y - offset - 1.f, x + 1.f, y - offset + 1.f), 0.f, color);
        if (offset > 0.f){
            draw_rectangle_fcolor(app, Rf32(x, y + offset - 1.f, x + 1.f, y + offset + 1.f), 0.f, color);
        }
        x += 1.f;
    }
}

function void
draw_rectangle_outline_fcolor(Application_Links *app, Rect_f32 rect, f32 roundness, f32 thickness, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_rectangle_outline(app, rect, roundness, thickness, argb);
}

function void
draw_margin(Application_Links *app, Rect_f32 outer, Rect_f32 inner, ARGB_Color color){
    draw_rectangle(app, Rf32(outer.x0, outer.y0, outer.x1, inner.y0), 0.f, color);
    draw_rectangle(app, Rf32(outer.x0, inner.y1, outer.x1, outer.y1), 0.f, color);
    draw_rectangle(app, Rf32(outer.x0, inner.y0, inner.x0, inner.y1), 0.f, color);
    draw_rectangle(app, Rf32(inner.x1, inner.y0, outer.x1, inner.y1), 0.f, color);
}

function void
draw_margin(Application_Links *app, Rect_f32 outer, Rect_f32 inner, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_margin(app, outer, inner, argb);
}

function void
draw_character_block(Application_Links *app, Text_Layout_ID layout, i64 pos, f32 roundness, ARGB_Color color){
    Rect_f32 rect = text_layout_character_on_screen(app, layout, pos);
    draw_rectangle(app, rect, roundness, color);
}

function void
draw_character_block(Application_Links *app, Text_Layout_ID layout, Range_i64 range, f32 roundness, FColor fcolor){
    ARGB_Color color = fcolor_resolve(fcolor);
    if (range.first < range.one_past_last){
        i64 i = range.first;
        Rect_f32 first_rect = text_layout_character_on_screen(app, layout, i);
        i += 1;
        Range_f32 y = rect_range_y(first_rect);
        Range_f32 x = rect_range_x(first_rect);
        for (;i < range.one_past_last; i += 1){
            Rect_f32 rect = text_layout_character_on_screen(app, layout, i);
            if (rect.x0 < rect.x1 && rect.y0 < rect.y1){
                Range_f32 new_y = rect_range_y(rect);
                Range_f32 new_x = rect_range_x(rect);
                b32 joinable = false;
                if (new_y == y && (range_overlap(x, new_x) || x.max == new_x.min || new_x.max == x.min)){
                    joinable = true;
                }

                if (!joinable){
                    draw_rectangle(app, Rf32(x, y), roundness, color);
                    y = new_y;
                    x = new_x;
                }
                else{
                    x = range_union(x, new_x);
                }
            }
        }
        draw_rectangle(app, Rf32(x, y), roundness, color);
    }
}

function void
draw_character_wire_frame(Application_Links *app, Text_Layout_ID layout, i64 pos, f32 roundness, f32 thickness, ARGB_Color color){
    Rect_f32 rect = text_layout_character_on_screen(app, layout, pos);
    draw_rectangle_outline(app, rect, roundness, thickness, color);
}

function void
draw_character_wire_frame(Application_Links *app, Text_Layout_ID layout, i64 pos, f32 roundness, f32 thickness, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_character_wire_frame(app, layout, pos, roundness, thickness, argb);
}

function void
draw_character_i_bar(Application_Links *app, Text_Layout_ID layout, i64 pos, ARGB_Color color){
    Rect_f32 rect = text_layout_character_on_screen(app, layout, pos);
    rect.x1 = rect.x0 + 1.f;
    draw_rectangle(app, rect, 0.f, color);
}

function f32
theme_ease(f32 t){
    if (t <= 0.f){
        return(0.f);
    }
    if (t >= 1.f){
        return(1.f);
    }
    switch (theme_style(style_anim_curve, 0, 2, 0)){
        case 1:{
            return(t);
        }
        case 2:{
            return(t < 0.5f ? 2.f*t*t : 1.f - 2.f*(1.f - t)*(1.f - t));
        }
        default:{
            f32 u = 1.f - t;
            return(1.f - u*u*u);
        }
    }
}

struct Cursor_Anim{
    View_ID view;
    i64 pos;
    Rect_f32 from;
    Rect_f32 drawn;
    u64 start;
};
global Cursor_Anim cursor_anims[16];

function Cursor_Anim*
cursor_anim_for(View_ID view){
    Cursor_Anim *free_slot = 0;
    for (i32 i = 0; i < (i32)(sizeof(cursor_anims)/sizeof(cursor_anims[0])); i += 1){
        if (cursor_anims[i].view == view){
            return(&cursor_anims[i]);
        }
        if (cursor_anims[i].view == 0 && free_slot == 0){
            free_slot = &cursor_anims[i];
        }
    }
    if (free_slot == 0){
        free_slot = &cursor_anims[view % 16];
    }
    block_zero_struct(free_slot);
    free_slot->view = view;
    free_slot->pos = -1;
    return(free_slot);
}

function Rect_f32
cursor_anim_rect(Application_Links *app, View_ID view, i64 pos, Rect_f32 target){
    i32 ms = theme_style(style_anim_cursor_ms, 0, 1000, 0);
    Cursor_Anim *anim = cursor_anim_for(view);
    u64 now = system_now_time();
    if (ms == 0 || anim->pos < 0){
        anim->from = target;
        anim->start = now - (u64)Million(2);
    }
    else if (anim->pos != pos){
        anim->from = anim->drawn;
        anim->start = now;
    }
    anim->pos = pos;
    f32 t = 1.f;
    if (ms > 0){
        t = (f32)((f64)(now - anim->start)/(f64)(ms*1000));
    }
    Rect_f32 result = target;
    if (t < 1.f){
        f32 e = theme_ease(t);
        result.x0 = anim->from.x0 + (target.x0 - anim->from.x0)*e;
        result.y0 = anim->from.y0 + (target.y0 - anim->from.y0)*e;
        result.x1 = anim->from.x1 + (target.x1 - anim->from.x1)*e;
        result.y1 = anim->from.y1 + (target.y1 - anim->from.y1)*e;
        animate_in_n_milliseconds(app, 0);
    }
    anim->drawn = result;
    return(result);
}

function void
draw_character_cursor(Application_Links *app, View_ID view, Text_Layout_ID layout, i64 pos, f32 roundness, FColor color){
    i32 shape = theme_style(style_cursor_shape, 0, 2, 0);
    f32 width = theme_style_f32(style_cursor_width, 1, 8);
    Rect_f32 rect = text_layout_character_on_screen(app, layout, pos);
    if (shape == 1){
        rect.x1 = rect.x0 + width;
    }
    else if (shape == 2){
        rect.y0 = rect.y1 - width;
    }
    rect = cursor_anim_rect(app, view, pos, rect);
    draw_rectangle(app, rect, shape == 0 ? roundness : 0.f, fcolor_resolve(color));
}

function void
draw_character_i_bar(Application_Links *app, Text_Layout_ID layout, i64 pos, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_character_i_bar(app, layout, pos, argb);
}

function void
draw_line_highlight(Application_Links *app, Text_Layout_ID layout, Range_i64 line_range, ARGB_Color color){
    Range_f32 y1 = text_layout_line_on_screen(app, layout, line_range.min);
    Range_f32 y2 = text_layout_line_on_screen(app, layout, line_range.max);
    Range_f32 y = range_union(y1, y2);
    if (range_size(y) > 0.f){
        Rect_f32 region = text_layout_region(app, layout);
        draw_rectangle(app, Rf32(rect_range_x(region), y), 0.f, color);
    }
}

function void
draw_line_highlight(Application_Links *app, Text_Layout_ID layout, Range_i64 line_range, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    draw_line_highlight(app, layout, line_range, argb);
}

function void
draw_line_highlight(Application_Links *app, Text_Layout_ID layout, i64 line, FColor color){
    draw_line_highlight(app, layout, Ii64(line), color);
}

function void
paint_text_color_fcolor(Application_Links *app, Text_Layout_ID layout, Range_i64 pos, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    paint_text_color(app, layout, pos, argb);
}

function void
paint_text_color_pos(Application_Links *app, Text_Layout_ID layout, i64 pos, ARGB_Color color){
    paint_text_color(app, layout, Ii64(pos, pos + 1), color);
}

function void
paint_text_color_pos(Application_Links *app, Text_Layout_ID layout, i64 pos, FColor color){
    ARGB_Color argb = fcolor_resolve(color);
    paint_text_color_pos(app, layout, pos, argb);
}

// The interface face draws the chrome: the file bar, the status bar and the query bars. It comes from
// `ui_font_name` and `ui_font_size` in config.5ed; 0 means no separate face, and the chrome uses the code face.
global Face_ID ui_face_id = 0;

function Face_ID
ui_face(Face_ID code_face){
    return(ui_face_id != 0 ? ui_face_id : code_face);
}

function f32
ui_line_height(Application_Links *app, Face_ID code_face){
    return(get_face_metrics(app, ui_face(code_face)).line_height);
}

function Rect_f32_Pair
layout_file_bar_on_top(Rect_f32 rect, f32 line_height){
    return(rect_split_top_bottom(rect, line_height + theme_style_f32(style_bar_padding, 0, 16)));
}

function b32
workspace_chrome_enabled(){
    return(theme_style(style_workspace_chrome, 0, 2, 0) != 0);
}

// `style_workspace_chrome = 2` is the workspace layout drawn as the command deck: file headers, segmented status
// bars and hairlines. Every theme that leaves it at 0 or 1 draws as before.
function b32
command_deck_chrome(){
    return(theme_style(style_workspace_chrome, 0, 2, 0) == 2);
}

function ARGB_Color
argb_with_alpha(ARGB_Color color, f32 alpha){
    u32 a = (u32)(clamp(0.f, alpha, 1.f)*255.f + 0.5f);
    return((color & 0x00FFFFFF) | (a << 24));
}

// A framed label: a 2px outline at radius 4 around text in the outline's colour, or a filled block with the text in
// the ground colour. The inside of an outlined tag is filled with the ground colour. Tag_Thin is the small variant (1px at radius 3), for keycaps and flags such as MOD. The caller
// chooses the case: interface labels are passed in capitals, user data (file names, branches) as it is.
typedef u32 Tag_Flags;
enum{
    Tag_Filled = 1,
    Tag_Thin = 2,
};

struct Tag_Layout{
    f32 border;
    f32 roundness;
    Vec2_f32 pad;
    Vec2_f32 size;
};

function Tag_Layout
tag_layout(Application_Links *app, Face_ID face, String_Const_u8 text, Tag_Flags flags){
    Face_Metrics metrics = get_face_metrics(app, face);
    // The text inset is .12em by .3em; the face's text height stands in for the em.
    f32 em = metrics.text_height;
    Tag_Layout result = {};
    result.border = HasFlag(flags, Tag_Thin) ? 1.f : 2.f;
    result.roundness = HasFlag(flags, Tag_Thin) ? 3.f : 4.f;
    result.pad = V2f32(f32_round32(em*0.3f), f32_round32(em*0.12f));
    if (HasFlag(flags, Tag_Thin)){
        result.pad = V2f32(f32_round32(em*0.2f), f32_round32(em*0.06f));
    }
    result.size.x = get_string_advance(app, face, text) + (result.pad.x + result.border)*2.f;
    result.size.y = metrics.line_height + (result.pad.y + result.border)*2.f;
    return(result);
}

function Vec2_f32
tag_size(Application_Links *app, Face_ID face, String_Const_u8 text, Tag_Flags flags){
    return(tag_layout(app, face, text, flags).size);
}

// Draws the tag with its top left corner at p and returns the rectangle it covers.
function Rect_f32
draw_tag(Application_Links *app, Face_ID face, Vec2_f32 p, String_Const_u8 text, ARGB_Color color, Tag_Flags flags){
    Tag_Layout layout = tag_layout(app, face, text, flags);
    Rect_f32 rect = Rf32_xy_wh(p, layout.size);
    ARGB_Color ink = color;
    if (HasFlag(flags, Tag_Filled)){
        draw_rectangle(app, rect, layout.roundness, color);
        ink = fcolor_resolve(fcolor_id(defcolor_back));
    }
    else{
        // The frame is a filled shape with the ground drawn inside it: a 1px outline of the renderer loses its
        // straight edges to antialiasing and only the corners show.
        draw_rectangle(app, rect, layout.roundness, color);
        draw_rectangle(app, rect_inner(rect, layout.border), Max(0.f, layout.roundness - layout.border),
                       fcolor_resolve(fcolor_id(defcolor_back)));
    }
    Vec2_f32 text_p = p + V2f32(layout.border + layout.pad.x, layout.border + layout.pad.y);
    draw_string_oriented(app, face, ink, text, text_p, 0, V2f32(1.f, 0.f));
    return(rect);
}

// The same, centred on the middle of a bar's height.
function Rect_f32
draw_tag_in_bar(Application_Links *app, Face_ID face, Rect_f32 bar, f32 x, String_Const_u8 text, ARGB_Color color,
                Tag_Flags flags){
    Vec2_f32 size = tag_size(app, face, text, flags);
    f32 y = f32_round32(bar.y0 + (rect_height(bar) - size.y)*0.5f);
    return(draw_tag(app, face, V2f32(x, y), text, color, flags));
}

function Rect_f32_Pair
layout_workspace_status(Rect_f32 region, f32 line_height){
    f32 height = line_height + theme_style_f32(style_bar_padding, 0, 16)*0.5f;
    return(rect_split_top_bottom_neg(region, Min(height, rect_height(region))));
}

function Rect_f32_Pair
layout_query_bar_on_top(Rect_f32 rect, f32 line_height, i32 bar_count){
    return(rect_split_top_bottom(rect, (line_height + theme_style_f32(style_bar_padding, 0, 16))*bar_count));
}

function Rect_f32_Pair
layout_line_number_margin(Rect_f32 rect, f32 digit_advance, i64 digit_count){
    f32 padding = theme_style_f32(style_line_number_padding, 0, 16);
    f32 margin_width = (f32)digit_count*digit_advance + padding;
    if (command_deck_chrome()){
        // Half the padding before the digits, half after them, then the hairline and the same gap before the code.
        // One digit's width more in front holds the "!" of a line the last build named.
        margin_width += f32_round32(padding*0.5f) + 1.f + digit_advance;
    }
    return(rect_split_left_right(rect, margin_width));
}

function Rect_f32_Pair
layout_line_number_margin(Application_Links *app, Buffer_ID buffer, Rect_f32 rect, f32 digit_advance){
    i64 line_count = buffer_get_line_count(app, buffer);
    i64 line_count_digit_count = digit_count_from_integer(line_count, 10);
    return(layout_line_number_margin(rect, digit_advance, line_count_digit_count));
}

global_const i32 fps_history_depth = 10;
function Rect_f32_Pair
layout_fps_hud_on_bottom(Rect_f32 rect, f32 line_height){
    return(rect_split_top_bottom_neg(rect, line_height*fps_history_depth));
}

function Rect_f32
draw_background_and_margin(Application_Links *app, View_ID view, FColor margin, FColor back, f32 width){
    ARGB_Color margin_argb = fcolor_resolve(margin);
    ARGB_Color back_argb = fcolor_resolve(back);
    Rect_f32 view_rect = view_get_screen_rect(app, view);
    Rect_f32 inner = rect_inner(view_rect, width);
    draw_rectangle(app, inner, 0.f, back_argb);
    if (width > 0.f){
        draw_margin(app, view_rect, inner, margin_argb);
    }
    return(inner);
}

function Rect_f32
draw_background_and_margin(Application_Links *app, View_ID view, b32 is_active_view){
    FColor margin_color = get_panel_margin_color(is_active_view && !workspace_chrome_enabled()?UIHighlight_Active:UIHighlight_None);
    return(draw_background_and_margin(app, view, margin_color, fcolor_id(defcolor_back), theme_style_f32(style_panel_border, 0, 16)));
}

function Rect_f32
draw_background_and_margin(Application_Links *app, View_ID view){
    View_ID active_view = get_active_view(app, Access_Always);
    b32 is_active_view = (active_view == view);
    return(draw_background_and_margin(app, view, is_active_view));
}

// The file's kind for the file bar, from its extension: a short name in capitals, or none.
function String_Const_u8
file_kind_label(Arena *arena, String_Const_u8 file_name){
    if (file_name.size == 0){
        return(SCu8());
    }
    String_Const_u8 ext = string_file_extension(file_name);
    struct Kind{ const char *ext; const char *label; };
    local_const Kind kinds[] = {
        {"cpp", "C++"}, {"cc", "C++"}, {"cxx", "C++"}, {"hpp", "C++"}, {"hh", "C++"}, {"hxx", "C++"}, {"h", "C/C++"},
        {"c", "C"}, {"py", "Python"}, {"rs", "Rust"}, {"go", "Go"}, {"js", "JavaScript"}, {"ts", "TypeScript"},
        {"java", "Java"}, {"cs", "C#"}, {"sh", "Shell"}, {"md", "Markdown"}, {"txt", "Text"}, {"json", "JSON"},
        {"toml", "TOML"}, {"yml", "YAML"}, {"yaml", "YAML"}, {"html", "HTML"}, {"css", "CSS"}, {"glsl", "GLSL"},
        {"frag", "GLSL"}, {"vert", "GLSL"}, {"5ed", "5ed config"}, {"cmake", "CMake"},
    };
    String_Const_u8 label = {};
    for (i32 i = 0; i < ArrayCount(kinds); i += 1){
        if (string_match_insensitive(ext, SCu8((u8*)kinds[i].ext, cstring_length(kinds[i].ext)))){
            label = push_string_copy(arena, SCu8((u8*)kinds[i].label, cstring_length(kinds[i].label)));
            break;
        }
    }
    if (label.size == 0){
        String_Const_u8 name = string_front_of_path(file_name);
        if (string_match(name, string_u8_litexpr("CMakeLists.txt"))){
            label = push_string_copy(arena, string_u8_litexpr("CMake"));
        }
        else if (string_match(name, string_u8_litexpr("Makefile"))){
            label = push_string_copy(arena, string_u8_litexpr("Make"));
        }
        else if (ext.size > 0 && ext.size <= 8 && ext.size < name.size){
            label = push_string_copy(arena, ext);
        }
    }
    return(string_mod_upper(label));
}

function String_Const_u8
line_ending_label(Application_Links *app, Buffer_ID buffer){
    Managed_Scope scope = buffer_get_managed_scope(app, buffer);
    Line_Ending_Kind *eol = scope_attachment(app, scope, buffer_eol_setting, Line_Ending_Kind);
    if (eol == 0){
        return(SCu8());
    }
    return(*eol == LineEndingKind_Binary ? string_u8_litexpr("BIN") :
           *eol == LineEndingKind_CRLF ? string_u8_litexpr("CRLF") :
           string_u8_litexpr("LF"));
}

// The small symbols use the same pixel grid as the selection marker. Scale in whole
// pixels with the interface font and draw each horizontal run in one rectangle.
function f32
deck_symbol_unit(Application_Links *app, Face_ID face){
    return(Max(1.f, f32_round32(get_face_metrics(app, face).line_height/10.f)));
}

function f32
deck_symbol(Application_Links *app, Face_ID face, Rect_f32 bar, f32 x, const char *const (&rows)[7], ARGB_Color ink){
    f32 unit = deck_symbol_unit(app, face);
    f32 top = f32_round32((bar.y0 + bar.y1 - 7.f*unit)*0.5f);
    for (i32 i = 0; i < 7; i += 1){
        f32 y = top + i*unit;
        for (i32 j = 0; rows[i][j];){
            if (rows[i][j] != '#'){
                j += 1;
                continue;
            }
            i32 first = j;
            for (; rows[i][j] == '#'; j += 1){}
            draw_rectangle(app, Rf32(x + first*unit, y, x + j*unit, y + unit), 0.f, ink);
        }
    }
    return(x + cstring_length(rows[0])*unit);
}

function f32
deck_text(Application_Links *app, Face_ID face, Rect_f32 bar, f32 x, String_Const_u8 text, ARGB_Color ink){
    f32 y = f32_round32((bar.y0 + bar.y1 - get_face_metrics(app, face).line_height)*0.5f);
    return(draw_string_oriented(app, face, ink, text, V2f32(x, y), 0, V2f32(1.f, 0.f)).x);
}

static const char *const deck_branch_icon[] = {"##    ", "##  ##", "#   ##", "#   # ", "####  ", "##    ", "##    "};

// Keep the file name and dirty flags ahead of secondary metadata when a panel shrinks.
function void
draw_command_deck_file_bar(Application_Links *app, View_ID view_id, Buffer_ID buffer, Face_ID face, Rect_f32 bar){
    Scratch_Block scratch(app);
    b32 active = view_id == get_active_view(app, Access_Always);
    ARGB_Color amber = finalize_color(defcolor_base, 0);
    ARGB_Color mute = finalize_color(defcolor_comment, 0);
    ARGB_Color ink = finalize_color(active ? defcolor_text_default : defcolor_pop2, 0);
    draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
    draw_rectangle_fcolor(app, Rf32(bar.x0, bar.y1 - 1.f, bar.x1, bar.y1), 0.f, fcolor_id(defcolor_margin));
    Rect_f32 prev_clip = draw_set_clip(app, bar);
    f32 gap = theme_style_f32(style_bar_text_inset, 0, 16);
    f32 right = bar.x1 - gap;
    Dirty_State dirty = buffer_get_dirty_state(app, buffer);
    if (HasFlag(dirty, DirtyState_UnloadedChanges)){
        String_Const_u8 text = string_u8_litexpr("DISK");
        right -= tag_size(app, face, text, Tag_Thin).x;
        draw_tag_in_bar(app, face, bar, right, text, finalize_color(defcolor_special_character, 0), Tag_Thin);
        right -= gap;
    }
    if (HasFlag(dirty, DirtyState_UnsavedChanges)){
        String_Const_u8 text = string_u8_litexpr("MOD");
        right -= tag_size(app, face, text, Tag_Thin).x;
        draw_tag_in_bar(app, face, bar, right, text, amber, Tag_Thin);
        right -= gap;
    }
    draw_set_clip(app, Rf32(bar.x0, bar.y0, Max(bar.x0, right), bar.y1));
    f32 x = bar.x0 + gap;
    String_Const_u8 path = push_buffer_file_name(app, scratch, buffer);
    String_Const_u8 name = push_buffer_unique_name(app, scratch, buffer);
    b32 git_pane = git_panel.in_use && git_panel.buffer == buffer;
    Agent_Session *agent = agent_session_from_buffer(buffer);
    if (git_pane){
        name = string_u8_litexpr("GIT");
    }
    else if (agent){
        name = SCu8(agent->name);
    }
    if (right - x > 100.f){
        const char *file[] = {"####  ", "#  ## ", "#  ###", "#    #", "#    #", "#    #", "######"};
        const char *terminal[] = {"#      ", " #     ", "  #    ", "   #   ", "  #    ", " #     ", "#  ####"};
        auto &icon = git_pane ? deck_branch_icon : agent ? terminal : file;
        x = deck_symbol(app, face, bar, x, icon, active ? amber : mute) + 8.f;
    }
    x = deck_text(app, face, bar, x, name, ink) + gap;
    if (active){
        draw_rectangle(app, Rf32(bar.x0, bar.y1 - 2.f, Min(bar.x1, x), bar.y1), 0.f, amber);
    }

    List_String_Const_u8 parts = {};
    if (agent_follow_is_on() && active){
        string_list_push(scratch, &parts, string_u8_litexpr("FOLLOWING"));
    }
    String_Const_u8 kind = file_kind_label(scratch, path);
    if (kind.size > 0){
        string_list_push(scratch, &parts, kind);
    }
    if (git_pane && git_panel.git.is_repo){
        string_list_push(scratch, &parts, git_panel.git.head);
    }
    if (!agent && !git_pane){
        String_Const_u8 ending = line_ending_label(app, buffer);
        if (ending.size > 0){
            string_list_push(scratch, &parts, ending);
        }
    }
    if (parts.node_count > 0){
        String_Const_u8 label = string_list_flatten(scratch, parts, 0, string_u8_litexpr("   ·   "), 0, StringFill_NoTerminate);
        f32 start = right - get_string_advance(app, face, label);
        if (start >= x){
            deck_text(app, face, bar, start, label, finalize_color(defcolor_pop2, 0));
            right = start - gap;
        }
    }
    String_Const_u8 parent = git_pane ? string_front_of_path(git_panel.git.root) :
                             string_front_of_path(string_chop(string_remove_last_folder(path), 1));
    if (parent.size && (git_pane || string_match(name, string_front_of_path(path))) &&
        x + get_string_advance(app, face, parent) < right){
        deck_text(app, face, bar, x, parent, mute);
    }
    draw_set_clip(app, prev_clip);
}

function void
draw_file_bar(Application_Links *app, View_ID view_id, Buffer_ID buffer, Face_ID face_id, Rect_f32 bar){
    Scratch_Block scratch(app);

    if (command_deck_chrome()){
        draw_command_deck_file_bar(app, view_id, buffer, face_id, bar);
        return;
    }

    draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));

    FColor base_color = fcolor_id(defcolor_base);
    FColor pop2_color = fcolor_id(defcolor_pop2);

    if (workspace_chrome_enabled()){
        b32 active = view_id == get_active_view(app, Access_Always);
        FColor accent = fcolor_id(defcolor_pop1);
        FColor edge = get_panel_margin_color(UIHighlight_None);
        draw_rectangle_fcolor(app, Rf32(bar.x0, bar.y1 - 1.f, bar.x1, bar.y1), 0.f, edge);
        f32 inset = theme_style_f32(style_bar_text_inset, 0, 16);
        f32 mid_y = (bar.y0 + bar.y1)*0.5f;
        f32 x = bar.x0 + inset;
        draw_rectangle_fcolor(app, Rf32(x, mid_y - 3.f, x + 6.f, mid_y + 3.f), 3.f,
                              active ? accent : fcolor_id(defcolor_line_numbers_text));

        Fancy_Line title = {};
        push_fancy_string(scratch, &title, active ? fcolor_id(defcolor_text_default) : base_color,
                          push_buffer_unique_name(app, scratch, buffer));
        Dirty_State dirty = buffer_get_dirty_state(app, buffer);
        if (HasFlag(dirty, DirtyState_UnsavedChanges)){
            push_fancy_string(scratch, &title, pop2_color, string_u8_litexpr(" *"));
        }
        if (HasFlag(dirty, DirtyState_UnloadedChanges)){
            push_fancy_string(scratch, &title, pop2_color, string_u8_litexpr(" !"));
        }
        f32 line_height = get_face_metrics(app, face_id).line_height;
        draw_fancy_line(app, face_id, fcolor_zero(), &title, V2f32(x + 15.f, mid_y - line_height*0.5f));
        return;
    }

    i64 cursor_position = view_get_cursor_pos(app, view_id);
    Buffer_Cursor cursor = view_compute_cursor(app, view_id, seek_pos(cursor_position));

    Fancy_Line list = {};
    String_Const_u8 unique_name = push_buffer_unique_name(app, scratch, buffer);
    push_fancy_string(scratch, &list, base_color, unique_name);
    push_fancy_stringf(scratch, &list, base_color, " - Row: %3.lld Col: %3.lld -", cursor.line, cursor.col);

    Managed_Scope scope = buffer_get_managed_scope(app, buffer);
    Line_Ending_Kind *eol_setting = scope_attachment(app, scope, buffer_eol_setting,
                                                     Line_Ending_Kind);
    switch (*eol_setting){
        case LineEndingKind_Binary:
        {
            push_fancy_string(scratch, &list, base_color, string_u8_litexpr(" bin"));
        }break;

        case LineEndingKind_LF:
        {
            push_fancy_string(scratch, &list, base_color, string_u8_litexpr(" lf"));
        }break;

        case LineEndingKind_CRLF:
        {
            push_fancy_string(scratch, &list, base_color, string_u8_litexpr(" crlf"));
        }break;
    }

    if (agent_follow_is_on()){
        push_fancy_string(scratch, &list, fcolor_id(defcolor_pop1), string_u8_litexpr(" follow"));
    }

    u8 space[3];
    {
        Dirty_State dirty = buffer_get_dirty_state(app, buffer);
        String_u8 str = Su8(space, 0, 3);
        if (dirty != 0){
            string_append(&str, string_u8_litexpr(" "));
        }
        if (HasFlag(dirty, DirtyState_UnsavedChanges)){
            string_append(&str, string_u8_litexpr("*"));
        }
        if (HasFlag(dirty, DirtyState_UnloadedChanges)){
            string_append(&str, string_u8_litexpr("!"));
        }
        push_fancy_string(scratch, &list, pop2_color, str.string);
    }

    Vec2_f32 p = bar.p0 + V2f32(theme_style_f32(style_bar_text_inset, 0, 16), theme_style_f32(style_bar_text_inset, 0, 16));
    draw_fancy_line(app, face_id, fcolor_zero(), &list, p);
}

function ARGB_Color
agent_cursor_color(i32 kind){
    ARGB_Color color = 0xFF8AA4D6;
    if (kind == AgentCursor_Claude){
        color = 0xFFD97757;
    }
    else if (kind == AgentCursor_Codex){
        color = 0xFFE6E8F2;
    }
    return(color);
}

// The branch of the repository that holds a folder, for the status bar. It reads .git/HEAD (or the gitdir a .git
// file names, in a worktree) and runs no git command. Results are kept for two seconds per folder, so drawing a
// frame reads no file most of the time.
struct Status_Branch_Entry{
    u8 dir[512];
    u64 dir_size;
    u8 branch[128];
    u64 branch_size;
    u64 checked_us;
};
global Status_Branch_Entry status_branch_cache[8];
global i32 status_branch_next;

function String_Const_u8
status_branch_read(Arena *arena, String_Const_u8 dir){
    String_Const_u8 result = {};
    String_Const_u8 path = dir;
    for (i32 depth = 0; path.size > 0 && depth < 64; depth += 1){
        if (character_is_slash(string_get_character(path, path.size - 1))){
            path = string_chop(path, 1);
        }
        Temp_Memory temp = begin_temp(arena);
        String_Const_u8 head = dump_file(arena, push_u8_stringf(arena, "%.*s/.git/HEAD", string_expand(path))).data;
        if (head.size == 0){
            String_Const_u8 link = dump_file(arena, push_u8_stringf(arena, "%.*s/.git", string_expand(path))).data;
            String_Const_u8 prefix = string_u8_litexpr("gitdir:");
            if (string_match(string_prefix(link, prefix.size), prefix)){
                String_Const_u8 git_dir = string_skip_chop_whitespace(string_skip(link, prefix.size));
                if (git_dir.size > 0 && !character_is_slash(git_dir.str[0])){
                    git_dir = push_u8_stringf(arena, "%.*s/%.*s", string_expand(path), string_expand(git_dir));
                }
                head = dump_file(arena, push_u8_stringf(arena, "%.*s/HEAD", string_expand(git_dir))).data;
            }
        }
        if (head.size > 0){
            head = string_skip_chop_whitespace(head);
            String_Const_u8 ref = string_u8_litexpr("ref: refs/heads/");
            if (string_match(string_prefix(head, ref.size), ref)){
                result = string_skip(head, ref.size);
            }
            else{
                result = string_prefix(head, 7);
            }
            break;
        }
        end_temp(temp);
        String_Const_u8 parent = string_remove_last_folder(path);
        if (parent.size >= path.size){
            break;
        }
        path = parent;
    }
    return(result);
}

function String_Const_u8
status_branch_for_dir(Arena *arena, String_Const_u8 dir){
    if (dir.size == 0 || dir.size > sizeof(status_branch_cache[0].dir)){
        return(SCu8());
    }
    u64 now = system_now_time();
    Status_Branch_Entry *entry = 0;
    for (i32 i = 0; i < ArrayCount(status_branch_cache); i += 1){
        Status_Branch_Entry *e = &status_branch_cache[i];
        if (e->checked_us != 0 && string_match(SCu8(e->dir, e->dir_size), dir)){
            entry = e;
            break;
        }
    }
    if (entry == 0 || now - entry->checked_us > Million(2)){
        if (entry == 0){
            entry = &status_branch_cache[status_branch_next];
            status_branch_next = (status_branch_next + 1) % ArrayCount(status_branch_cache);
            block_copy(entry->dir, dir.str, dir.size);
            entry->dir_size = dir.size;
        }
        Temp_Memory temp = begin_temp(arena);
        String_Const_u8 branch = status_branch_read(arena, dir);
        entry->branch_size = Min(branch.size, sizeof(entry->branch));
        block_copy(entry->branch, branch.str, entry->branch_size);
        end_temp(temp);
        entry->checked_us = Max(now, 1);
    }
    return(push_string_copy(arena, SCu8(entry->branch, entry->branch_size)));
}

function String_Const_u8
status_branch_for_buffer(Application_Links *app, Arena *arena, Buffer_ID buffer){
    String_Const_u8 file_name = push_buffer_file_name(app, arena, buffer);
    String_Const_u8 dir = {};
    if (file_name.size > 0){
        dir = string_remove_last_folder(file_name);
    }
    else{
        dir = push_hot_directory(app, arena);
    }
    return(status_branch_for_dir(arena, dir));
}

// The last build, read from *compilation* for the command deck: whether it has ended, its exit code, and the
// lines that name a file, line and column before "error:" or "warning:". It is read again only when the buffer's
// size changes, so a frame usually reads nothing.
struct Build_Jump_Mark{
    u8 path[256];
    u64 path_size;
    i64 line;
    b32 is_error;
};

struct Build_Verdict{
    Buffer_ID buffer;
    u64 size;
    b32 done;
    i32 exit_code;
    i32 errors;
    i32 warnings;
    i32 mark_count;
    Build_Jump_Mark marks[64];
};
global Build_Verdict build_verdict_cache;

// The kind of a line of build output: 0 none, 1 error, 2 warning. kind_pos is where "error" or "warning" starts.
function i32
build_line_kind(String_Const_u8 line, u64 *kind_pos){
    String_Const_u8 needles[] = {string_u8_litexpr("error:"), string_u8_litexpr("warning:")};
    for (i32 k = 0; k < 2; k += 1){
        u64 at = string_find_first(line, needles[k]);
        if (at < line.size && at > 0 && (line.str[at - 1] == ' ' || line.str[at - 1] == ':')){
            if (kind_pos != 0){
                *kind_pos = at;
            }
            return(k + 1);
        }
    }
    return(0);
}

function Build_Verdict*
build_verdict(Application_Links *app){
    Build_Verdict *v = &build_verdict_cache;
    Buffer_ID buffer = get_buffer_by_name(app, string_u8_litexpr("*compilation*"), Access_Always);
    if (buffer == 0){
        v->buffer = 0;
        return(0);
    }
    u64 size = (u64)buffer_get_size(app, buffer);
    if (v->buffer == buffer && v->size == size){
        return(v);
    }
    Scratch_Block scratch(app);
    block_zero_struct(v);
    v->buffer = buffer;
    v->size = size;
    String_Const_u8 text = push_whole_buffer(app, scratch, buffer);
    String_Const_u8 tail = string_postfix(text, 64);
    String_Const_u8 exited = string_u8_litexpr("exited with code ");
    u64 at = string_find_first(tail, exited);
    if (at < tail.size){
        v->done = true;
        String_Const_u8 code = string_skip_chop_whitespace(string_skip(tail, at + exited.size));
        b32 negative = (code.size > 0 && code.str[0] == '-');
        code = string_skip(code, negative ? 1 : 0);
        u64 digits = 0;
        for (; digits < code.size && ('0' <= code.str[digits] && code.str[digits] <= '9'); digits += 1){}
        v->exit_code = (i32)string_to_integer(string_prefix(code, digits), 10)*(negative ? -1 : 1);
    }
    List_String_Const_u8 lines = string_split(scratch, text, (u8*)"\n", 1);
    for (Node_String_Const_u8 *node = lines.first; node != 0; node = node->next){
        String_Const_u8 line = node->string;
        u64 kind_pos = 0;
        i32 kind = build_line_kind(line, &kind_pos);
        if (kind == 0){
            continue;
        }
        if (kind == 1){
            v->errors += 1;
        }
        else{
            v->warnings += 1;
        }
        // path:line:col: before the kind.
        String_Const_u8 head = string_prefix(line, kind_pos);
        u64 colon = string_find_first(head, ':');
        if (colon == 0 || colon >= head.size || v->mark_count >= ArrayCount(v->marks)){
            continue;
        }
        String_Const_u8 path = string_skip_chop_whitespace(string_prefix(head, colon));
        String_Const_u8 rest = string_skip(head, colon + 1);
        u64 colon2 = string_find_first(rest, ':');
        String_Const_u8 number = string_prefix(rest, colon2);
        if (number.size == 0 || !string_is_integer(number, 10) || path.size == 0 || path.size > 255){
            continue;
        }
        if (string_match(string_prefix(path, 2), string_u8_litexpr("./"))){
            path = string_skip(path, 2);
        }
        Build_Jump_Mark *mark = &v->marks[v->mark_count++];
        block_copy(mark->path, path.str, path.size);
        mark->path_size = path.size;
        mark->line = (i64)string_to_integer(number, 10);
        mark->is_error = (kind == 1);
    }
    return(v);
}

// The mark of a buffer's line, if the last build named it: 0 none, 1 error, 2 warning.
function i32
build_mark_for_line(Build_Verdict *v, String_Const_u8 file_name, i64 line){
    i32 result = 0;
    if (v == 0 || file_name.size == 0){
        return(0);
    }
    for (i32 i = 0; i < v->mark_count; i += 1){
        Build_Jump_Mark *mark = &v->marks[i];
        if (mark->line != line){
            continue;
        }
        String_Const_u8 path = SCu8(mark->path, mark->path_size);
        b32 match = string_match(file_name, path);
        if (!match && file_name.size > path.size){
            match = (string_match(string_postfix(file_name, path.size), path) &&
                     character_is_slash(file_name.str[file_name.size - path.size - 1]));
        }
        if (match){
            if (mark->is_error){
                return(1);
            }
            result = 2;
        }
    }
    return(result);
}

function f32
build_verdict_bar_height(Application_Links *app, Face_ID face){
    return(tag_size(app, face, string_u8_litexpr("FAILED"), 0).y + 14.f);
}

function b32
build_verdict_shows(Application_Links *app, Buffer_ID buffer){
    if (!command_deck_chrome()){
        return(false);
    }
    Build_Verdict *v = build_verdict(app);
    return(v != 0 && v->buffer == buffer && v->size > 0);
}

function String_Const_u8 keycap_from_triggers(Arena *arena, Command_Trigger_List triggers);

// The command deck's band behind each line the last build named: red for an error, a fainter amber for a warning.
// It stands in for the error highlight, which draws every jump the same.
function void
draw_build_line_bands(Application_Links *app, Buffer_ID buffer, Text_Layout_ID layout){
    Build_Verdict *v = build_verdict(app);
    if (v == 0 || v->buffer == buffer || v->mark_count == 0){
        return;
    }
    Scratch_Block scratch(app);
    String_Const_u8 file_name = push_buffer_file_name(app, scratch, buffer);
    if (file_name.size == 0){
        return;
    }
    ARGB_Color red = argb_with_alpha(fcolor_resolve(fcolor_id(defcolor_special_character)), 0.18f);
    ARGB_Color amber = argb_with_alpha(fcolor_resolve(fcolor_id(defcolor_base)), 0.10f);
    Range_i64 visible = text_layout_get_visible_range(app, layout);
    i64 first = get_line_number_from_pos(app, buffer, visible.min);
    i64 last = get_line_number_from_pos(app, buffer, visible.max);
    for (i32 i = 0; i < v->mark_count; i += 1){
        i64 line = v->marks[i].line;
        if (line < first || line > last){
            continue;
        }
        i32 mark = build_mark_for_line(v, file_name, line);
        if (mark != 0){
            draw_line_highlight(app, layout, Ii64(line), mark == 1 ? red : amber);
        }
    }
}

// The verdict line at the top of *compilation*: an outlined FAILED (red) or PASSED (green) tag, or RUNNING in amber
// while the build runs, the counts, and the key that builds again, over a 2px rule in the tag's colour.
function void
draw_build_verdict(Application_Links *app, Buffer_ID buffer, Face_ID face, Rect_f32 bar){
    Build_Verdict *v = build_verdict(app);
    if (v == 0){
        return;
    }
    Scratch_Block scratch(app);
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color orange = fcolor_resolve(fcolor_id(defcolor_pop2));
    ARGB_Color green = finalize_color(defcolor_pop1, 0);
    ARGB_Color red = fcolor_resolve(fcolor_id(defcolor_special_character));
    draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_back));
    Rect_f32 prev_clip = draw_set_clip(app, bar);

    String_Const_u8 verdict = string_u8_litexpr("RUNNING");
    ARGB_Color color = amber;
    if (v->done){
        b32 passed = (v->exit_code == 0);
        verdict = passed ? string_u8_litexpr("PASSED") : string_u8_litexpr("FAILED");
        color = passed ? green : red;
    }
    Rect_f32 body = Rf32(bar.x0, bar.y0, bar.x1, bar.y1 - 2.f);
    draw_rectangle(app, Rf32(bar.x0, bar.y1 - 2.f, bar.x1, bar.y1), 0.f, color);
    f32 inset = theme_style_f32(style_bar_text_inset, 0, 16) + 2.f;
    Rect_f32 tag = draw_tag_in_bar(app, face, body, bar.x0 + inset, verdict, color, 0);
    f32 text_y = f32_round32(body.y0 + (rect_height(body) - get_face_metrics(app, face).line_height)*0.5f);

    f32 right = bar.x1 - inset;
    Managed_Scope scope = buffer_get_managed_scope(app, buffer);
    Command_Map_ID *map_id = scope_attachment(app, scope, buffer_map_id, Command_Map_ID);
    if (v->done && map_id != 0){
        Command_Trigger_List triggers = map_get_triggers_recursive(scratch, &framework_mapping, *map_id,
                                                                   build_in_build_panel);
        String_Const_u8 key = keycap_from_triggers(scratch, triggers);
        if (key.size > 0){
            String_Const_u8 again = push_u8_stringf(scratch, "%.*s BUILDS AGAIN", string_expand(key));
            f32 w = get_string_advance(app, face, again);
            if (right - w > tag.x1 + inset){
                right -= w;
                draw_string_oriented(app, face, green, again, V2f32(right, text_y), 0, V2f32(1.f, 0.f));
                right -= inset;
            }
        }
    }

    String_Const_u8 counts = push_u8_stringf(scratch, "%d ERROR%s \xC2\xB7 %d WARNING%s", v->errors,
                                              v->errors == 1 ? "" : "S", v->warnings, v->warnings == 1 ? "" : "S");
    if (v->done && v->exit_code != 0){
        counts = push_u8_stringf(scratch, "%.*s \xC2\xB7 EXIT %d", string_expand(counts), v->exit_code);
    }
    f32 x = tag.x1 + inset;
    if (x + get_string_advance(app, face, counts) <= right){
        draw_string_oriented(app, face, orange, counts, V2f32(x, text_y), 0, V2f32(1.f, 0.f));
    }
    draw_set_clip(app, prev_clip);
}

// In *compilation*, the command deck dims the plain output, lights the lines that name a place, colours their
// "error:" red and "warning:" orange, and highlights the selected jump.
function void
draw_build_output_colors(Application_Links *app, View_ID view, Buffer_ID buffer, Text_Layout_ID layout){
    Scratch_Block scratch(app);
    ARGB_Color text_ink = finalize_color(defcolor_text_default, 0);
    ARGB_Color dim = fcolor_resolve(fcolor_id(defcolor_comment));
    ARGB_Color red = fcolor_resolve(fcolor_id(defcolor_special_character));
    ARGB_Color amber = finalize_color(defcolor_base, 0);
    ARGB_Color selection = finalize_color(defcolor_list_item_active, 1);
    Range_i64 visible = text_layout_get_visible_range(app, layout);
    paint_text_color(app, layout, visible, dim);
    i64 cursor_line = get_line_number_from_pos(app, buffer, view_get_cursor_pos(app, view));
    i64 first = get_line_number_from_pos(app, buffer, visible.min);
    i64 last = get_line_number_from_pos(app, buffer, visible.max);
    for (i64 line = first; line <= last; line += 1){
        Range_i64 range = get_line_pos_range(app, buffer, line);
        String_Const_u8 text = push_buffer_range(app, scratch, buffer, range);
        u64 kind_pos = 0;
        i32 kind = build_line_kind(text, &kind_pos);
        if (kind == 0){
            continue;
        }
        b32 on = (line == cursor_line);
        if (on){
            draw_line_highlight(app, layout, Ii64(line), selection);
        }
        paint_text_color(app, layout, range, text_ink);
        u64 word = (kind == 1) ? 6 : 8;
        paint_text_color(app, layout, Ii64(range.min + (i64)kind_pos, range.min + (i64)(kind_pos + word)),
                         kind == 1 ? red : amber);
    }
}

// One segment of the command deck status bar: text in its colour, an optional square in front of it, split from the
// next segment by a hairline. Returns the x after the hairline.
function f32
draw_status_segment(Application_Links *app, Face_ID face, Rect_f32 bar, f32 x, f32 max_x, String_Const_u8 text,
                    ARGB_Color ink, ARGB_Color fill, ARGB_Color square, ARGB_Color hair){
    f32 pad = theme_style_f32(style_bar_text_inset, 0, 16);
    f32 square_size = 8.f;
    f32 square_w = (square != 0) ? square_size + 6.f : 0.f;
    f32 width = pad*2.f + square_w + get_string_advance(app, face, text);
    if (x + width > max_x){
        return(-1.f);
    }
    Rect_f32 seg = Rf32(x, bar.y0 + 1.f, x + width, bar.y1);
    if (fill != 0){
        draw_rectangle(app, seg, 0.f, fill);
    }
    f32 mid_y = (seg.y0 + seg.y1)*0.5f;
    f32 tx = x + pad;
    if (square != 0){
        f32 sy = f32_round32(mid_y - square_size*0.5f);
        draw_rectangle(app, Rf32(tx, sy, tx + square_size, sy + square_size), 0.f, square);
        tx += square_w;
    }
    f32 ty = f32_round32(mid_y - get_face_metrics(app, face).line_height*0.5f);
    draw_string_oriented(app, face, ink, text, V2f32(tx, ty), 0, V2f32(1.f, 0.f));
    draw_rectangle(app, Rf32(seg.x1, seg.y0, seg.x1 + 1.f, seg.y1), 0.f, hair);
    return(seg.x1 + 1.f);
}

// The command deck status bar: segments split by hairlines. The mode (filled green, on the active panel), the
// branch, follow mode and the agents as squares in their colours (dim while idle), then the row, column and line
// count in green.
function void
draw_command_deck_status(Application_Links *app, View_ID view, Buffer_ID buffer, Face_ID face,
                         Rect_f32 bar, b32 show_cursor_position){
    Scratch_Block scratch(app);
    draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color green = finalize_color(defcolor_pop1, 0);
    ARGB_Color ground = finalize_color(defcolor_back, 0);
    ARGB_Color hair = finalize_color(defcolor_margin, 0);
    draw_rectangle(app, Rf32(bar.x0, bar.y0, bar.x1, bar.y0 + 1.f), 0.f, hair);
    Rect_f32 prev_clip = draw_set_clip(app, bar);
    b32 active = view == get_active_view(app, Access_Always);
    f32 x = bar.x0;
    f32 max_x = bar.x1;
    f32 pad = theme_style_f32(style_bar_text_inset, 0, 16);
    if (git_panel.in_use && git_panel.buffer == buffer && git_panel.git.is_repo){
        Git_State *git = &git_panel.git;
        String_Const_u8 summary = push_u8_stringf(scratch, "%d %sFILE%s    ·    %d BRANCH%s    ·    %d STASH%s",
            git->file_count, git_panel.filter[1][0] ? "MATCHING " : "CHANGED ", git->file_count == 1 ? "" : "S",
            git->branch_count, git->branch_count == 1 ? "" : "ES", git->stash_count, git->stash_count == 1 ? "" : "ES");
        f32 next = draw_status_segment(app, face, bar, x, max_x, summary, finalize_color(defcolor_pop2, 0), 0, 0, hair);
        if (next > 0.f){
            x = next;
        }
    }
    if (active && show_cursor_position){
        String_Const_u8 mode = (fcoder_mode == FCoderMode_NotepadLike ? string_u8_litexpr("NOTEPAD") :
                                string_u8_litexpr("5ED"));
        f32 next = draw_status_segment(app, face, bar, x, max_x, mode, ground, green, 0, hair);
        x = (next < 0.f) ? x : next;
    }
    if (show_cursor_position){
        Buffer_Cursor cursor = view_compute_cursor(app, view, seek_pos(view_get_cursor_pos(app, view)));
        String_Const_u8 pos = push_u8_stringf(scratch, "LN %lld    COL %lld", cursor.line, cursor.col);
        f32 left = max_x - pad - get_string_advance(app, face, pos);
        if (left > x + pad){
            deck_text(app, face, bar, left, pos, finalize_color(active ? defcolor_text_default : defcolor_pop2, 0));
            max_x = left - pad;
        }
    }

    if (agent_follow_is_on()){
        f32 next = draw_status_segment(app, face, bar, x, max_x, string_u8_litexpr("FOLLOW"), green, 0, green, hair);
        x = (next < 0.f) ? x : next;
    }

    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        Agent_Session *session = &agent_sessions[i];
        if (!session->in_use || !session->started){
            continue;
        }
        b32 working = agent_session_is_working(session);
        ARGB_Color color = agent_cursor_color(agent_session_cursor_kind(session));
        String_Const_u8 name = string_mod_upper(push_string_copy(scratch, SCu8((u8*)session->name,
                                                                                cstring_length(session->name))));
        if (working){
            name = push_u8_stringf(scratch, "%.*s WORKING", string_expand(name));
        }
        ARGB_Color ink = working ? color : argb_with_alpha(color, 0.5f);
        ARGB_Color square = working ? color : argb_with_alpha(color, 0.35f);
        f32 next = draw_status_segment(app, face, bar, x, max_x, name, ink, 0, square, hair);
        if (next < 0.f){
            break;
        }
        x = next;
    }

    // While the last build has errors, the right end shows their count in red; *compilation* shows its exit code.
    {
        Build_Verdict *verdict = build_verdict(app);
        String_Const_u8 fail = {};
        if (verdict != 0 && verdict->buffer == buffer && verdict->done && verdict->exit_code != 0){
            fail = push_u8_stringf(scratch, "EXIT %d", verdict->exit_code);
        }
        else if (verdict != 0 && verdict->errors > 0){
            fail = push_u8_stringf(scratch, "%d ERROR%s", verdict->errors, verdict->errors == 1 ? "" : "S");
        }
        if (fail.size > 0){
            f32 w = get_string_advance(app, face, fail);
            if (max_x - pad - w > x + pad){
                f32 ty = f32_round32((bar.y0 + 1.f + bar.y1)*0.5f - get_face_metrics(app, face).line_height*0.5f);
                draw_string_oriented(app, face, fcolor_resolve(fcolor_id(defcolor_special_character)), fail,
                                     V2f32(max_x - pad - w, ty), 0, V2f32(1.f, 0.f));
                max_x -= pad*2.f + w;
            }
        }
    }

    if (show_cursor_position){
        String_Const_u8 branch = status_branch_for_buffer(app, scratch, buffer);
        if (branch.size && x + pad*2 + 7.f + 6.f*deck_symbol_unit(app, face) + get_string_advance(app, face, branch) <= max_x){
            ARGB_Color ink = active ? amber : finalize_color(defcolor_pop2, 0);
            x = deck_symbol(app, face, bar, x + pad, deck_branch_icon, ink) + 7.f;
            x = deck_text(app, face, bar, x, branch, ink) + pad;
        }
        i64 n = buffer_get_line_count(app, buffer);
        String_Const_u8 count = push_u8_stringf(scratch, "%lld LINE%s", n, n == 1 ? "" : "S");
        f32 left = max_x - pad - get_string_advance(app, face, count);
        if (left >= x + pad){
            deck_text(app, face, bar, left, count, finalize_color(defcolor_comment, 0));
        }
    }
    draw_set_clip(app, prev_clip);
}

// The title strip separates the project path from live workspace counts.
// The 2px amber rule under the strip. Panels drawn with a border of their own already have one along their top
// edge, so the strip leaves its rule out rather than draw two.
function f32
title_strip_rule(void){
    return(theme_style(style_panel_border, 0, 16, 0) > 0 ? 0.f : 2.f);
}

function f32
title_strip_height(Application_Links *app){
    if (!command_deck_chrome()){
        return(0.f);
    }
    Face_ID face = ui_face(get_face_id(app, 0));
    f32 tag_h = tag_size(app, face, string_u8_litexpr("5ED"), 0).y;
    return(f32_ceil32(tag_h + theme_style_f32(style_bar_padding, 0, 16) + title_strip_rule()));
}

// The window's own title bar (GNOME and other desktops without server-side decorations) follows the theme: the
// command deck's is the ground colour with an amber rule and framed buttons, and every other theme keeps the plain
// bar.
function Window_Chrome_Style
window_chrome_style_from_theme(void){
    Window_Chrome_Style style = {};
    if (command_deck_chrome()){
        ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
        style.framed = true;
        style.ground = fcolor_resolve(fcolor_id(defcolor_back));
        style.rule = argb_with_alpha(amber, 0.6f);
        style.ink = amber;
        style.close = fcolor_resolve(fcolor_id(defcolor_special_character));
    }
    return(style);
}

function String_Const_u8
title_strip_project_dir(Application_Links *app, Arena *arena, String_Const_u8 *name_out){
    String_Const_u8 dir = {};
    String_Const_u8 name = {};
    Variable_Handle prj_var = vars_read_key(vars_get_root(), vars_save_string_lit("prj_config"));
    if (!vars_is_nil(prj_var)){
        dir = prj_path_from_project(arena, prj_var);
        Variable_Handle name_var = vars_read_key(prj_var, vars_save_string_lit("project_name"));
        String_ID name_id = vars_string_id_from_var(name_var);
        if (name_id != 0){
            name = vars_read_string(arena, name_id);
        }
    }
    if (dir.size == 0){
        dir = push_hot_directory(app, arena);
    }
    while (dir.size > 1 && character_is_slash(string_get_character(dir, dir.size - 1))){
        dir = string_chop(dir, 1);
    }
    if (name.size == 0){
        name = string_front_of_path(dir);
    }
    *name_out = name;
    return(dir);
}

function void
draw_title_strip(Application_Links *app){
    f32 height = title_strip_height(app);
    if (height <= 0.f){
        return;
    }
    Scratch_Block scratch(app);
    Vec2_i32 dim = api_models(app)->layout.full_dim;
    Rect_f32 strip = Rf32(0.f, 0.f, (f32)dim.x, Min(height, (f32)dim.y));
    Rect_f32 prev_clip = draw_set_clip(app, strip);

    Face_ID face = ui_face(get_face_id(app, 0));
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color green = finalize_color(defcolor_pop1, 0);
    ARGB_Color muted = finalize_color(defcolor_pop2, 0);
    ARGB_Color red = fcolor_resolve(fcolor_id(defcolor_special_character));
    draw_rectangle_fcolor(app, strip, 0.f, fcolor_id(defcolor_bar));
    f32 rule = title_strip_rule();
    if (rule > 0.f){
        draw_rectangle(app, Rf32(strip.x0, strip.y1 - rule, strip.x1, strip.y1), 0.f, argb_with_alpha(amber, 0.6f));
    }

    Rect_f32 bar = Rf32(strip.x0, strip.y0, strip.x1, strip.y1 - rule);
    f32 pad = theme_style_f32(style_bar_text_inset, 0, 16);
    f32 gap = 12.f;
    f32 line_h = get_face_metrics(app, face).line_height;
    f32 text_y = f32_round32((bar.y0 + bar.y1 - line_h)*0.5f);

    // The right side first, so the left side can stop short of it.
    i32 changed = 0;
    i32 file_count = 0;
    for (Buffer_ID buffer = get_buffer_next(app, 0, Access_Always); buffer != 0;
         buffer = get_buffer_next(app, buffer, Access_Always)){
        Temp_Memory temp = begin_temp(scratch);
        if (push_buffer_file_name(app, scratch, buffer).size > 0){
            file_count += 1;
            if (HasFlag(buffer_get_dirty_state(app, buffer), DirtyState_UnloadedChanges)){
                changed += 1;
            }
        }
        end_temp(temp);
    }
    String_Const_u8 disk = string_u8_litexpr("DISK WATCH");
    ARGB_Color disk_color = green;
    if (changed > 0){
        disk = push_u8_stringf(scratch, "%d CHANGED ON DISK", changed);
        disk_color = red;
    }
    f32 max_x = bar.x1 - pad;
    f32 disk_x = max_x - get_string_advance(app, face, disk);
    if (disk_x > bar.x0 + pad + 92.f){
        f32 cy = f32_round32((bar.y0 + bar.y1)*0.5f);
        draw_rectangle(app, Rf32(disk_x - 15.f, cy - 4.f, disk_x - 7.f, cy + 4.f), 4.f, disk_color);
        deck_text(app, face, bar, disk_x, disk, disk_color);
        max_x = disk_x - 15.f - gap*2;
    }

    const char *logo[] = {
        "##### ##### #### ",
        "#     #     #   #",
        "#     #     #   #",
        "##### ####  #   #",
        "    # #     #   #",
        "    # #     #   #",
        "##### ##### #### ",
    };
    f32 x = deck_symbol(app, face, bar, bar.x0 + pad, logo, amber) + gap;
    draw_rectangle_fcolor(app, Rf32(x, text_y, x + 1.f, text_y + line_h), 0.f, fcolor_id(defcolor_margin_hover));
    x += gap;
    String_Const_u8 name = {};
    String_Const_u8 dir = title_strip_project_dir(app, scratch, &name);
    char *home = getenv("HOME");
    String_Const_u8 home_dir = (home != 0) ? SCu8(home) : SCu8();
    while (home_dir.size > 1 && character_is_slash(string_get_character(home_dir, home_dir.size - 1))){
        home_dir = string_chop(home_dir, 1);
    }
    if (home_dir.size > 1 && string_match(string_prefix(dir, home_dir.size), home_dir) &&
        (dir.size == home_dir.size || character_is_slash(dir.str[home_dir.size]))){
        dir = push_u8_stringf(scratch, "~%.*s", string_expand(string_skip(dir, home_dir.size)));
    }
    i32 panel_count = 0;
    for (View_ID view = get_view_next(app, 0, Access_Always); view != 0;
         view = get_view_next(app, view, Access_Always)){
        panel_count += 1;
    }
    String_Const_u8 counts = push_u8_stringf(scratch, "%d PANEL%s \xC2\xB7 %d FILE%s", panel_count,
                                             panel_count == 1 ? "" : "S", file_count, file_count == 1 ? "" : "S");
    f32 counts_x = max_x - get_string_advance(app, face, counts);
    if (counts_x > x + Min(160.f, get_string_advance(app, face, name)) + gap){
        deck_text(app, face, bar, counts_x, counts, muted);
        max_x = counts_x - gap;
    }
    // Keep the project name when its full path does not fit. Avoid repeating a directory basename.
    b32 same = string_match(string_front_of_path(dir), name);
    String_Const_u8 prefix = same ? string_chop(dir, name.size) : dir;
    f32 name_width = get_string_advance(app, face, name);
    f32 extra = same ? 0.f : gap;
    if (prefix.size && x + get_string_advance(app, face, prefix) + extra + name_width <= max_x){
        x = deck_text(app, face, bar, x, prefix, finalize_color(defcolor_comment, 0)) + extra;
    }
    if (name.size && x + name_width <= max_x){
        deck_text(app, face, bar, x, name, finalize_color(defcolor_text_default, 0));
    }
    draw_set_clip(app, prev_clip);
}

function void
draw_workspace_status(Application_Links *app, View_ID view, Buffer_ID buffer, Face_ID face,
                      Rect_f32 bar, b32 show_cursor_position){
    if (command_deck_chrome()){
        draw_command_deck_status(app, view, buffer, face, bar, show_cursor_position);
        return;
    }
    Scratch_Block scratch(app);
    draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
    draw_rectangle_fcolor(app, Rf32(bar.x0, bar.y0, bar.x1, bar.y0 + 1.f), 0.f,
                          get_panel_margin_color(UIHighlight_None));
    Face_Metrics metrics = get_face_metrics(app, face);
    f32 inset = theme_style_f32(style_bar_text_inset, 0, 16);
    f32 y = bar.y0 + (rect_height(bar) - metrics.line_height)*0.5f;
    FColor base = fcolor_id(defcolor_base);
    Fancy_Line status = {};
    if (show_cursor_position){
        Managed_Scope scope = buffer_get_managed_scope(app, buffer);
        Line_Ending_Kind *eol = scope_attachment(app, scope, buffer_eol_setting, Line_Ending_Kind);
        String_Const_u8 ending = (*eol == LineEndingKind_Binary ? string_u8_litexpr("BIN") :
                                  *eol == LineEndingKind_CRLF ? string_u8_litexpr("CRLF") :
                                  string_u8_litexpr("LF"));
        Buffer_Cursor cursor = view_compute_cursor(app, view, seek_pos(view_get_cursor_pos(app, view)));
        push_fancy_string(scratch, &status, base, ending);
        push_fancy_stringf(scratch, &status, base, "   Ln %lld, Col %lld", cursor.line, cursor.col);
    }
    f32 status_x = Max(bar.x0 + inset, bar.x1 - inset - get_fancy_line_width(app, face, &status));
    draw_fancy_line(app, face, fcolor_zero(), &status, V2f32(status_x, y));

    f32 left_x = bar.x0 + inset;
    if (agent_follow_is_on()){
        FColor follow_color = fcolor_id(defcolor_pop1);
        Fancy_Line follow = {};
        push_fancy_string(scratch, &follow, follow_color, string_u8_litexpr("Follow"));
        f32 width = get_fancy_line_width(app, face, &follow);
        f32 mid_y = bar.y0 + rect_height(bar)*0.5f;
        if (left_x + 12.f + width + inset < status_x){
            draw_rectangle_fcolor(app, Rf32(left_x, mid_y - 3.f, left_x + 6.f, mid_y + 3.f), 3.f, follow_color);
            draw_fancy_line(app, face, fcolor_zero(), &follow, V2f32(left_x + 12.f, y));
            left_x += 12.f + width + inset*2.f;
        }
    }

    // Each running agent: a dot in its color, lit while it is working, and its name.
    for (i32 i = 0; i < AGENT_MAX_SESSIONS; i += 1){
        Agent_Session *session = &agent_sessions[i];
        if (!session->in_use || !session->started){
            continue;
        }
        b32 working = agent_session_is_working(session);
        ARGB_Color dot = agent_cursor_color(agent_session_cursor_kind(session));
        FColor text_color = base;
        if (!working){
            dot = (dot & 0x00FFFFFF) | 0x60000000;
            text_color = fcolor_id(defcolor_ghost_character);
        }
        Fancy_Line agent = {};
        push_fancy_string(scratch, &agent, text_color,
                          SCu8((u8*)session->name, cstring_length(session->name)));
        if (working){
            push_fancy_string(scratch, &agent, text_color, string_u8_litexpr(" working"));
        }
        f32 width = get_fancy_line_width(app, face, &agent);
        f32 mid_y = bar.y0 + rect_height(bar)*0.5f;
        if (left_x + 12.f + width + inset >= status_x){
            break;
        }
        draw_rectangle(app, Rf32(left_x, mid_y - 3.f, left_x + 6.f, mid_y + 3.f), 3.f, dot);
        draw_fancy_line(app, face, fcolor_zero(), &agent, V2f32(left_x + 12.f, y));
        left_x += 12.f + width + inset*2.f;
    }

    if (view == get_active_view(app, Access_Always)){
        Managed_Scope scope = buffer_get_managed_scope(app, buffer);
        Command_Map_ID *map_id = scope_attachment(app, scope, buffer_map_id, Command_Map_ID);
        if (map_id == 0){
            return;
        }
        Command_Trigger_List triggers = map_get_triggers_recursive(scratch, &framework_mapping,
                                                                   *map_id, command_lister);
        Command_Trigger *trigger = triggers.first;
        for (; trigger != 0 && trigger->kind != InputEventKind_KeyStroke; trigger = trigger->next){}
        if (trigger == 0){
            return;
        }
        List_String_Const_u8 keys = {};
        for (i32 i = 0; i < trigger->mods.count; i += 1){
            string_list_pushf(scratch, &keys, "%s+", ArraySafe(key_code_name, trigger->mods.mods[i]));
        }
        string_list_push(scratch, &keys, SCu8(ArraySafe(key_code_name, trigger->sub_code)));
        Fancy_Line commands = {};
        push_fancy_string(scratch, &commands, base, string_u8_litexpr("Commands  "));
        push_fancy_string(scratch, &commands, fcolor_id(defcolor_pop1), string_list_flatten(scratch, keys));
        f32 width = get_fancy_line_width(app, face, &commands);
        if (left_x + width + inset < status_x){
            draw_fancy_line(app, face, fcolor_zero(), &commands, V2f32(left_x, y));
        }
    }
}

function void
draw_query_bar(Application_Links *app, Query_Bar *query_bar, Face_ID face_id, Rect_f32 bar){
    Scratch_Block scratch(app);
    if (workspace_chrome_enabled()){
        draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
        draw_rectangle_fcolor(app, Rf32(bar.x0, bar.y1 - 1.f, bar.x1, bar.y1), 0.f,
                              get_panel_margin_color(UIHighlight_None));
    }
    Fancy_Line list = {};
    push_fancy_string(scratch, &list, fcolor_id(defcolor_pop1)        , query_bar->prompt);
    push_fancy_string(scratch, &list, fcolor_id(defcolor_text_default), query_bar->string);
    Vec2_f32 p = bar.p0 + V2f32(theme_style_f32(style_bar_text_inset, 0, 16), theme_style_f32(style_bar_text_inset, 0, 16));
    draw_fancy_line(app, face_id, fcolor_zero(), &list, p);
}

function void
draw_line_number_margin(Application_Links *app, View_ID view_id, Buffer_ID buffer, Face_ID face_id, Text_Layout_ID text_layout_id, Rect_f32 margin){

    Scratch_Block scratch(app);
    FColor line_color = fcolor_id(defcolor_line_numbers_text);

    Rect_f32 prev_clip = draw_set_clip(app, margin);
    draw_rectangle_fcolor(app, margin, 0.f, fcolor_id(defcolor_line_numbers_back));

    // The command deck: quiet numbers with the cursor line bright and a hairline on the right edge.
    b32 deck = command_deck_chrome();
    i64 cursor_line = 0;
    b32 active = deck && view_id == get_active_view(app, Access_Always);
    FColor current_color = line_color;
    if (deck){
        f32 gap = f32_round32(theme_style_f32(style_line_number_padding, 0, 16)*0.5f);
        draw_rectangle_fcolor(app, Rf32(margin.x1 - gap - 1.f, margin.y0, margin.x1 - gap, margin.y1), 0.f,
                              fcolor_id(defcolor_margin));
        cursor_line = get_line_number_from_pos(app, buffer, view_get_cursor_pos(app, view_id));
        current_color = fcolor_id(active ? defcolor_base : defcolor_pop2);
    }
    // Lines the last build named get a "!" before the number, red for an error and orange for a warning.
    Build_Verdict *verdict = deck ? build_verdict(app) : 0;
    String_Const_u8 file_name = {};
    if (verdict != 0 && verdict->mark_count > 0 && verdict->buffer != buffer){
        file_name = push_buffer_file_name(app, scratch, buffer);
    }
    f32 digit_advance = get_face_metrics(app, face_id).decimal_digit_advance;

    Range_i64 visible_range = text_layout_get_visible_range(app, text_layout_id);
    i64 line_count = buffer_get_line_count(app, buffer);
    i64 line_count_digit_count = digit_count_from_integer(line_count, 10);

    Fancy_String fstring = {};
    u8 *digit_buffer = push_array(scratch, u8, line_count_digit_count);
    String_Const_u8 digit_string = SCu8(digit_buffer, line_count_digit_count);
    for (i32 i = 0; i < line_count_digit_count; i += 1){
        digit_buffer[i] = ' ';
    }

    Buffer_Cursor cursor = view_compute_cursor(app, view_id, seek_pos(visible_range.first));
    i64 line_number = cursor.line;

    Buffer_Cursor cursor_opl = view_compute_cursor(app, view_id, seek_pos(visible_range.one_past_last));
    i64 one_past_last_line_number = cursor_opl.line + 1;

    u8 *small_digit = digit_buffer + line_count_digit_count - 1;
    {
        u8 *ptr = small_digit;
        if (line_number == 0){
            *ptr = '0';
        }
        else{
            for (u64 X = line_number; X > 0; X /= 10){
                *ptr = '0' + (X%10);
                ptr -= 1;
            }
        }
    }

    for (;line_number < one_past_last_line_number &&
         line_number <= line_count;){
        Range_f32 line_y = text_layout_line_on_screen(app, text_layout_id, line_number);
        f32 inset = workspace_chrome_enabled() ? theme_style_f32(style_line_number_padding, 0, 16)*0.5f : 0.f;
        if (deck){
            inset += digit_advance;
        }
        Vec2_f32 p = V2f32(margin.x0 + inset, line_y.min);

        FColor number_color = (deck && line_number == cursor_line) ? current_color : line_color;
        if (active && line_number == cursor_line){
            f32 edge = margin.x1 - f32_round32(theme_style_f32(style_line_number_padding, 0, 16)*0.5f);
            draw_rectangle_fcolor(app, Rf32(edge - 2.f, line_y.min, edge, line_y.max), 0.f, current_color);
        }
        i32 mark = (file_name.size > 0) ? build_mark_for_line(verdict, file_name, line_number) : 0;
        if (line_number == cursor_line && !mark && verdict && verdict->buffer == buffer){
            draw_selection_chevron(app, V2f32(p.x - digit_advance*0.5f, (line_y.min + line_y.max)*0.5f), current_color);
        }
        if (mark != 0){
            number_color = fcolor_id(mark == 1 ? defcolor_special_character : defcolor_base);
            i32 first_digit = 0;
            for (; first_digit < line_count_digit_count && digit_buffer[first_digit] == ' '; first_digit += 1){}
            f32 bang_x = p.x + (first_digit - 1)*digit_advance;
            draw_string_oriented(app, face_id, fcolor_resolve(number_color), string_u8_litexpr("!"),
                                 V2f32(bang_x, p.y), 0, V2f32(1.f, 0.f));
        }
        fill_fancy_string(&fstring, 0, number_color, 0, 0, digit_string);
        draw_fancy_string(app, face_id, fcolor_zero(), &fstring, p);

        line_number += 1;
        {
            u8 *ptr = small_digit;
            for (;;){
                if (ptr < digit_buffer){
                    break;
                }
                if (*ptr == ' '){
                    *ptr = '0';
                }
                if (*ptr == '9'){
                    *ptr = '0';
                    ptr -= 1;
                }
                else{
                    *ptr += 1;
                    break;
                }
            }
        }
    }

    draw_set_clip(app, prev_clip);
}

function void
draw_fps_hud(Application_Links *app, Frame_Info frame_info, Face_ID face_id, Rect_f32 rect){
    Face_Metrics face_metrics = get_face_metrics(app, face_id);
    f32 line_height = face_metrics.line_height;

    local_persist f32 history_literal_dt[fps_history_depth] = {};
    local_persist f32 history_animation_dt[fps_history_depth] = {};
    local_persist i32 history_frame_index[fps_history_depth] = {};

    i32 wrapped_index = frame_info.index%fps_history_depth;
    history_literal_dt[wrapped_index]   = frame_info.literal_dt;
    history_animation_dt[wrapped_index] = frame_info.animation_dt;
    history_frame_index[wrapped_index]  = frame_info.index;

    draw_rectangle_fcolor(app, rect, 0.f, f_black);
    draw_rectangle_outline_fcolor(app, rect, 0.f, 1.f, f_white);

    Vec2_f32 p = rect.p0;

    Scratch_Block scratch(app);

    Range_i32 ranges[2] = {};
    ranges[0].first = wrapped_index;
    ranges[0].one_past_last = -1;
    ranges[1].first = fps_history_depth - 1;
    ranges[1].one_past_last = wrapped_index;
    for (i32 i = 0; i < 2; i += 1){
        Range_i32 r = ranges[i];
        for (i32 j = r.first; j > r.one_past_last; j -= 1, p.y += line_height){
            f32 dts[2];
            dts[0] = history_literal_dt[j];
            dts[1] = history_animation_dt[j];
            i32 frame_index = history_frame_index[j];

            Fancy_Line list = {};
            push_fancy_stringf(scratch, &list, f_pink , "FPS: ");
            push_fancy_stringf(scratch, &list, f_green, "[");
            push_fancy_stringf(scratch, &list, f_white, "%5d", frame_index);
            push_fancy_stringf(scratch, &list, f_green, "]: ");

            for (i32 k = 0; k < 2; k += 1){
                f32 dt = dts[k];
                if (dt == 0.f){
                    push_fancy_stringf(scratch, &list, f_white, "----------");
                }
                else{
                    push_fancy_stringf(scratch, &list, f_white, "%10.6f", dt);
                }
                push_fancy_stringf(scratch, &list, f_green, " | ");
            }

            draw_fancy_line(app, face_id, fcolor_zero(), &list, p);
        }
    }
}

function FColor
get_token_color_cpp(Token token){
    Managed_ID color = defcolor_text_default;
    switch (token.kind){
        case TokenBaseKind_Preprocessor:
        {
            color = defcolor_preproc;
        }break;
        case TokenBaseKind_Keyword:
        {
            color = defcolor_keyword;
        }break;
        case TokenBaseKind_Comment:
        {
            color = defcolor_comment;
        }break;
        case TokenBaseKind_LiteralString:
        {
            color = defcolor_str_constant;
        }break;
        case TokenBaseKind_LiteralInteger:
        {
            color = defcolor_int_constant;
        }break;
        case TokenBaseKind_LiteralFloat:
        {
            color = defcolor_float_constant;
        }break;
    }
    switch (token.sub_kind){
        case TokenCppKind_LiteralTrue:
        case TokenCppKind_LiteralFalse:
        {
            color = defcolor_bool_constant;
        }break;
        case TokenCppKind_LiteralCharacter:
        case TokenCppKind_LiteralCharacterWide:
        case TokenCppKind_LiteralCharacterUTF8:
        case TokenCppKind_LiteralCharacterUTF16:
        case TokenCppKind_LiteralCharacterUTF32:
        {
            color = defcolor_char_constant;
        }break;
        case TokenCppKind_PPIncludeFile:
        {
            color = defcolor_include;
        }break;
    }
    FColor result = fcolor_id(color);
    return(result);
}

function void
draw_cpp_token_colors(Application_Links *app, Text_Layout_ID text_layout_id, Token_Array *array){
    Range_i64 visible_range = text_layout_get_visible_range(app, text_layout_id);
    b32 deck = command_deck_chrome();
    i64 first_index = token_index_from_pos(array, visible_range.first);
    Token_Iterator_Array it = token_iterator_index(0, array, first_index);
    for (;;){
        Token *token = token_it_read(&it);
        if (token->pos >= visible_range.one_past_last){
            break;
        }
        FColor color = get_token_color_cpp(*token);
        if (deck){
            if (token->sub_kind >= TokenCppKind_Void && token->sub_kind <= TokenCppKind_Signed){
                color = fcolor_id(defcolor_text_cycle, 2);
            }
            else if (token->kind == TokenBaseKind_Identifier && token + 1 < array->tokens + array->count &&
                     token[1].sub_kind == TokenCppKind_ParenOp){
                color = fcolor_id(defcolor_pop1);
            }
            else if (token->kind == TokenBaseKind_Operator || token->kind == TokenBaseKind_StatementClose ||
                     token->kind == TokenBaseKind_ScopeOpen || token->kind == TokenBaseKind_ScopeClose ||
                     token->kind == TokenBaseKind_ParentheticalOpen || token->kind == TokenBaseKind_ParentheticalClose){
                color = fcolor_id(defcolor_pop2);
            }
        }
        ARGB_Color argb = fcolor_resolve(color);
        paint_text_color(app, text_layout_id, Ii64_size(token->pos, token->size), argb);
        if (!token_it_inc_all(&it)){
            break;
        }
    }
}

function void
draw_whitespace_highlight(Application_Links *app, Text_Layout_ID text_layout_id, Token_Array *array, f32 roundness){
    Range_i64 visible_range = text_layout_get_visible_range(app, text_layout_id);
    i64 first_index = token_index_from_pos(array, visible_range.first);
    Token_Iterator_Array it = token_iterator_index(0, array, first_index);
    for (;;){
        Token *token = token_it_read(&it);
        if (token->pos >= visible_range.one_past_last){
            break;
        }
        if (token->kind == TokenBaseKind_Whitespace){
            Range_i64 range = Ii64(token);
            draw_character_block(app, text_layout_id, range, roundness,
                                 fcolor_id(defcolor_highlight_white));
        }
        if (!token_it_inc_all(&it)){
            break;
        }
    }
}

function void
draw_whitespace_highlight(Application_Links *app, Buffer_ID buffer, Text_Layout_ID text_layout_id, f32 roundness){
    Range_i64 visible_range = text_layout_get_visible_range(app, text_layout_id);
    for (i64 i = visible_range.first; i < visible_range.one_past_last;){
        u8 c = buffer_get_char(app, buffer, i);
        if (character_is_whitespace(c)){
            i64 s = i;
            i += 1;
            for (; i < visible_range.one_past_last; i += 1){
                c = buffer_get_char(app, buffer, i);
                if (!character_is_whitespace(c)){
                    break;
                }
            }
            Range_i64 range = Ii64(s, i);
            draw_character_block(app, text_layout_id, range, roundness,
                                 fcolor_id(defcolor_highlight_white));
        }
        else{
            i += 1;
        }
    }
}

function void
draw_comment_highlights(Application_Links *app, Buffer_ID buffer, Text_Layout_ID text_layout_id,
                        Token_Array *array, Comment_Highlight_Pair *pairs, i32 pair_count){
    Scratch_Block scratch(app);
    Range_i64 visible_range = text_layout_get_visible_range(app, text_layout_id);
    i64 first_index = token_index_from_pos(array, visible_range.first);
    Token_Iterator_Array it = token_iterator_index(buffer, array, first_index);
    for (;;){
        Temp_Memory_Block temp(scratch);
        Token *token = token_it_read(&it);
        if (token->pos >= visible_range.one_past_last){
            break;
        }
        String_Const_u8 tail = {};
        if (token_it_check_and_get_lexeme(app, scratch, &it, TokenBaseKind_Comment, &tail)){
            for (i64 index = token->pos;
                 tail.size > 0;
                 tail = string_skip(tail, 1), index += 1){
                Comment_Highlight_Pair *pair = pairs;
                for (i32 i = 0; i < pair_count; i += 1, pair += 1){
                    u64 needle_size = pair->needle.size;
                    if (needle_size == 0){
                        continue;
                    }
                    String_Const_u8 prefix = string_prefix(tail, needle_size);
                    if (string_match(prefix, pair->needle)){
                        Range_i64 range = Ii64_size(index, needle_size);
                        paint_text_color(app, text_layout_id, range, pair->color);
                        tail = string_skip(tail, needle_size - 1);
                        index += needle_size - 1;
                        break;
                    }
                }
            }
        }
        if (!token_it_inc_non_whitespace(&it)){
            break;
        }
    }
}

function Range_i64_Array
get_enclosure_ranges(Application_Links *app, Arena *arena, Buffer_ID buffer, i64 pos, u32 flags){
    Range_i64_Array array = {};
    i32 max = 100;
    array.ranges = push_array(arena, Range_i64, max);
    for (;;){
        Range_i64 range = {};
        if (find_surrounding_nest(app, buffer, pos, flags, &range)){
            array.ranges[array.count] = range;
            array.count += 1;
            pos = range.first;
            if (array.count >= max){
                break;
            }
        }
        else{
            break;
        }
    }
    return(array);
}

function void
draw_enclosures(Application_Links *app, Text_Layout_ID text_layout_id, Buffer_ID buffer,
                i64 pos, u32 flags, Range_Highlight_Kind kind,
                ARGB_Color *back_colors, i32 back_count,
                ARGB_Color *fore_colors, i32 fore_count){
    Scratch_Block scratch(app);
    Range_i64_Array ranges = get_enclosure_ranges(app, scratch, buffer, pos, flags);

    i32 color_index = 0;
    for (i32 i = ranges.count - 1; i >= 0; i -= 1){
        Range_i64 range = ranges.ranges[i];
        if (kind == RangeHighlightKind_LineHighlight){
            Range_i64 r[2] = {};
            if (i > 0){
                Range_i64 inner_range = ranges.ranges[i - 1];
                Range_i64 lines = get_line_range_from_pos_range(app, buffer, range);
                Range_i64 inner_lines = get_line_range_from_pos_range(app, buffer, inner_range);
                inner_lines.min = clamp_bot(lines.min, inner_lines.min);
                inner_lines.max = clamp_top(inner_lines.max, lines.max);
                inner_lines.min -= 1;
                inner_lines.max += 1;
                if (lines.min <= inner_lines.min){
                    r[0] = Ii64(lines.min, inner_lines.min);
                }
                if (inner_lines.max <= lines.max){
                    r[1] = Ii64(inner_lines.max, lines.max);
                }
            }
            else{
                r[0] = get_line_range_from_pos_range(app, buffer, range);
            }
            for (i32 j = 0; j < 2; j += 1){
                if (r[j].min == 0){
                    continue;
                }
                Range_i64 line_range = r[j];
                if (back_colors != 0){
                    i32 back_index = color_index%back_count;
                    draw_line_highlight(app, text_layout_id, line_range, back_colors[back_index]);
                }
                if (fore_colors != 0){
                    i32 fore_index = color_index%fore_count;
                    Range_i64 pos_range = get_pos_range_from_line_range(app, buffer, line_range);
                    paint_text_color(app, text_layout_id, pos_range, fore_colors[fore_index]);
                }
            }
        }
        else{
            if (back_colors != 0){
                i32 back_index = color_index%back_count;
                draw_character_block(app, text_layout_id, range.min, 0.f, back_colors[back_index]);
                draw_character_block(app, text_layout_id, range.max - 1, 0.f, back_colors[back_index]);
            }
            if (fore_colors != 0){
                i32 fore_index = color_index%fore_count;
                paint_text_color_pos(app, text_layout_id, range.min, fore_colors[fore_index]);
                paint_text_color_pos(app, text_layout_id, range.max - 1, fore_colors[fore_index]);
            }
        }
        color_index += 1;
    }
}

function void
draw_scope_highlight(Application_Links *app, Buffer_ID buffer, Text_Layout_ID text_layout_id,
                     i64 pos, ARGB_Color *colors, i32 color_count){
    draw_enclosures(app, text_layout_id, buffer,
                    pos, FindNest_Scope, RangeHighlightKind_LineHighlight,
                    colors, color_count, 0, 0);
}

function void
draw_paren_highlight(Application_Links *app, Buffer_ID buffer, Text_Layout_ID text_layout_id,
                     i64 pos, ARGB_Color *colors, i32 color_count){
    Token_Array token_array = get_token_array_from_buffer(app, buffer);
    if (token_array.tokens != 0){
        Token_Iterator_Array it = token_iterator_pos(0, &token_array, pos);
        Token *token = token_it_read(&it);
        if (token != 0 && token->kind == TokenBaseKind_ParentheticalOpen){
            pos = token->pos + token->size;
        }
        else{
            if (token_it_dec_all(&it)){
                token = token_it_read(&it);
                if (token->kind == TokenBaseKind_ParentheticalClose &&
                    pos == token->pos + token->size){
                    pos = token->pos;
                }
            }
        }
    }
    draw_enclosures(app, text_layout_id, buffer,
                    pos, FindNest_Paren, RangeHighlightKind_CharacterHighlight,
                    0, 0, colors, color_count);
}

function void
draw_jump_highlights(Application_Links *app, Buffer_ID buffer, Text_Layout_ID text_layout_id,
                     Buffer_ID jump_buffer, FColor line_color){
    Scratch_Block scratch(app);
    if (jump_buffer != 0){
        Managed_Scope scopes[2];
        scopes[0] = buffer_get_managed_scope(app, jump_buffer);
        scopes[1] = buffer_get_managed_scope(app, buffer);
        Managed_Scope comp_scope = get_managed_scope_with_multiple_dependencies(app, scopes, ArrayCount(scopes));
        Managed_Object *markers_object = scope_attachment(app, comp_scope, sticky_jump_marker_handle, Managed_Object);

        i32 count = managed_object_get_item_count(app, *markers_object);
        Marker *markers = push_array(scratch, Marker, count);
        managed_object_load_data(app, *markers_object, 0, count, markers);
        for (i32 i = 0; i < count; i += 1){
            i64 line_number = get_line_number_from_pos(app, buffer, markers[i].pos);
            draw_line_highlight(app, text_layout_id, line_number, line_color);
        }
    }
}

function b32
draw_highlight_range(Application_Links *app, View_ID view_id,
                     Buffer_ID buffer, Text_Layout_ID text_layout_id,
                     f32 roundness){
    b32 has_highlight_range = false;
    Managed_Scope scope = view_get_managed_scope(app, view_id);
    Buffer_ID *highlight_buffer = scope_attachment(app, scope, view_highlight_buffer, Buffer_ID);
    if (*highlight_buffer != 0){
        if (*highlight_buffer != buffer){
            view_disable_highlight_range(app, view_id);
        }
        else{
            has_highlight_range = true;
            Managed_Object *highlight = scope_attachment(app, scope, view_highlight_range, Managed_Object);
            Marker marker_range[2];
            if (managed_object_load_data(app, *highlight, 0, 2, marker_range)){
                Range_i64 range = Ii64(marker_range[0].pos, marker_range[1].pos);
                draw_character_block(app, text_layout_id, range, roundness,
                                     fcolor_id(defcolor_highlight));
                paint_text_color_fcolor(app, text_layout_id, range,
                                        fcolor_id(defcolor_at_highlight));
            }
        }
    }
    return(has_highlight_range);
}

function i32
default_cursor_sub_id(void){
    i32 result = 0;
    if (global_keyboard_macro_is_recording){
        result = 1;
    }
    return(result);
}

function void
draw_agent_cursor_sprite(Application_Links *app, Rect_f32 cell, i32 kind){
    f32 line_h = cell.y1 - cell.y0;
    f32 p = (f32)Max(1, (i32)(line_h/5.f));
    f32 x = cell.x0;
    f32 y = cell.y0 + (line_h - 5.f*p)*0.5f;
    local_persist const char *const claude_rows[5] = {
        ".#######.",
        ".#o###o#.",
        "#########",
        ".#######.",
        ".#.#.#.#.",
    };
    local_persist const char *const codex_rows[5] = {
        ".........",
        "..#......",
        "...#.....",
        "..#..###.",
        ".........",
    };
    const char *const *rows = claude_rows;
    ARGB_Color body = 0xFFD97757;
    ARGB_Color dark = 0xFF2B1A14;
    if (kind == AgentCursor_Codex){
        rows = codex_rows;
        body = 0xFFE6E8F2;
        dark = 0xFF1B1D2B;
        Rect_f32 blob = Rf32(x, y - p*0.5f, x + 9.f*p, y + 5.5f*p);
        draw_rectangle(app, blob, 2.f*p, body);
    }
    for (i32 r = 0; r < 5; r += 1){
        for (i32 c = 0; c < 9; c += 1){
            char ch = rows[r][c];
            if (ch == '.'){
                continue;
            }
            ARGB_Color color = body;
            if (ch == 'o' || kind == AgentCursor_Codex){
                color = dark;
            }
            draw_rectangle(app, Rf32(x + c*p, y + r*p, x + (c + 1)*p, y + (r + 1)*p), 0.f, color);
        }
    }
}

// While follow mode plays an agent's edit: the text it deleted, shrinking from
// the end, then the agent's cursor and a tag with its name.
function void
draw_agent_typing_overlay(Application_Links *app, View_ID view, Buffer_ID buffer,
                          Text_Layout_ID layout, Face_ID face){
    if (!agent_typing.active || agent_typing.view != view || agent_typing.buffer != buffer){
        return;
    }
    Scratch_Block scratch(app);
    Face_Metrics metrics = get_face_metrics(app, face);
    f32 line_h = metrics.line_height;
    Rect_f32 region = text_layout_region(app, layout);
    i64 cursor_pos = view_get_cursor_pos(app, view);
    Rect_f32 cell = text_layout_character_on_screen(app, layout, cursor_pos);
    b32 cell_visible = (rect_height(cell) > 0.f);

    String_Const_u8 ghost = {};
    i64 ghost_pos = 0;
    if (agent_typing_ghost(buffer, &ghost, &ghost_pos)){
        Rect_f32 at = text_layout_character_on_screen(app, layout, ghost_pos);
        if (rect_height(at) > 0.f){
            ARGB_Color back = finalize_color(defcolor_back, 0) | 0xFF000000;
            ARGB_Color tint = 0x40E05A5A;
            ARGB_Color ink = 0xFFE88A8A;
            f32 x = at.x0;
            f32 y = at.y0;
            String_Const_u8 rest = ghost;
            for (;;){
                u64 newline = string_find_first(rest, '\n');
                String_Const_u8 line = string_prefix(rest, newline);
                List_String_Const_u8 parts = {};
                for (u64 i = 0; i < line.size; i += 1){
                    if (line.str[i] == '\t'){
                        string_list_push(scratch, &parts, string_u8_litexpr("    "));
                    }
                    else if (line.str[i] != '\r'){
                        string_list_push(scratch, &parts, SCu8(line.str + i, 1));
                    }
                }
                String_Const_u8 shown = string_list_flatten(scratch, parts);
                f32 width = get_string_advance(app, face, shown);
                // Each row of the deleted text covers the whole row: the text that
                // takes its place shows once the agent has erased it.
                Rect_f32 row = Rf32(x, y, region.x1, y + line_h);
                Rect_f32 box = Rf32(x, y, x + Max(width, 2.f), y + line_h);
                draw_rectangle(app, row, 0.f, back);
                draw_rectangle(app, box, 0.f, tint);
                if (shown.size > 0){
                    draw_string_oriented(app, face, ink, shown, V2f32(x, y), 0, V2f32(1.f, 0.f));
                    f32 mid = y + line_h*0.55f;
                    draw_rectangle(app, Rf32(x, mid, x + width, mid + 1.f), 0.f, ink);
                }
                if (newline >= rest.size){
                    cell = Rf32(x + width, y, x + width + rect_width(at), y + line_h);
                    cell_visible = true;
                    break;
                }
                rest = string_skip(rest, newline + 1);
                x = region.x0;
                y += line_h;
                if (y >= region.y1){
                    break;
                }
            }
        }
    }

    if (!cell_visible){
        return;
    }
    f32 cursor_right = cell.x1;
    if (agent_typing.kind == AgentCursor_Claude || agent_typing.kind == AgentCursor_Codex){
        draw_agent_cursor_sprite(app, cell, agent_typing.kind);
        f32 p = (f32)Max(1, (i32)(line_h/5.f));
        cursor_right = cell.x0 + 9.f*p;
    }

    // The tag goes on the cursor's line, right of the cursor, where the text has
    // not appeared yet, so it does not cover what the agent just typed.
    String_Const_u8 name = SCu8((u8*)agent_typing.agent_name, cstring_length(agent_typing.agent_name));
    if (name.size > 0){
        f32 pad = 4.f;
        f32 width = get_string_advance(app, face, name) + pad*2.f;
        f32 x = cursor_right + 6.f;
        f32 y = cell.y0;
        if (x + width > region.x1){
            // No room on the right: put it on the line above.
            x = Max(region.x0, region.x1 - width);
            y = cell.y0 - line_h - 2.f;
            if (y < region.y0){
                y = cell.y1 + 2.f;
            }
        }
        Rect_f32 tag = Rf32(x, y, x + width, y + line_h);
        draw_rectangle(app, tag, line_h*0.3f, agent_cursor_color(agent_typing.kind));
        draw_string_oriented(app, face, 0xFF1B1D2B, name, V2f32(x + pad, y), 0, V2f32(1.f, 0.f));
    }
}

function void
draw_original_5ed_style_cursor_mark_highlight(Application_Links *app, View_ID view_id, b32 is_active_view,
                                                 Buffer_ID buffer, Text_Layout_ID text_layout_id,
                                                 f32 roundness, f32 outline_thickness){
    b32 has_highlight_range = draw_highlight_range(app, view_id, buffer, text_layout_id, roundness);
    if (!has_highlight_range){
        i32 cursor_sub_id = default_cursor_sub_id();

        i64 cursor_pos = view_get_cursor_pos(app, view_id);
        i64 mark_pos = view_get_mark_pos(app, view_id);
        b32 show_mark = view_mark_is_set(app, view_id);
        b32 agent_typing_here = (agent_typing.active && agent_typing.view == view_id &&
                                 agent_typing.buffer == buffer &&
                                 (agent_typing.kind == AgentCursor_Claude || agent_typing.kind == AgentCursor_Codex));
        if (agent_typing_here){
            // draw_agent_typing_overlay draws the agent's cursor over the text,
            // in the panel it types in whether or not that panel has the focus.
        }
        else if (is_active_view){
            draw_character_cursor(app, view_id, text_layout_id, cursor_pos, roundness,
                                  fcolor_id(defcolor_cursor, cursor_sub_id));
            if (theme_style(style_cursor_shape, 0, 2, 0) == 0){
                paint_text_color_pos(app, text_layout_id, cursor_pos,
                                     fcolor_id(defcolor_at_cursor));
            }
            if (show_mark){
                draw_character_wire_frame(app, text_layout_id, mark_pos,
                                          roundness, outline_thickness,
                                          fcolor_id(defcolor_mark));
            }
        }
        else{
            if (show_mark){
                draw_character_wire_frame(app, text_layout_id, mark_pos,
                                          roundness, outline_thickness,
                                          fcolor_id(defcolor_mark));
            }
            draw_character_wire_frame(app, text_layout_id, cursor_pos,
                                      roundness, outline_thickness,
                                      fcolor_id(defcolor_cursor, cursor_sub_id));
        }
    }
}

function void
draw_notepad_style_cursor_highlight(Application_Links *app, View_ID view_id,
                                    Buffer_ID buffer, Text_Layout_ID text_layout_id,
                                    f32 roundness){
    b32 has_highlight_range = draw_highlight_range(app, view_id, buffer, text_layout_id, roundness);
    if (!has_highlight_range){
        i32 cursor_sub_id = default_cursor_sub_id();
        i64 cursor_pos = view_get_cursor_pos(app, view_id);
        i64 mark_pos = view_get_mark_pos(app, view_id);
        if (cursor_pos != mark_pos){
            Range_i64 range = Ii64(cursor_pos, mark_pos);
            draw_character_block(app, text_layout_id, range, roundness, fcolor_id(defcolor_highlight));
            paint_text_color_fcolor(app, text_layout_id, range, fcolor_id(defcolor_at_highlight));
        }
        draw_character_i_bar(app, text_layout_id, cursor_pos, fcolor_id(defcolor_cursor, cursor_sub_id));
    }
}

function Rect_f32
get_contained_box_near_point(Rect_f32 container, Vec2_f32 p, Vec2_f32 box_dims){
    Vec2_f32 container_dims = rect_dim(container);
    box_dims.x = clamp_top(box_dims.x, container_dims.x);
    box_dims.y = clamp_top(box_dims.y, container_dims.y);
    Vec2_f32 q = p + V2f32(-20.f, 22.f);
    if (q.x + box_dims.x > container.x1){
        q.x = container.x1 - box_dims.x;
    }
    if (q.y + box_dims.y > container.y1){
        q.y = p.y - box_dims.y - 2.f;
        if (q.y < container.y0){
            q.y = (container.y0 + container.y1 - box_dims.y)*0.5f;
        }
    }
    return(Rf32_xy_wh(q, box_dims));
}

function Rect_f32
draw_drop_down(Application_Links *app, Face_ID face, Fancy_Block *block,
               Vec2_f32 p, Rect_f32 region, f32 x_padding, f32 x_half_padding,
               FColor outline_color, FColor back_color){
    Rect_f32 box = Rf32(p, p);
    if (block->line_count > 0){
        Vec2_f32 dims = get_fancy_block_dim(app, face, block);
        dims += V2f32(x_padding, 4.f);
        box = get_contained_box_near_point(region, p, dims);
        box.x0 = f32_round32(box.x0);
        box.y0 = f32_round32(box.y0);
        box.x1 = f32_round32(box.x1);
        box.y1 = f32_round32(box.y1);
        Rect_f32 prev_clip = draw_set_clip(app, box);
        draw_rectangle_fcolor(app, box, 0.f, back_color);
        draw_margin(app, box, rect_inner(box, 1.f), outline_color);
        draw_fancy_block(app, face, fcolor_zero(), block,
                         box.p0 + V2f32(x_half_padding, 2.f));
        draw_set_clip(app, prev_clip);
    }
    return(box);
}
