function f32
lister_get_text_field_height(f32 line_height){
    return(line_height + (workspace_chrome_enabled() ? 22.f : 0.f));
}

function f32
lister_get_block_height(f32 line_height){
    return(line_height*2 + (workspace_chrome_enabled() ? 8.f : 0.f));
}

function Rect_f32_Pair
lister_get_top_level_layout(Rect_f32 rect, f32 text_field_height, f32 rows_height){
    if (workspace_chrome_enabled()){
        f32 inset = Min(16.f, rect_width(rect)*0.05f);
        f32 extra = Max(0.f, rect_width(rect) - 640.f)*0.5f;
        rect.x0 += Max(inset, extra);
        rect.x1 -= Max(inset, extra);
        rect.y0 += Min(48.f, rect_height(rect)*0.1f);
        rect.y1 = Min(rect.y1, rect.y0 + text_field_height + Min(440.f, rows_height));
    }
    return(rect_split_top_bottom(rect, text_field_height));
}

function void
default_render_view(Application_Links *app, Frame_Info frame_info, View_ID view, b32 hide_file_bar);

function b32
lister_shows_file_bar(Application_Links *app, View_ID view){
    b64 showing_file_bar = false;
    return(view_get_setting(app, view, ViewSetting_ShowFileBar, &showing_file_bar) &&
           showing_file_bar && !def_get_config_b32(vars_save_string_lit("hide_file_bar_in_ui")));
}

function Lister*
view_get_lister(Application_Links *app, View_ID view){
    Managed_Scope scope = view_get_managed_scope(app, view);
    Lister **ptr = scope_attachment(app, scope, view_lister_loc, Lister*);
    Lister *result = 0;
    if (ptr != 0){
        result = *ptr;
    }
    return(result);
}

function Lister*
view_set_lister(Application_Links *app, View_ID view, Lister *lister){
    Managed_Scope scope = view_get_managed_scope(app, view);
    Lister **ptr = scope_attachment(app, scope, view_lister_loc, Lister*);
    Lister *result = 0;
    if (ptr != 0){
        result = *ptr;
        *ptr = lister;
    }
    return(result);
}

function Lister_Prev_Current
begin_lister(Application_Links *app, Arena *arena){
    Lister_Prev_Current result = {};
    Lister *lister = push_array_zero(arena, Lister, 1);
    lister->arena = arena;
    lister->query = Su8(lister->query_space, 0, sizeof(lister->query_space));
    lister->text_field = Su8(lister->text_field_space, 0, sizeof(lister->text_field_space));
    lister->key_string = Su8(lister->key_string_space, 0, sizeof(lister->key_string_space));
    View_ID view = get_this_ctx_view(app, Access_Always);
    result.prev = view_set_lister(app, view, lister);
    result.current = lister;
    lister->restore_all_point = begin_temp(lister->arena);
    View_Context ctx = view_current_context(app, view);
    lister->mapping = ctx.mapping;
    lister->map = mapping_get_map(ctx.mapping, ctx.map_id);
    return(result);
}

Lister_Block::Lister_Block(Application_Links *a, Arena *arena){
    Lister_Prev_Current new_lister = begin_lister(a, arena);
    this->app = a;
    this->lister = new_lister;
}

Lister_Block::~Lister_Block(){
    View_ID view = get_this_ctx_view(app, Access_Always);
    view_set_lister(this->app, view, this->lister.prev);
}

Lister_Block::operator Lister *(){
    return(this->lister.current);
}

function void
lister_set_string(String_Const_u8 string, String_u8 *target){
    target->size = 0;
    string_append(target, string);
}
function void
lister_append_string(String_Const_u8 string, String_u8 *target){
    string_append(target, string);
}

function void
lister_set_query(Lister *lister, String_Const_u8 string){
    lister_set_string(string, &lister->query);
}
function void
lister_set_query(Lister *lister, const char *string){
    lister_set_string(SCu8(string), &lister->query);
}
function void
lister_set_text_field(Lister *lister, String_Const_u8 string){
    lister_set_string(string, &lister->text_field);
}
function void
lister_set_key(Lister *lister, String_Const_u8 string){
    lister_set_string(string, &lister->key_string);
}

function void
lister_append_text_field(Lister *lister, String_Const_u8 string){
    lister_append_string(string, &lister->text_field);
}
function void
lister_append_key(Lister *lister, String_Const_u8 string){
    lister_append_string(string, &lister->key_string);
}

function void
lister_set_handlers(Lister *lister, Lister_Handlers *handlers){
    block_copy_struct(&lister->handlers, handlers);
}

function void
lister_zero_scroll(Lister *lister){
    block_zero_struct(&lister->scroll);
}

function Rect_f32
deck_rect_clip(Rect_f32 a, Rect_f32 b){
    Rect_f32 r = Rf32(Max(a.x0, b.x0), Max(a.y0, b.y0), Min(a.x1, b.x1), Min(a.y1, b.y1));
    r.x1 = Max(r.x0, r.x1);
    r.y1 = Max(r.y0, r.y1);
    return(r);
}

// A frame as a filled shape with another colour inside it, as draw_tag draws its frame: the renderer's thin outlines
// lose their straight edges to antialiasing.
function void
draw_deck_frame(Application_Links *app, Rect_f32 rect, f32 roundness, f32 border, ARGB_Color color, ARGB_Color inside){
    draw_rectangle(app, rect, roundness, color);
    draw_rectangle(app, rect_inner(rect, border), Max(0.f, roundness - border), inside);
}

// Use the same low-contrast keycaps here and in the window's shortcut strip.
function void
draw_deck_keycap(Application_Links *app, Face_ID face, Rect_f32 row, f32 x, String_Const_u8 text, ARGB_Color ink){
    Tag_Layout layout = tag_layout(app, face, text, Tag_Thin);
    f32 y = f32_round32((row.y0 + row.y1 - layout.size.y)*0.5f);
    Rect_f32 rect = Rf32_xy_wh(V2f32(x, y), layout.size);
    draw_deck_frame(app, rect, layout.roundness, layout.border, finalize_color(defcolor_margin_hover, 0),
                    finalize_color(defcolor_bar, 0));
    deck_text(app, face, rect, x + layout.border + layout.pad.x, text, ink);
}

// Layout and mouse lookup share the same row height and bounds, including the command help area.
struct Lister_Deck_Layout{
    Rect_f32 file_bar;
    Rect_f32 status_bar;
    Rect_f32 field;
    Rect_f32 help;
    String_Const_u8 help_lines[8];
    i32 help_count;
    b32 more_help;
    Rect_f32 list;
    f32 block_height;
};

function Lister_Deck_Layout
lister_deck_layout(Application_Links *app, View_ID view, Lister *lister){
    Lister_Deck_Layout result = {};
    Rect_f32 region = rect_inner(view_get_screen_rect(app, view), theme_style_f32(style_panel_border, 0, 16));
    Face_ID face_id = get_face_id(app, 0);
    f32 code_height = get_face_metrics(app, face_id).line_height;
    f32 ui_height = ui_line_height(app, face_id);
    if (lister_shows_file_bar(app, view)){
        Rect_f32_Pair pair = layout_file_bar_on_top(region, ui_height);
        result.file_bar = pair.min;
        region = pair.max;
        pair = layout_workspace_status(region, ui_height);
        result.status_bar = pair.max;
        region = pair.min;
    }
    f32 field_height = Max(code_height, ui_height) + 34.f;
    Rect_f32_Pair pair = rect_split_top_bottom(region, Min(field_height, rect_height(region)));
    result.field = pair.min;
    region = pair.max;
    result.block_height = code_height + ui_height + 10.f;
    if (lister->show_theme_swatches || lister->show_command_help){
        result.block_height = Max(code_height, ui_height) + 14.f;
    }
    if (lister->show_command_help && rect_height(region) >= result.block_height*5.f + ui_height*3.f + 20.f){
        // Wrap the selected command at word boundaries. Always keep at least four results in view.
        f32 width = rect_width(region) - 2.f*theme_style_f32(style_bar_text_inset, 0, 16);
        f32 limit = rect_height(region) - 4.f*result.block_height - 32.f;
        String_Const_u8 rest = lister->highlighted_node ? lister->highlighted_node->status : SCu8();
        while (rest.size && result.help_count < ArrayCount(result.help_lines) &&
               (result.help_count + 2)*ui_height <= limit){
            u64 end = 0;
            for (u64 i = 1; i <= rest.size; i += 1){
                if (i == rest.size || rest.str[i] == ' '){
                    if (end && get_string_advance(app, ui_face(face_id), string_prefix(rest, i)) > width){
                        break;
                    }
                    end = i;
                }
            }
            result.help_lines[result.help_count++] = string_prefix(rest, end);
            rest = string_skip_chop_whitespace(string_skip(rest, end));
        }
        result.more_help = rest.size > 0;
        pair = rect_split_top_bottom_neg(region, ui_height*(1 + Max(2, result.help_count)) + 20.f);
        result.help = pair.max;
        region = pair.min;
    }
    else if (lister->show_command_help){
        result.block_height = code_height + ui_height + 10.f;
    }
    result.list = rect_inner(region, clamp(0.f, Min(rect_width(region), rect_height(region))*0.5f, 6.f));
    return(result);
}

// The item's text with the parts the query matched in the match colour, in the order the filter finds them.
function void
lister_push_matched_text(Arena *arena, Fancy_Line *line, String_Const_u8 text, String_Const_u8 key,
                         ARGB_Color ink, ARGB_Color match_ink){
    u64 at = 0;
    u64 start = 0;
    while (start < key.size){
        u64 end = start;
        for (; end < key.size && key.str[end] != '*' && key.str[end] != '_' && key.str[end] != ' '; end += 1){}
        String_Const_u8 part = SCu8(key.str + start, end - start);
        start = end + 1;
        if (part.size == 0){
            continue;
        }
        u64 found = at + string_find_first(string_skip(text, at), part, StringMatch_CaseInsensitive);
        if (found >= text.size){
            break;
        }
        if (found > at){
            push_fancy_string(arena, line, fcolor_argb(ink), SCu8(text.str + at, found - at));
        }
        push_fancy_string(arena, line, fcolor_argb(match_ink), SCu8(text.str + found, part.size));
        at = found + part.size;
    }
    if (at < text.size){
        push_fancy_string(arena, line, fcolor_argb(ink), string_skip(text, at));
    }
}

function String_Const_u8
lister_deck_title(Arena *arena, Lister *lister){
    String_Const_u8 title = string_skip_chop_whitespace(lister->query.string);
    while (title.size > 0 && (title.str[title.size - 1] == ':' || character_is_whitespace(title.str[title.size - 1]))){
        title.size -= 1;
    }
    if (title.size == 0){
        title = string_u8_litexpr("List");
    }
    return(string_mod_upper(push_string_copy(arena, title)));
}

function void
lister_deck_draw_chrome(Application_Links *app, Lister *lister, Face_ID code_face, Lister_Deck_Layout *layout){
    Scratch_Block scratch(app);
    Face_ID face = ui_face(code_face);
    f32 ui_height = get_face_metrics(app, face).line_height;
    ARGB_Color amber = fcolor_resolve(fcolor_id(defcolor_base));
    ARGB_Color orange = fcolor_resolve(fcolor_id(defcolor_pop2));
    ARGB_Color green = fcolor_resolve(fcolor_id(defcolor_text_default));
    ARGB_Color ground = fcolor_resolve(fcolor_id(defcolor_back));
    ARGB_Color hair = argb_with_alpha(amber, 0.3f);
    f32 inset = theme_style_f32(style_bar_text_inset, 0, 16);
    String_Const_u8 title = lister_deck_title(scratch, lister);
    b32 has_bar = rect_height(layout->file_bar) > 0.f;

    if (has_bar){
        Rect_f32 bar = layout->file_bar;
        draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
        draw_rectangle(app, Rf32(bar.x0, bar.y1 - 1.f, bar.x1, bar.y1), 0.f, hair);
        Rect_f32 prev_clip = draw_set_clip(app, bar);
        f32 text_y = f32_round32(bar.y0 + (rect_height(bar) - ui_height)*0.5f);
        String_Const_u8 matches = push_u8_stringf(scratch, "%d MATCH%s", lister->filtered.count,
                                                  lister->filtered.count == 1 ? "" : "ES");
        f32 right = bar.x1 - inset - get_string_advance(app, face, matches);
        draw_string_oriented(app, face, green, matches, V2f32(right, text_y), 0, V2f32(1.f, 0.f));
        Rect_f32 tag = draw_tag_in_bar(app, face, bar, bar.x0 + inset, title, amber, Tag_Filled);
        String_Const_u8 label = push_u8_stringf(scratch, "%d ITEM%s \xC2\xB7 TYPE TO FILTER", lister->options.count,
                                                lister->options.count == 1 ? "" : "S");
        f32 x = tag.x1 + inset;
        if (x + get_string_advance(app, face, label) + inset <= right){
            draw_string_oriented(app, face, orange, label, V2f32(x, text_y), 0, V2f32(1.f, 0.f));
        }
        draw_set_clip(app, prev_clip);

        bar = layout->status_bar;
        draw_rectangle_fcolor(app, bar, 0.f, fcolor_id(defcolor_bar));
        draw_rectangle(app, Rf32(bar.x0, bar.y0, bar.x1, bar.y0 + 1.f), 0.f, hair);
        prev_clip = draw_set_clip(app, bar);
        f32 next = draw_status_segment(app, face, bar, bar.x0, bar.x1, string_u8_litexpr("LISTER"), ground, green, 0,
                                       hair);
        if (next > 0.f && lister->filtered.count > 0){
            String_Const_u8 where = push_u8_stringf(scratch, "%d OF %d", lister->item_index + 1,
                                                    lister->filtered.count);
            draw_status_segment(app, face, bar, next, bar.x1, where, green, 0, 0, hair);
        }
        draw_set_clip(app, prev_clip);
    }

    Rect_f32 field = layout->field;
    Rect_f32 prev_clip = draw_set_clip(app, field);
    draw_rectangle_fcolor(app, field, 0.f, fcolor_id(defcolor_bar));
    f32 x0 = field.x0 + inset;
    f32 x1 = field.x1 - inset;
    Face_Metrics code_metrics = get_face_metrics(app, code_face);
    ARGB_Color mint = finalize_color(defcolor_pop1, 0);
    if (!has_bar){
        f32 width = get_string_advance(app, face, title);
        if (x0 + width + 60.f < x1){
            x0 = deck_text(app, face, field, x0, title, amber) + 12.f;
        }
        String_Const_u8 count = push_u8_stringf(scratch, "%d / %d", lister->filtered.count, lister->options.count);
        f32 start = x1 - get_string_advance(app, face, count);
        if (start > x0 + 144.f){
            deck_text(app, face, field, start, count, orange);
            x1 = start - 12.f;
        }
    }
    Rect_f32 frame = Rf32(x0, field.y0 + 10.f, Max(x0 + 20.f, x1), Max(field.y0 + 12.f, field.y1 - 10.f));
    draw_deck_frame(app, frame, 4.f, 1.f, mint, ground);
    Rect_f32 text_rect = rect_inner(frame, 6.f);
    if (rect_width(frame) > 80.f){
        const char *search[] = {" ###   ", "#   #  ", "#   #  ", "#   #  ", " ###   ", "    #  ", "     # "};
        text_rect.x0 = deck_symbol(app, face, frame, frame.x0 + 10.f, search, mint) + 8.f;
    }
    draw_set_clip(app, deck_rect_clip(text_rect, field));
    String_Const_u8 typed = lister->text_field.string;
    f32 caret_w = Max(2.f, code_metrics.normal_advance);
    f32 width = get_string_advance(app, code_face, typed) + caret_w;
    f32 text_x = text_rect.x0;
    if (width > rect_width(text_rect)){
        text_x -= width - rect_width(text_rect);
    }
    f32 text_y = f32_round32((frame.y0 + frame.y1)*0.5f - code_metrics.line_height*0.5f);
    f32 caret_x = draw_string_oriented(app, code_face, green, typed, V2f32(text_x, text_y), 0, V2f32(1.f, 0.f)).x;
    draw_rectangle(app, Rf32(caret_x + 1.f, text_y, caret_x + 1.f + caret_w, text_y + code_metrics.line_height), 0.f,
                   amber);
    draw_set_clip(app, prev_clip);

    // The help area stays outside the scrolling results and the clickable rows.
    Rect_f32 help = layout->help;
    if (rect_height(help) > 0.f && lister->highlighted_node){
        prev_clip = draw_set_clip(app, help);
        draw_rectangle_fcolor(app, help, 0.f, fcolor_id(defcolor_bar));
        draw_rectangle_fcolor(app, Rf32(help.x0, help.y0, help.x1, help.y0 + 1.f), 0.f, fcolor_id(defcolor_margin));
        String_Const_u8 name = lister->highlighted_node->string;
        f32 y = help.y0 + 10.f;
        draw_string_oriented(app, face, mint, name, V2f32(help.x0 + inset, y), 0, V2f32(1.f, 0.f));
        for (i32 i = 0; i < layout->help_count; i += 1){
            String_Const_u8 line = layout->help_lines[i];
            if (layout->more_help && i + 1 == layout->help_count){
                line = push_u8_stringf(scratch, "%.*s...", string_expand(line));
            }
            y += ui_height;
            draw_string_oriented(app, face, orange, line, V2f32(help.x0 + inset, y), 0, V2f32(1.f, 0.f));
        }
        draw_set_clip(app, prev_clip);
    }
}

function void
lister_deck_draw_row(Application_Links *app, Lister *lister, Lister_Node *node, Face_ID code_face, Rect_f32 row,
                     b32 inline_status, UI_Highlight_Level highlight){
    Scratch_Block scratch(app);
    Face_ID face = ui_face(code_face);
    f32 code_height = get_face_metrics(app, code_face).line_height;
    ARGB_Color amber = finalize_color(defcolor_base, 0);
    ARGB_Color mint = finalize_color(defcolor_pop1, 0);
    b32 chosen = (highlight == UIHighlight_Active);
    if (highlight != UIHighlight_None){
        f32 radius = rect_height(row)*theme_style(style_list_roundness, 0, 50, 0)*0.01f;
        draw_rectangle_fcolor(app, row, radius, get_item_margin_color(highlight, 1));
    }
    f32 pad = theme_style_f32(style_list_text_inset, 0, 16);
    f32 x = row.x0 + pad;
    f32 right = row.x1 - pad;
    b32 has_status = inline_status && node->status.size > 0;
    f32 y = has_status ? row.y0 + 5.f : f32_round32(row.y0 + (rect_height(row) - code_height)*0.5f);
    if (chosen){
        draw_selection_chevron(app, V2f32(x + 2.f, y + code_height*0.5f), fcolor_id(defcolor_pop1));
    }
    x += 16.f;
    String_Const_u8 badge = node->key;
    if (lister->show_theme_swatches){
        Color_Table table = *(Color_Table*)node->user_data;
        Managed_ID colors[] = {defcolor_back, defcolor_bar, defcolor_text_default, defcolor_keyword,
                               defcolor_str_constant, defcolor_int_constant};
        if (right - x > 235.f){
            f32 sy = f32_round32(y + (code_height - 12.f)*0.5f);
            draw_rectangle_fcolor(app, Rf32(x - 1.f, sy - 1.f, x + 12.f*ArrayCount(colors) + 1.f, sy + 13.f),
                                  0.f, fcolor_id(defcolor_margin_hover));
            for (i32 c = 0; c < ArrayCount(colors); c += 1){
                draw_rectangle(app, Rf32(x, sy, x + 12.f, sy + 12.f), 0.f, finalize_color(table, colors[c], 0));
                x += 12.f;
            }
            x += 14.f;
        }
        if (table.arrays == active_color_table.arrays){
            badge = string_u8_litexpr("CURRENT");
        }
    }
    if (badge.size){
        f32 width = tag_size(app, face, badge, Tag_Thin).x;
        if (right - width > x + 80.f){
            right -= width;
            draw_deck_keycap(app, face, row, right, badge, lister->show_theme_swatches ? mint : amber);
            right -= pad;
        }
    }

    Rect_f32 text_clip = Rf32(row.x0, row.y0, Max(row.x0, right), row.y1);
    Rect_f32 prev_clip = draw_set_clip(app, text_clip);
    draw_set_clip(app, deck_rect_clip(text_clip, prev_clip));
    Fancy_Line line = {};
    lister_push_matched_text(scratch, &line, node->string, lister->key_string.string,
                             chosen ? mint : finalize_color(defcolor_text_default, 0), amber);
    draw_fancy_line(app, code_face, fcolor_zero(), &line, V2f32(x, y));
    if (has_status){
        draw_string_oriented(app, face, finalize_color(defcolor_comment, 0), node->status,
                             V2f32(x, y + code_height + 1.f), 0, V2f32(1.f, 0.f));
    }
    draw_set_clip(app, prev_clip);
}

function void
lister_render(Application_Links *app, Frame_Info frame_info, View_ID view){
    Scratch_Block scratch(app);

    Lister *lister = view_get_lister(app, view);
    if (lister == 0){
        return;
    }

    b32 deck = command_deck_chrome();
    b32 inline_status = true;
    b32 workspace = workspace_chrome_enabled();
    Face_ID face_id = get_face_id(app, 0);
    Face_Metrics metrics = get_face_metrics(app, face_id);
    f32 line_height = metrics.line_height;
    f32 block_height = 0.f;
    Mouse_State mouse = get_mouse_state(app);
    Vec2_f32 m_p = V2f32(mouse.p);
    Rect_f32 prev_clip = {};
    Rect_f32 list_rect = {};
    if (deck){
        Rect_f32 region = draw_background_and_margin(app, view);
        prev_clip = draw_set_clip(app, region);
        draw_rectangle_fcolor(app, region, 0.f, fcolor_id(defcolor_back));
        Lister_Deck_Layout layout = lister_deck_layout(app, view, lister);
        inline_status = rect_height(layout.help) == 0.f;
        block_height = layout.block_height;
        list_rect = layout.list;
        lister->visible_count = Max(1, (i32)(rect_height(list_rect)/block_height));
        lister_deck_draw_chrome(app, lister, face_id, &layout);
    }
    else{
        b32 showing_file_bar = lister_shows_file_bar(app, view);
        Rect_f32 region = {};
        if (workspace){
            default_render_view(app, frame_info, view, !showing_file_bar);
            region = rect_inner(view_get_screen_rect(app, view), theme_style_f32(style_panel_border, 0, 16));
            ARGB_Color scrim = (finalize_color(defcolor_back, 0) & 0x00FFFFFFu) | 0xD0000000u;
            draw_rectangle(app, region, 0.f, scrim);
        }
        else{
            region = draw_background_and_margin(app, view);
        }
        prev_clip = draw_set_clip(app, region);

        block_height = lister_get_block_height(line_height);
        f32 text_field_height = lister_get_text_field_height(line_height);

        if (showing_file_bar){
            Rect_f32_Pair pair = layout_file_bar_on_top(region, ui_line_height(app, face_id));
            if (!workspace){
                Buffer_ID buffer = view_get_buffer(app, view, Access_Always);
                draw_file_bar(app, view, buffer, ui_face(face_id), pair.min);
            }
            region = pair.max;
        }

        Rect_f32 text_field_rect = {};
        {
            f32 rows_height = Max(1, lister->filtered.count)*block_height;
            Rect_f32_Pair pair = lister_get_top_level_layout(region, text_field_height, rows_height);
            text_field_rect = pair.min;
            list_rect = pair.max;
        }
        lister->visible_count = Max(1, (i32)(rect_height(list_rect)/block_height));

        if (workspace){
            Rect_f32 card = Rf32(text_field_rect.p0, list_rect.p1);
            draw_rectangle_fcolor(app, card, 9.f, get_panel_margin_color(UIHighlight_None));
            draw_rectangle_fcolor(app, rect_inner(card, 1.f), 8.f, fcolor_id(defcolor_bar));
        }
        {
            f32 inset = workspace ? 12.f : 3.f;
            f32 y = text_field_rect.y0 + (text_field_height - line_height)*0.5f;
            Vec2_f32 p = V2f32(text_field_rect.x0 + inset, y);
            if (workspace){
                draw_rectangle_fcolor(app, Rf32(text_field_rect.x0 + 1.f, text_field_rect.y1 - 1.f,
                                               text_field_rect.x1 - 1.f, text_field_rect.y1), 0.f,
                                      get_panel_margin_color(UIHighlight_None));
            }
            Rect_f32 field_clip = draw_set_clip(app, text_field_rect);
            Fancy_Line text_field = {};
            push_fancy_string(scratch, &text_field, fcolor_id(defcolor_pop1),
                              lister->query.string);
            push_fancy_stringf(scratch, &text_field, " ");
            p = draw_fancy_line(app, face_id, fcolor_zero(), &text_field, p);

            block_zero_struct(&text_field);
            push_fancy_string(scratch, &text_field, fcolor_id(defcolor_text_default),
                              lister->text_field.string);
            f32 width = get_fancy_line_width(app, face_id, &text_field);
            f32 cap_width = Max(0.f, text_field_rect.x1 - p.x - inset);
            if (cap_width > 0.f && cap_width < width){
                Rect_f32 prect = draw_set_clip(app, Rf32(p.x, text_field_rect.y0, p.x + cap_width, text_field_rect.y1));
                p.x += cap_width - width;
                draw_fancy_line(app, face_id, fcolor_zero(), &text_field, p);
                draw_set_clip(app, prect);
            }
            else if (cap_width > 0.f){
                draw_fancy_line(app, face_id, fcolor_zero(), &text_field, p);
            }
            draw_set_clip(app, field_clip);
        }
    }

    Range_f32 x = rect_range_x(list_rect);
    draw_set_clip(app, list_rect);

    f32 scroll_y = lister->scroll.position.y;

    if (lister->set_vertical_focus_to_item){
        lister->set_vertical_focus_to_item = false;
        Range_f32 item_y = If32_size(lister->item_index*block_height, block_height);
        f32 view_h = rect_height(list_rect);
        Range_f32 view_y = If32_size(scroll_y, view_h);
        if (view_y.min > item_y.min || item_y.max > view_y.max){
            f32 item_center = (item_y.min + item_y.max)*0.5f;
            f32 view_center = (view_y.min + view_y.max)*0.5f;
            f32 margin = view_h*.3f;
            margin = clamp_top(margin, block_height*3.f);
            if (item_center < view_center){
                lister->scroll.target.y = item_y.min - margin;
            }
            else{
                f32 target_bot = item_y.max + margin;
                lister->scroll.target.y = target_bot - view_h;
            }
        }
    }

    i32 count = lister->filtered.count;
    f32 page = deck ? Max(block_height, rect_height(list_rect)) : block_height;
    Range_f32 scroll_range = If32(0.f, clamp_bot(0.f, count*block_height - page));
    lister->scroll.target.y = clamp_range(scroll_range, lister->scroll.target.y);
    lister->scroll.target.x = 0.f;

    Vec2_f32_Delta_Result delta = delta_apply(app, view,
                                              frame_info.animation_dt, lister->scroll);
    lister->scroll.position = delta.p;
    if (delta.still_animating){
        animate_in_n_milliseconds(app, 0);
    }

    lister->scroll.position.y = clamp_range(scroll_range, lister->scroll.position.y);
    lister->scroll.position.x = 0.f;

    scroll_y = lister->scroll.position.y;
    f32 y_pos = list_rect.y0 - scroll_y;

    i32 first_index = (i32)(scroll_y/block_height);
    y_pos += first_index*block_height;

    if (workspace && count == 0){
        Fancy_Line text = {};
        push_fancy_string(scratch, &text, fcolor_id(defcolor_base), string_u8_litexpr("No matches"));
        draw_fancy_line(app, face_id, fcolor_zero(), &text, list_rect.p0 + V2f32(12.f, 10.f));
    }

    if (deck && count*block_height > rect_height(list_rect) && rect_height(list_rect) > 24.f){
        f32 h = rect_height(list_rect);
        f32 length = Max(20.f, h*h/(count*block_height));
        f32 top = list_rect.y0 + (h - length)*scroll_y/Max(1.f, count*block_height - h);
        draw_rectangle_fcolor(app, Rf32(list_rect.x1 - 3.f, top, list_rect.x1, top + length), 1.f,
                              fcolor_id(defcolor_margin_hover));
        x.max -= 6.f;
    }

    for (i32 i = first_index; i < count && y_pos < list_rect.y1; i += 1){
        Lister_Node *node = lister->filtered.node_ptrs[i];

        Range_f32 y = If32(y_pos, y_pos + block_height);
        y_pos = y.max;

        Rect_f32 item_rect = Rf32(x, y);
        Rect_f32 item_inner = rect_inner(item_rect, theme_style_f32(style_list_border, 0, 16));

        b32 hovered = rect_contains_point(item_rect, m_p);
        UI_Highlight_Level highlight = UIHighlight_None;
        if (node == lister->highlighted_node){
            highlight = UIHighlight_Active;
        }
        else if (node->user_data == lister->hot_user_data){
            if (hovered){
                highlight = UIHighlight_Active;
            }
            else{
                highlight = UIHighlight_Hover;
            }
        }
        else if (hovered){
            highlight = UIHighlight_Hover;
        }

        if (deck){
            lister_deck_draw_row(app, lister, node, face_id, item_rect, inline_status, highlight);
            continue;
        }

        u64 lister_roundness_100 = theme_style(style_list_roundness, 0, 100, (i32)def_get_config_u64(app, vars_save_string_lit("lister_roundness")));
        f32 roundness = block_height*lister_roundness_100*0.01f;
        if (workspace){
            Rect_f32 row = Rf32(item_rect.x0 + 6.f, item_rect.y0 + 2.f,
                                item_rect.x1 - 6.f, item_rect.y1 - 2.f);
            f32 border = theme_style_f32(style_list_border, 0, 16);
            if (highlight != UIHighlight_None){
                if (border > 0.f){
                    draw_rectangle_fcolor(app, row, roundness, get_item_margin_color(highlight));
                }
                draw_rectangle_fcolor(app, rect_inner(row, border), Max(0.f, roundness - border),
                                      get_item_margin_color(highlight, 1));
            }
            f32 x_text = row.x0 + border + theme_style_f32(style_list_text_inset, 0, 16);
            f32 y_text = row.y0 + (rect_height(row) - line_height)*0.5f;
            if (node->status.size > 0){
                y_text -= line_height*0.5f;
            }
            if (highlight == UIHighlight_Active){
                draw_selection_chevron(app, V2f32(x_text + 3.f, y_text + line_height*0.5f),
                                       fcolor_id(defcolor_pop1));
            }
            x_text += 12.f;
            if (lister->show_theme_swatches){
                Color_Table table = *(Color_Table*)node->user_data;
                Managed_ID colors[] = {defcolor_back, defcolor_bar, defcolor_text_default, defcolor_pop1};
                for (i32 c = 0; c < ArrayCount(colors); c += 1){
                    Rect_f32 swatch = Rf32(x_text, y_text + 3.f, x_text + 11.f, y_text + 14.f);
                    draw_rectangle_fcolor(app, swatch, 2.f, get_panel_margin_color(UIHighlight_Hover));
                    draw_rectangle(app, rect_inner(swatch, 1.f), 1.f, finalize_color(table, colors[c], 0));
                    x_text += 14.f;
                }
                x_text += 10.f;
                if (table.arrays == active_color_table.arrays){
                    Fancy_Line current = {};
                    push_fancy_string(scratch, &current, fcolor_id(defcolor_pop1), string_u8_litexpr("Current"));
                    f32 label_x = row.x1 - 10.f - get_fancy_line_width(app, face_id, &current);
                    if (label_x > x_text + 150.f){
                        draw_fancy_line(app, face_id, fcolor_zero(), &current, V2f32(label_x, y_text));
                    }
                }
            }
            Fancy_Line line = {};
            push_fancy_string(scratch, &line, fcolor_id(defcolor_text_default), node->string);
            draw_fancy_line(app, face_id, fcolor_zero(), &line, V2f32(x_text, y_text));
            if (node->status.size > 0){
                Fancy_Line detail = {};
                push_fancy_string(scratch, &detail, fcolor_id(defcolor_base), node->status);
                draw_fancy_line(app, face_id, fcolor_zero(), &detail, V2f32(x_text, y_text + line_height));
            }
            continue;
        }
        draw_rectangle_fcolor(app, item_rect, roundness, get_item_margin_color(highlight));
        draw_rectangle_fcolor(app, item_inner, roundness, get_item_margin_color(highlight, 1));

        Fancy_Line line = {};
        push_fancy_string(scratch, &line, fcolor_id(defcolor_text_default), node->string);
        push_fancy_stringf(scratch, &line, " ");
        push_fancy_string(scratch, &line, fcolor_id(defcolor_pop2), node->status);

        Vec2_f32 p = item_inner.p0 + V2f32(theme_style_f32(style_list_text_inset, 0, 16), (block_height - line_height)*0.5f);
        draw_fancy_line(app, face_id, fcolor_zero(), &line, p);
    }

    draw_set_clip(app, prev_clip);
}

function void*
lister_get_user_data(Lister *lister, i32 index){
    void *result = 0;
    if (0 <= index && index < lister->options.count){
        i32 counter = 0;
        for (Lister_Node *node = lister->options.first;
             node != 0;
             node = node->next, counter += 1){
            if (counter == index){
                result = node->user_data;
                break;
            }
        }
    }
    return(result);
}

function Lister_Filtered
lister_get_filtered(Arena *arena, Lister *lister){
    i32 node_count = lister->options.count;

    Lister_Filtered filtered = {};
    filtered.exact_matches.node_ptrs = push_array(arena, Lister_Node*, 1);
    filtered.before_extension_matches.node_ptrs = push_array(arena, Lister_Node*, node_count);
    filtered.substring_matches.node_ptrs = push_array(arena, Lister_Node*, node_count);

    Temp_Memory_Block temp(arena);

    // Rank literal names before interpreting spaces and underscores as wildcards.
    String_Const_u8 literal = lister->key_string.string;
    String_Const_u8 key = push_string_copy(arena, literal);
    string_mod_replace_character(key, '_', '*');
    string_mod_replace_character(key, ' ', '*');

    List_String_Const_u8 absolutes = {};
    string_list_push(arena, &absolutes, string_u8_litexpr(""));
    List_String_Const_u8 splits = string_split(arena, key, (u8*)"*", 1);
    b32 has_wildcard = (splits.node_count > 1);
    string_list_push(&absolutes, &splits);
    string_list_push(arena, &absolutes, string_u8_litexpr(""));

    for (Lister_Node *node = lister->options.first;
         node != 0;
         node = node->next){
        String_Const_u8 node_string = node->string;
        if (key.size == 0 || string_wildcard_match_insensitive(absolutes, node_string)){
            if (string_match_insensitive(node_string, literal) && filtered.exact_matches.count == 0){
                filtered.exact_matches.node_ptrs[filtered.exact_matches.count++] = node;
            }
            else if (key.size > 0 &&
                     !has_wildcard &&
                     string_match_insensitive(string_prefix(node_string, key.size), key) &&
                     node->string.size > key.size &&
                     node->string.str[key.size] == '.'){
                filtered.before_extension_matches.node_ptrs[filtered.before_extension_matches.count++] = node;
            }
            else{
                filtered.substring_matches.node_ptrs[filtered.substring_matches.count++] = node;
            }
        }
    }

    return(filtered);
}

function void
lister_update_selection_values(Lister *lister){
    lister->raw_item_index = -1;
    lister->highlighted_node = 0;
    i32 count = lister->filtered.count;
    for (i32 i = 0; i < count; i += 1){
        Lister_Node *node = lister->filtered.node_ptrs[i];
        if (lister->item_index == i){
            lister->highlighted_node = node;
            lister->raw_item_index = node->raw_index;
        }
    }
}

function void
lister_update_filtered_list(Application_Links *app, Lister *lister){
    Arena *arena = lister->arena;
    Scratch_Block scratch(app, arena);

    Lister_Filtered filtered = lister_get_filtered(scratch, lister);

    Lister_Node_Ptr_Array node_ptr_arrays[] = {
        filtered.exact_matches,
        filtered.before_extension_matches,
        filtered.substring_matches,
    };

    end_temp(lister->filter_restore_point);

    i32 total_count = 0;
    for (i32 array_index = 0; array_index < ArrayCount(node_ptr_arrays); array_index += 1){
        Lister_Node_Ptr_Array node_ptr_array = node_ptr_arrays[array_index];
        total_count += node_ptr_array.count;
    }

    Lister_Node **node_ptrs = push_array(arena, Lister_Node*, total_count);
    lister->filtered.node_ptrs = node_ptrs;
    lister->filtered.count = total_count;
    i32 counter = 0;
    for (i32 array_index = 0; array_index < ArrayCount(node_ptr_arrays); array_index += 1){
        Lister_Node_Ptr_Array node_ptr_array = node_ptr_arrays[array_index];
        for (i32 node_index = 0; node_index < node_ptr_array.count; node_index += 1){
            Lister_Node *node = node_ptr_array.node_ptrs[node_index];
            node_ptrs[counter] = node;
            counter += 1;
        }
    }

    lister_update_selection_values(lister);
}

function void
lister_call_refresh_handler(Application_Links *app, Lister *lister){
    if (lister->handlers.refresh != 0){
        lister->handlers.refresh(app, lister);
        lister->filter_restore_point = begin_temp(lister->arena);
        lister_update_filtered_list(app, lister);
    }
}

function void
lister_activate(Application_Links *, Lister *lister, void *user_data, b32 mouse){
    lister->out.activated_by_click = mouse;
    lister->out.text_field = lister->text_field.string;
    lister->out.user_data = user_data;
}

function void*
lister_user_data_at_p(Application_Links *app, View_ID view, Lister *lister, Vec2_f32 m_p){
    Rect_f32 region = view_get_screen_rect(app, view);
    region = rect_inner(region, theme_style_f32(style_panel_border, 0, 16));

    Face_ID face_id = get_face_id(app, 0);
    Face_Metrics metrics = get_face_metrics(app, face_id);
    f32 line_height = metrics.line_height;
    f32 block_height = lister_get_block_height(line_height);
    f32 text_field_height = lister_get_text_field_height(line_height);
    Rect_f32 list_rect = {};

    if (command_deck_chrome()){
        Lister_Deck_Layout layout = lister_deck_layout(app, view, lister);
        block_height = layout.block_height;
        list_rect = layout.list;
    }
    else{
        if (lister_shows_file_bar(app, view)){
            Rect_f32_Pair pair = layout_file_bar_on_top(region, ui_line_height(app, face_id));
            region = pair.max;
        }

        f32 rows_height = Max(1, lister->filtered.count)*block_height;
        Rect_f32_Pair pair = lister_get_top_level_layout(region, text_field_height, rows_height);
        list_rect = pair.max;
    }

    void *result = 0;
    if (rect_contains_point(list_rect, m_p)){
        f32 y = m_p.y - list_rect.y0 + lister->scroll.position.y;
        i32 index = (i32)(y/block_height);
        if (0 <= index && index < lister->filtered.count){
            Lister_Node *node = lister->filtered.node_ptrs[index];
            result = node->user_data;
        }
    }

    return(result);
}

function Lister_Result
run_lister(Application_Links *app, Lister *lister){
    lister->filter_restore_point = begin_temp(lister->arena);
    lister_update_filtered_list(app, lister);

    View_ID view = get_this_ctx_view(app, Access_Always);
    View_Context ctx = view_current_context(app, view);
    ctx.render_caller = lister_render;
    ctx.hides_buffer = true;
    View_Context_Block ctx_block(app, view, &ctx);

    for (;;){
        User_Input in = get_next_input(app, EventPropertyGroup_Any, EventProperty_Escape);
        if (in.abort){
            block_zero_struct(&lister->out);
            lister->out.canceled = true;
            break;
        }

        Lister_Activation_Code result = ListerActivation_Continue;
        b32 handled = true;
        switch (in.event.kind){
            case InputEventKind_TextInsert:
            {
                if (lister->handlers.write_character != 0){
                    result = lister->handlers.write_character(app);
                }
            }break;

            case InputEventKind_KeyStroke:
            {
                switch (in.event.key.code){
                    case KeyCode_Return:
                    case KeyCode_Tab:
                    {
                        void *user_data = 0;
                        if (0 <= lister->raw_item_index &&
                            lister->raw_item_index < lister->options.count){
                            user_data = lister_get_user_data(lister, lister->raw_item_index);
                        }
                        lister_activate(app, lister, user_data, false);
                        result = ListerActivation_Finished;
                    }break;

                    case KeyCode_Backspace:
                    {
                        if (lister->handlers.backspace != 0){
                            lister->handlers.backspace(app);
                        }
                        else if (lister->handlers.key_stroke != 0){
                            result = lister->handlers.key_stroke(app);
                        }
                        else{
                            handled = false;
                        }
                    }break;

                    case KeyCode_Up:
                    case KeyCode_Down:
                    case KeyCode_PageUp:
                    case KeyCode_PageDown:
                    {
                        if (lister->handlers.navigate != 0){
                            Key_Code code = in.event.key.code;
                            i32 step = (code == KeyCode_Up || code == KeyCode_Down) ? 1 : lister->visible_count;
                            i32 delta = (code == KeyCode_Up || code == KeyCode_PageUp) ? -step : step;
                            lister->handlers.navigate(app, view, lister, delta);
                        }
                        else if (lister->handlers.key_stroke != 0){
                            result = lister->handlers.key_stroke(app);
                        }
                        else{
                            handled = false;
                        }
                    }break;

                    default:
                    {
                        if (lister->handlers.key_stroke != 0){
                            result = lister->handlers.key_stroke(app);
                        }
                        else{
                            handled = false;
                        }
                    }break;
                }
            }break;

            case InputEventKind_MouseButton:
            {
                switch (in.event.mouse.code){
                    case MouseCode_Left:
                    {
                        Vec2_f32 p = V2f32(in.event.mouse.p);
                        void *clicked = lister_user_data_at_p(app, view, lister, p);
                        lister->hot_user_data = clicked;
                    }break;

                    default:
                    {
                        handled = false;
                    }break;
                }
            }break;

            case InputEventKind_MouseButtonRelease:
            {
                switch (in.event.mouse.code){
                    case MouseCode_Left:
                    {
                        if (lister->hot_user_data != 0){
                            Vec2_f32 p = V2f32(in.event.mouse.p);
                            void *clicked = lister_user_data_at_p(app, view, lister, p);
                            if (lister->hot_user_data == clicked){
                                lister_activate(app, lister, clicked, true);
                                result = ListerActivation_Finished;
                            }
                        }
                        lister->hot_user_data = 0;
                    }break;

                    default:
                    {
                        handled = false;
                    }break;
                }
            }break;

            case InputEventKind_MouseWheel:
            {
                Mouse_State mouse = get_mouse_state(app);
                lister->scroll.target.y += mouse.wheel;
                lister_update_filtered_list(app, lister);
            }break;

            case InputEventKind_MouseMove:
            {
                lister_update_filtered_list(app, lister);
            }break;

            case InputEventKind_Core:
            {
                switch (in.event.core.code){
                    case CoreCode_Animate:
                    {
                        lister_update_filtered_list(app, lister);
                    }break;

                    default:
                    {
                        handled = false;
                    }break;
                }
            }break;

            default:
            {
                handled = false;
            }break;
        }

        if (result == ListerActivation_Finished){
            break;
        }

        if (!handled){
            Mapping *mapping = lister->mapping;
            Command_Map *map = lister->map;

            Fallback_Dispatch_Result disp_result =
                fallback_command_dispatch(app, mapping, map, &in);
            if (disp_result.code == FallbackDispatch_DelayedUICall){
                call_after_ctx_shutdown(app, view, disp_result.func);
                break;
            }
            if (disp_result.code == FallbackDispatch_Unhandled){
                leave_current_input_unhandled(app);
            }
            else{
                lister_call_refresh_handler(app, lister);
            }
        }
    }

    return(lister->out);
}

function Lister_Prealloced_String
lister_prealloced(String_Const_u8 string){
    Lister_Prealloced_String result = {};
    result.string = string;
    return(result);
}

function void
lister_begin_new_item_set(Application_Links *, Lister *lister){
    end_temp(lister->restore_all_point);
    block_zero_struct(&lister->options);
    block_zero_struct(&lister->filtered);
}

function void*
lister_add_item(Lister *lister, Lister_Prealloced_String string, Lister_Prealloced_String status, void *user_data, u64 extra_space){
    void *base_memory = push_array(lister->arena, u8, sizeof(Lister_Node) + extra_space);
    Lister_Node *node = (Lister_Node*)base_memory;
    node->string = string.string;
    node->status = status.string;
    node->user_data = user_data;
    node->raw_index = lister->options.count;
    node->key = SCu8();
    zdll_push_back(lister->options.first, lister->options.last, node);
    lister->options.count += 1;
    void *result = (node + 1);
    return(result);
}

function void*
lister_add_item(Lister *lister, String_Const_u8 string, String_Const_u8 status, void *user_data, u64 extra_space){
    return(lister_add_item(lister,
                           lister_prealloced(push_string_copy(lister->arena, string)),
                           lister_prealloced(push_string_copy(lister->arena, status)),
                           user_data, extra_space));
}

function Lister_Activation_Code
lister__write_string__default(Application_Links *app){
    Lister_Activation_Code result = ListerActivation_Continue;
    View_ID view = get_active_view(app, Access_Always);
    Lister *lister = view_get_lister(app, view);
    if (lister != 0){
        User_Input in = api_models(app)->current_input;
        String_Const_u8 string = to_writable(&in);
        if (string.str != 0 && string.size > 0){
            lister_append_text_field(lister, string);
            lister_append_key(lister, string);
            lister->item_index = 0;
            lister_zero_scroll(lister);
            lister_update_filtered_list(app, lister);
        }
    }
    return(result);
}

function void
lister__backspace_text_field__default(Application_Links *app){
    View_ID view = get_active_view(app, Access_Always);
    Lister *lister = view_get_lister(app, view);
    if (lister != 0){
        lister->text_field.string = backspace_utf8(lister->text_field.string);
        lister->key_string.string = backspace_utf8(lister->key_string.string);
        lister->item_index = 0;
        lister_zero_scroll(lister);
        lister_update_filtered_list(app, lister);
    }
}

function void
lister__navigate__default(Application_Links *, View_ID , Lister *lister, i32 delta){
    i32 new_index = lister->item_index + delta;
    if (new_index < 0 && lister->item_index == 0){
        lister->item_index = lister->filtered.count - 1;
    }
    else if (new_index >= lister->filtered.count &&
             lister->item_index == lister->filtered.count - 1){
        lister->item_index = 0;
    }
    else{
        lister->item_index = clamp(0, new_index, lister->filtered.count - 1);
    }
    lister->set_vertical_focus_to_item = true;
    lister_update_selection_values(lister);
}

function Lister_Handlers
lister_get_default_handlers(void){
    Lister_Handlers handlers = {};
    handlers.write_character = lister__write_string__default;
    handlers.backspace       = lister__backspace_text_field__default;
    handlers.navigate        = lister__navigate__default;
    return(handlers);
}

function void
lister_set_default_handlers(Lister *lister){
    Lister_Handlers handlers = lister_get_default_handlers();
    lister_set_handlers(lister, &handlers);
}

function Lister_Result
run_lister_with_refresh_handler(Application_Links *app, Arena *arena, String_Const_u8 query, Lister_Handlers handlers){
    Lister_Result result = {};
    if (handlers.refresh != 0){
        Lister_Block lister(app, arena);
        lister_set_query(lister, query);
        lister_set_handlers(lister, &handlers);
        handlers.refresh(app, lister);
        result = run_lister(app, lister);
    }
    else{
#define M "ERROR: No refresh handler specified for lister (query_string = \"%.*s\")\n"
        String_Const_u8 str = push_u8_stringf(arena, M, string_expand(query));
#undef M
        print_message(app, str);
        result.canceled = true;
    }
    return(result);
}

function Lister_Result
run_lister_with_refresh_handler(Application_Links *app, String_Const_u8 query,  Lister_Handlers handlers){
    Scratch_Block scratch(app);
    return(run_lister_with_refresh_handler(app, scratch, query, handlers));
}

function void
lister_choice(Arena *arena, Lister_Choice_List *list, String_Const_u8 string, String_Const_u8 status, Key_Code code, u64 user_data){
    Lister_Choice *choice = push_array(arena, Lister_Choice, 1);
    sll_queue_push(list->first, list->last, choice);
    choice->string = string;
    choice->status = status;
    choice->key_code = code;
    choice->user_data = user_data;
}

function void
lister_choice(Arena *arena, Lister_Choice_List *list, const char *string, const char *status, Key_Code code, u64 user_data){
    lister_choice(arena, list, SCu8(string), SCu8(status), code,
                  (u64)PtrAsInt(user_data));
}

function Lister_Activation_Code
lister__key_stroke__choice_list(Application_Links *app){
    Lister_Activation_Code result = ListerActivation_Continue;
    View_ID view = get_active_view(app, Access_Always);
    Lister *lister = view_get_lister(app, view);
    if (lister != 0){
        User_Input in = api_models(app)->current_input;
        if (in.event.kind == InputEventKind_KeyStroke){
            void *user_data = 0;
            b32 did_shortcut_key = false;
            for (Lister_Node *node = lister->options.first;
                 node != 0;
                 node = node->next){
                Key_Code *key_code = (Key_Code*)(node + 1);
                if (*key_code == in.event.key.code){
                    user_data = node->user_data;
                    did_shortcut_key = true;
                    break;
                }
            }
            if (did_shortcut_key){
                lister_activate(app, lister, user_data, false);
                result = ListerActivation_Finished;
            }
        }
    }
    return(result);
}

function Lister_Choice*
get_choice_from_user(Application_Links *app, String_Const_u8 query,
                     Lister_Choice_List list){
    Scratch_Block scratch(app);
    Lister_Block lister(app, scratch);
    for (Lister_Choice *choice = list.first;
         choice != 0;
         choice = choice->next){
        u64 code_size = sizeof(choice->key_code);
        void *extra = lister_add_item(lister, choice->string, choice->status,
                                      choice, code_size);
        block_copy(extra, &choice->key_code, code_size);
    }
    lister_set_query(lister, query);
    Lister_Handlers handlers = {};
    handlers.navigate        = lister__navigate__default;
    handlers.key_stroke      = lister__key_stroke__choice_list;
    lister_set_handlers(lister, &handlers);

    Lister_Result l_result = run_lister(app, lister);
    Lister_Choice *result = 0;
    if (!l_result.canceled){
        result = (Lister_Choice*)l_result.user_data;
    }
    return(result);
}

function Lister_Choice*
get_choice_from_user(Application_Links *app, const char *query, Lister_Choice_List list){
    return(get_choice_from_user(app, SCu8(query), list));
}
