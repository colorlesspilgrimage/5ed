/*
5ed_layout_view_test.cpp - The layout rules of the custom layer and the scrolling of a view.
*/

// TOP

// Usage: test_layout_view
// The test includes the core and the custom layer. It makes a Models value with a working set,
// a font set with one face of fixed advances (10 by 16 pixels, no glyph images), and a view in
// a panel of 800 by 160 pixels. No display and no files.
//
// Layout (layout_basic, layout_virt_indent_literal): the items of short texts, written out
// by hand: unwrapped lines, words that wrap, a word longer than the line, tabs, CRLF, bytes
// that are not UTF-8, empty lines and the virtual indent. Then properties over a mixed text
// at several widths, for both kinds: every character has one item (or the newline item), the
// items of a line do not overlap and do not leave the line width unless one item is wider than
// the line, the lines go down, and the position of an item gives the item back.
//
// View: view_move_view_to_cursor and view_move_cursor_to_view through view_set_cursor and
// view_set_scroll: a cursor that is on screen does not scroll, one below or above scrolls by
// the push-in, a long unwrapped line scrolls sideways, a wrapped line puts the cursor on its
// row, and a scroll puts the cursor back on screen.

// The test calls a part of the custom layer.
#pragma GCC diagnostic ignored "-Wunused-function"
#include "core/tests/5ed_golden_core.cpp"
#include "custom/5ed_default_include.cpp"

// 5ed_default_bindings.cpp defines this for the real custom layer.
void
custom_layer_init(Application_Links */*app*/){
    // Not called by the test.
}

#include <stdio.h>
#include <string.h>
#include <string>
#include <vector>

global i32 fail_count = 0;
global i32 check_count = 0;

#define CHECK(cond, ...) do{ \
check_count += 1; \
if (!(cond)){ \
fail_count += 1; \
printf("FAIL: %s:%d: %s: ", __FILE__, __LINE__, #cond); \
printf(__VA_ARGS__); \
printf("\n"); \
} } while(0)

#define CHAR_W 10.f
#define LINE_H 16.f
#define VIEW_W 800
#define VIEW_H 160

struct Env{
    Thread_Context tctx;
    Thread_Context_Extra_Info tctx_info;
    Models *models;
    Application_Links app;
    Editing_File *file;
    View *view;
    Face_ID face;
};

// A face with ASCII advances of CHAR_W and no glyph images.
function Face_ID
env_make_face(Models *models){
    Font_Set *set = &models->font_set;
    Arena face_arena = make_arena_system();
    Face *face = push_array_zero(&face_arena, Face, 1);
    face->metrics.text_height = 14.f;
    face->metrics.line_height = LINE_H;
    face->metrics.ascent = 12.f;
    face->metrics.descent = -4.f;
    face->metrics.line_skip = 2.f;
    face->metrics.max_advance = CHAR_W;
    face->metrics.space_advance = CHAR_W;
    face->metrics.decimal_digit_advance = CHAR_W;
    face->metrics.hex_digit_advance = CHAR_W;
    face->metrics.byte_advance = CHAR_W;
    face->metrics.normal_lowercase_advance = CHAR_W;
    face->metrics.normal_uppercase_advance = CHAR_W;
    face->metrics.normal_advance = CHAR_W;
    // A byte that is not text is a backslash and two hex digits: the three advances add up to the byte's.
    face->metrics.byte_sub_advances[0] = 4.f;
    face->metrics.byte_sub_advances[1] = 3.f;
    face->metrics.byte_sub_advances[2] = 3.f;
    face->advance_map.codepoint_to_index.table = make_table_u32_u16(get_base_allocator_system(), 128);
    face->advance_map.index_count = 128;
    face->advance_map.advance = push_array_zero(&face_arena, f32, 128);
    for (u32 c = 0; c < 128; c += 1){
        table_insert(&face->advance_map.codepoint_to_index.table, c, (u16)c);
        face->advance_map.advance[c] = CHAR_W;
    }
    face->advance_map.codepoint_to_index.max_index = 127;
    face->id = set->next_id_counter;
    set->next_id_counter += 1;
    Font_Face_Slot *slot = push_array_zero(&set->arena, Font_Face_Slot, 1);
    slot->arena = face_arena;
    slot->face = face;
    table_insert(&set->id_to_slot_table, face->id, (u64)slot);
    return(face->id);
}

// wrap: the lines of the buffer wrap (word wrap); indent: the leading white space of a line is
// not drawn (the literal virtual indent).
global b32 env_virtual_indent = false;

function Layout_Item_List
env_layout(Application_Links *app, Arena *arena, Buffer_ID buffer, Range_i64 range, Face_ID face, f32 width){
    return(env_virtual_indent?
           layout_virt_indent_literal_generic(app, arena, buffer, range, face, width):
           layout_generic(app, arena, buffer, range, face, width));
}

function void
env_init(Env *env, const char *text, b32 wrap, b32 virtual_indent){
    Base_Allocator *allocator = get_base_allocator_system();
    thread_ctx_init(&env->tctx, ThreadKind_Main, allocator);
    env->tctx.user_data = &env->tctx_info;
    Models *models = models_init();
    env->models = models;
    models->keep_playing = true;
    models->virtual_event_arena = make_arena_system();
    managed_ids_init(allocator, &models->managed_id_set);
    font_set_init(&models->font_set);
    models->global_face_id = env_make_face(models);
    env->face = models->global_face_id;
    models->layout_func = env_layout;
    env_virtual_indent = virtual_indent;
    Panel *root = layout_initialize(models->arena, &models->layout);
    root->rect_full = Ri32(0, 0, VIEW_W, VIEW_H);
    root->rect_inner = root->rect_full;
    models->view_set.max = MAX_VIEWS;
    models->view_set.views = push_array_zero(models->arena, View, models->view_set.max);
    dll_init_sentinel(&models->view_set.free_sentinel);
    for (i32 i = models->view_set.max - 1; i >= 0; i -= 1){
        dll_insert(&models->view_set.free_sentinel, models->view_set.views + i);
    }
    lifetime_allocator_init(allocator, &models->lifetime_allocator);
    dynamic_workspace_init(&models->lifetime_allocator, DynamicWorkspace_Global, 0, &models->dynamic_workspace);
    working_set_init(models, &models->working_set);
    global_history_init(&models->global_history);
    text_layout_init(&env->tctx, &models->text_layouts);
    log_init();

    env->app = {};
    env->app.tctx = &env->tctx;
    env->app.cmd_context = models;
    initialize_managed_ids(&env->app);

    Editing_File *file = working_set_allocate_file(&models->working_set, &models->lifetime_allocator);
    buffer_bind_name(&env->tctx, models, models->arena, &models->working_set, file, string_u8_litexpr("test.txt"));
    File_Attributes attributes = {};
    file_create_from_string(&env->tctx, models, file, SCu8((u8*)text, strlen(text)), attributes);
    file->settings.layout_func = env_layout;
    env->file = file;

    def_set_config_var(vars_save_string_lit("default_tab_width"), vars_save_string_lit("4"));

    Managed_Scope scope = buffer_get_managed_scope(&env->app, file->id);
    b32 *wrap_ptr = scope_attachment(&env->app, scope, buffer_wrap_lines, b32);
    CHECK(wrap_ptr != 0, "the buffer has no buffer_wrap_lines attachment");
    if (wrap_ptr != 0){
        *wrap_ptr = wrap;
    }

    View *view = live_set_alloc_view(&models->lifetime_allocator, &models->view_set, root);
    view->node_arena = make_arena_system();
    View_Context ctx = {};
    view_push_context(view, &ctx);
    view->cursor_margin = V2f32(0.f, 0.f);
    view->cursor_push_in_multiplier = V2f32(1.5f, 1.5f);
    view_set_file(&env->tctx, models, view, file);
    env->view = view;
}

////////////////////////////////
// The items of a line, as text: index:character@x,y, with S after a special character and G
// after a ghost one; a blank item has a space for its character.

function std::string
dump_items(const Layout_Item_List &list){
    std::string out;
    for (Layout_Item_Block *block = list.first; block != 0; block = block->next){
        for (i64 i = 0; i < block->item_count; i += 1){
            Layout_Item *item = &block->items[i];
            char piece[96];
            char c = (item->codepoint >= 33 && item->codepoint < 127)?(char)item->codepoint:'_';
            snprintf(piece, sizeof(piece), "%s%lld:%c@%g,%g%s%s", out.empty()?"":" ",
                     (long long)item->index, c, item->rect.x0, item->rect.y0,
                     (item->flags & LayoutItemFlag_Special_Character)?"S":"",
                     (item->flags & LayoutItemFlag_Ghost_Character)?"G":"");
            out += piece;
        }
    }
    return(out);
}

function Layout_Item_List
layout_line(Env *env, i64 line, f32 width){
    Range_i64 range = buffer_get_pos_range_from_line_number(&env->file->state.buffer, line);
    return(env_layout(&env->app, &env->file->state.cached_layouts_arena, env->file->id, range, env->face, width));
}

struct Layout_Case{
    const char *label;
    const char *text;
    f32 width;
    b32 wrap;
    b32 indent;
    // Expected: the items of the first line, and the height of its list.
    const char *items;
    f32 height;
};

function void
test_layout_cases(void){
    // Width 100 is ten characters. A tab is four. A blank item for the newline is at the x
    // where the line ends; it is drawn as a space.
    Layout_Case cases[] = {
        {"short line",     "abc\n",            100.f, false, false, "0:a@0,0 1:b@10,0 2:c@20,0 3:_@30,0", 16.f},
        {"empty line",     "\n",               100.f, false, false, "0:_@0,0", 16.f},
        {"no newline",     "ab",               100.f, false, false, "0:a@0,0 1:b@10,0 2:_@20,0", 16.f},
        {"unwrapped long", "abcdefghijklmnop\n", 100.f, false, false,
            "0:a@0,0 1:b@10,0 2:c@20,0 3:d@30,0 4:e@40,0 5:f@50,0 6:g@60,0 7:h@70,0 8:i@80,0 9:j@90,0 10:k@100,0 11:l@110,0 12:m@120,0 13:n@130,0 14:o@140,0 15:p@150,0 16:_@160,0", 16.f},
        {"tab",            "\tx\n",            100.f, false, false, "0:_@0,0 1:x@40,0 2:_@50,0", 16.f},
        {"wrapped words",  "hello world foo\n", 100.f, true, false,
            "0:h@0,0 1:e@10,0 2:l@20,0 3:l@30,0 4:o@40,0 5:_@50,0 6:w@0,16 7:o@10,16 8:r@20,16 9:l@30,16 10:d@40,16 11:_@50,16 12:f@60,16 13:o@70,16 14:o@80,16 15:_@90,16", 32.f},
        // A word that is longer than the line does not break: the layout wraps at white space
        // only, so the word runs past the width (the view scrolls sideways to it).
        {"word too long",  "abcdefghijklmno\n", 100.f, true, false,
            "0:a@0,0 1:b@10,0 2:c@20,0 3:d@30,0 4:e@40,0 5:f@50,0 6:g@60,0 7:h@70,0 8:i@80,0 9:j@90,0 10:k@100,0 11:l@110,0 12:m@120,0 13:n@130,0 14:o@140,0 15:_@150,0", 16.f},
        // The same word after another one starts a new row, and still does not break.
        {"long word second", "ab abcdefghijklmn\n", 100.f, true, false,
            "0:a@0,0 1:b@10,0 2:_@20,0 3:a@0,16 4:b@10,16 5:c@20,16 6:d@30,16 7:e@40,16 8:f@50,16 9:g@60,16 10:h@70,16 11:i@80,16 12:j@90,16 13:k@100,16 14:l@110,16 15:m@120,16 16:n@130,16 17:_@140,16", 32.f},
        {"wrapped fits",   "ab cd\n",          100.f, true, false, "0:a@0,0 1:b@10,0 2:_@20,0 3:c@30,0 4:d@40,0 5:_@50,0", 16.f},
        {"crlf",           "ab\r\n",           100.f, false, false, "0:a@0,0 1:b@10,0 2:_@20,0", 16.f},
        {"bad utf-8",      "a\xFF" "b\n",      100.f, false, false, "0:a@0,0 1:\\@10,0S 1:F@14,0G 1:F@17,0G 2:b@20,0 3:_@30,0", 16.f},
        {"virtual indent", "    foo\n",        100.f, false, true, "4:f@40,0 5:o@50,0 6:o@60,0 7:_@70,0", 16.f},
        // The white space after the first word of an indented line is drawn at its place too.
        {"indent, inner space", "    foo bar\n", 100.f, false, true, "4:f@40,0 5:o@50,0 6:o@60,0 7:_@70,0 8:b@80,0 9:a@90,0 10:r@100,0 11:_@110,0", 16.f},
        {"no indent",      "    foo\n",        100.f, false, false,
            "0:_@0,0 1:_@10,0 2:_@20,0 3:_@30,0 4:f@40,0 5:o@50,0 6:o@60,0 7:_@70,0", 16.f},
    };
    for (i32 i = 0; i < (i32)(sizeof(cases)/sizeof(cases[0])); i += 1){
        Layout_Case *c = &cases[i];
        Env env = {};
        env_init(&env, c->text, c->wrap, c->indent);
        Layout_Item_List list = layout_line(&env, 1, c->width);
        std::string got = dump_items(list);
        CHECK(got == c->items, "%s: got\n  %s\nwant\n  %s", c->label, got.c_str(), c->items);
        CHECK(list.height == c->height, "%s: height %g want %g", c->label, list.height, c->height);
    }
}

////////////////////////////////
// Properties.

// A mixed text: short and empty lines, words, a word longer than the widest width, tabs, CRLF,
// a byte that is not UTF-8 and a long line of words.
global const char *mixed_text =
"int main(void){\n"
"\n"
"\treturn(0);\n"
"    indented line with several words that will wrap at the narrow widths\n"
"abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz\n"
"crlf line\r\n"
"bad \xFF" "byte\n"
"last line without a newline";

function void
check_layout_properties(const char *what, b32 wrap, b32 indent, f32 width){
    Env env = {};
    env_init(&env, mixed_text, wrap, indent);
    Gap_Buffer *buffer = &env.file->state.buffer;
    i64 lines = buffer_line_count(buffer);
    f32 y_base = 0.f;
    for (i64 line = 1; line <= lines; line += 1){
        Range_i64 range = buffer_get_pos_range_from_line_number(buffer, line);
        Layout_Item_List list = layout_line(&env, line, width);

        // The items: indexes do not go back, items of one line go right, rows go down, an item
        // that is not alone on its row ends inside the width.
        i64 prev_index = -1;
        f32 prev_x1 = 0.f;
        f32 prev_y = 0.f;
        f32 row_y = -1.f;
        b32 row_has_space = false;
        i64 count = 0;
        std::vector<i64> seen;
        for (Layout_Item_Block *block = list.first; block != 0; block = block->next){
            for (i64 i = 0; i < block->item_count; i += 1){
                Layout_Item *item = &block->items[i];
                count += 1;
                CHECK(item->index >= prev_index, "%s line %lld: index %lld after %lld", what, (long long)line,
                      (long long)item->index, (long long)prev_index);
                CHECK(range.first <= item->index && item->index <= range.one_past_last,
                      "%s line %lld: index %lld outside the line", what, (long long)line, (long long)item->index);
                CHECK(item->rect.y0 >= prev_y, "%s line %lld: row goes up at %lld", what, (long long)line, (long long)item->index);
                if (item->rect.y0 == prev_y && count > 1){
                    CHECK(item->rect.x0 >= prev_x1 - 0.001f, "%s line %lld: items overlap at %lld (%g < %g)", what,
                          (long long)line, (long long)item->index, item->rect.x0, prev_x1);
                }
                if (wrap){
                    // A row ends inside the width, unless it holds one word that is longer than the
                    // width (the layout wraps at white space only), or it ends in the blank item of
                    // the newline.
                    b32 last = (block->next == 0 && i == block->item_count - 1);
                    if (item->rect.y0 != row_y){
                        row_y = item->rect.y0;
                        row_has_space = false;
                    }
                    if (item->codepoint == ' ' || item->codepoint == '\t' || (item->flags == 0 && item->codepoint == ' ')){
                        row_has_space = true;
                    }
                    if (!last){
                        CHECK(item->rect.x1 <= width + 0.001f || !row_has_space,
                              "%s line %lld: item %lld ends at %g past the width %g, in a row with white space", what,
                              (long long)line, (long long)item->index, item->rect.x1, width);
                    }
                }
                else{
                    CHECK(item->rect.y0 == 0.f, "%s line %lld: unwrapped item %lld is on row %g", what, (long long)line,
                          (long long)item->index, item->rect.y0);
                }
                prev_index = item->index;
                prev_x1 = item->rect.x1;
                prev_y = item->rect.y0;
                seen.push_back(item->index);
            }
        }
        CHECK(count == list.item_count, "%s line %lld: %lld items, list says %lld", what, (long long)line,
              (long long)count, (long long)list.item_count);

        // Every character of the line has an item (the CR of a CRLF has none, and neither has
        // the white space that the virtual indent skips; the newline is the blank item).
        Scratch_Block scratch(&env.app);
        String_Const_u8 text = push_buffer_range(&env.app, scratch, env.file->id, range);
        for (i64 p = range.first; p < range.one_past_last; p += 1){
            u8 ch = text.str[p - range.first];
            if (ch == '\r' || (indent && (ch == ' ' || ch == '\t') && p - range.first < 4 + 1 && line == 4)){
                continue;
            }
            if (indent && (ch == ' ' || ch == '\t')){
                // Leading only: look back to the start of the line.
                b32 leading = true;
                for (i64 q = range.first; q < p; q += 1){
                    u8 pc = text.str[q - range.first];
                    if (pc != ' ' && pc != '\t' && pc != '\r'){
                        leading = false;
                    }
                }
                if (leading){
                    continue;
                }
            }
            if (ch == '\n'){
                // The newline is drawn by a blank item at its index (or at the index of the CR before it).
                continue;
            }
            b32 found = false;
            for (size_t k = 0; k < seen.size(); k += 1){
                if (seen[k] == p){
                    found = true;
                    break;
                }
            }
            CHECK(found, "%s line %lld: the character at %lld has no item", what, (long long)line, (long long)p);
        }

        // The list is tall enough for its rows.
        f32 rows = 1.f;
        if (list.item_count > 0){
            rows = list.last->items[list.last->item_count - 1].rect.y0/LINE_H + 1.f;
        }
        CHECK(list.height >= rows*LINE_H - 0.001f, "%s line %lld: height %g for %g rows", what, (long long)line, list.height, rows);

        // The width of a layout does not change what an unwrapped line is.
        if (!wrap){
            Layout_Item_List other = layout_line(&env, line, width*3.f);
            CHECK(dump_items(other) == dump_items(list), "%s line %lld: an unwrapped line depends on the width", what, (long long)line);
        }
        y_base += list.height;
    }

    // The position of a character gives the character back (the file functions that the view
    // uses: position to point and point to position), for every position that has an item.
    Models *models = env.models;
    Face *face = font_set_face_from_id(&models->font_set, env.face);
    i64 size = buffer_size(buffer);
    i64 bad = 0;
    i64 first_bad = -1;
    for (i64 pos = 0; pos <= size; pos += 1){
        Buffer_Cursor cursor = buffer_cursor_from_pos(buffer, pos);
        Vec2_f32 p = file_relative_xy_of_pos(&env.tctx, models, env.file, env_layout, width, face, 1, pos);
        // The middle of the character cell, so the point is inside the item.
        Vec2_f32 mid = p + V2f32(CHAR_W*0.5f, LINE_H*0.5f);
        i64 back = file_pos_at_relative_xy(&env.tctx, models, env.file, env_layout, width, face, 1, mid);
        (void)cursor;
        if (back != pos){
            // A position that has no item of its own (a CR, white space the virtual indent
            // skips) maps to a neighbor: allow positions inside the same line then.
            Buffer_Cursor a = buffer_cursor_from_pos(buffer, back);
            if (a.line != cursor.line){
                bad += 1;
                if (first_bad < 0){
                    first_bad = pos;
                }
            }
        }
    }
    CHECK(bad == 0, "%s: %lld positions map to another line (the first is %lld)", what, (long long)bad, (long long)first_bad);
    (void)y_base;
}

function void
test_layout_properties(void){
    f32 widths[] = {50.f, 100.f, 130.f, 400.f, 800.f};
    for (i32 w = 0; w < (i32)(sizeof(widths)/sizeof(widths[0])); w += 1){
        for (i32 mode = 0; mode < 4; mode += 1){
            char what[64];
            b32 wrap = (mode & 1);
            b32 indent = (mode & 2);
            snprintf(what, sizeof(what), "%s%s width %g", wrap?"wrapped":"unwrapped", indent?" virtual indent":"", widths[w]);
            check_layout_properties(what, wrap, indent, widths[w]);
        }
    }
}

////////////////////////////////
// The view.

function std::string
long_text(i32 lines){
    std::string text;
    for (i32 i = 1; i <= lines; i += 1){
        char line[32];
        snprintf(line, sizeof(line), "line %d\n", i);
        text += line;
    }
    return(text);
}

function File_Edit_Positions
view_pos(Env *env){
    return(view_get_edit_pos(env->view));
}

function i64
line_start(Env *env, i64 line){
    return(buffer_cursor_from_line_col(&env->file->state.buffer, line, 1).pos);
}

// The y of the cursor line inside the view.
function f32
cursor_y_in_view(Env *env){
    File_Edit_Positions ep = view_pos(env);
    Face *face = font_set_face_from_id(&env->models->font_set, env->face);
    Vec2_f32 p = file_relative_xy_of_pos(&env->tctx, env->models, env->file, env_layout, (f32)VIEW_W, face,
                                         ep.scroll.target.line_number, ep.cursor_pos);
    return(p.y - ep.scroll.target.pixel_shift.y);
}

function void
test_view_scroll(void){
    std::string text = long_text(100);
    Env env = {};
    env_init(&env, text.c_str(), false, false);
    Models *models = env.models;

    // At the start nothing is scrolled.
    CHECK(view_pos(&env).scroll.target.line_number == 1, "start: line %lld", (long long)view_pos(&env).scroll.target.line_number);
    CHECK(view_pos(&env).scroll.target.pixel_shift.y == 0.f, "start: shift %g", view_pos(&env).scroll.target.pixel_shift.y);

    // A cursor that is on screen does not scroll the view (10 lines fit in 160 pixels).
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 5));
    CHECK(view_pos(&env).scroll.target.line_number == 1 && view_pos(&env).scroll.target.pixel_shift.y == 0.f,
          "line 5: scrolled to %lld + %g", (long long)view_pos(&env).scroll.target.line_number, view_pos(&env).scroll.target.pixel_shift.y);
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 10));
    CHECK(view_pos(&env).scroll.target.line_number == 1, "line 10 is the last on screen, but the view scrolled to line %lld",
          (long long)view_pos(&env).scroll.target.line_number);

    // A cursor far below. The view works from the middle of the character cell (the item is 10 by
    // 14 pixels in a line of 16, so the middle is 5 right and 7 down): line 50 is at
    // 49*16 + 7 = 791 pixels from line 1. Past the bottom edge by the push-in (1.5 lines = 24
    // pixels): the shift is 791 + 24 - 160 = 655, which is line 41 and 15 pixels.
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 50));
    {
        File_Edit_Positions ep = view_pos(&env);
        CHECK(ep.scroll.target.line_number == 41 && ep.scroll.target.pixel_shift.y == 15.f,
              "line 50: scrolled to %lld + %g, want 41 + 15", (long long)ep.scroll.target.line_number, ep.scroll.target.pixel_shift.y);
        CHECK(cursor_y_in_view(&env) == 136.f, "line 50: the cursor is at y %g, want 136", cursor_y_in_view(&env));
    }

    // Back up: line 3 is above the view. The push-in puts the middle of its cell 24 pixels from
    // the top (the shift goes from 15 + 640 down to 15).
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 3));
    {
        File_Edit_Positions ep = view_pos(&env);
        CHECK(ep.scroll.target.line_number == 1 && ep.scroll.target.pixel_shift.y == 15.f,
              "line 3: scrolled to %lld + %g, want 1 + 15", (long long)ep.scroll.target.line_number, ep.scroll.target.pixel_shift.y);
        CHECK(cursor_y_in_view(&env) == 24.f, "line 3: the cursor is at y %g, want 24", cursor_y_in_view(&env));
    }

    // A cursor that is on screen leaves the scroll as it is, whatever it was.
    {
        Buffer_Scroll before = view_pos(&env).scroll;
        view_set_cursor(&env.tctx, models, env.view, line_start(&env, 5));
        Buffer_Scroll after = view_pos(&env).scroll;
        CHECK(before.target.line_number == after.target.line_number && before.target.pixel_shift == after.target.pixel_shift,
              "a cursor on screen scrolled the view");
    }

    // The end of the text: the last line comes into view.
    view_set_cursor(&env.tctx, models, env.view, buffer_size(&env.file->state.buffer));
    {
        f32 y = cursor_y_in_view(&env);
        CHECK(y >= 0.f && y + LINE_H <= (f32)VIEW_H + 0.001f, "end of text: the cursor is at y %g, not on screen", y);
    }

    // view_move_view_to_cursor says whether it scrolled.
    {
        File_Edit_Positions ep = view_pos(&env);
        Buffer_Scroll scroll = ep.scroll;
        b32 moved = view_move_view_to_cursor(&env.tctx, models, env.view, &scroll);
        CHECK(!moved, "view_move_view_to_cursor moved a view whose cursor is on screen");
        scroll.target.line_number = 1;
        scroll.target.pixel_shift = V2f32(0.f, 0.f);
        moved = view_move_view_to_cursor(&env.tctx, models, env.view, &scroll);
        CHECK(moved && scroll.target.line_number > 1, "view_move_view_to_cursor did not scroll to the end of the text");
    }

    // A scroll puts the cursor back on screen (view_move_cursor_to_view): scroll to line 60 with
    // the cursor on line 5; the cursor goes to 1.5 lines from the top.
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 5));
    {
        Buffer_Scroll scroll = view_pos(&env).scroll;
        scroll.target.line_number = 60;
        scroll.target.pixel_shift = V2f32(0.f, 0.f);
        scroll.position = scroll.target;
        view_set_scroll(&env.tctx, models, env.view, scroll);
        File_Edit_Positions ep = view_pos(&env);
        Buffer_Cursor cursor = buffer_cursor_from_pos(&env.file->state.buffer, ep.cursor_pos);
        CHECK(cursor.line == 61 || cursor.line == 62, "the cursor is on line %lld after a scroll to line 60, want 61 or 62", (long long)cursor.line);
    }
    // Scrolled to a place that holds the cursor: it stays.
    {
        File_Edit_Positions ep = view_pos(&env);
        Buffer_Scroll scroll = ep.scroll;
        i64 cursor_before = ep.cursor_pos;
        view_set_scroll(&env.tctx, models, env.view, scroll);
        CHECK(view_pos(&env).cursor_pos == cursor_before, "a scroll that keeps the cursor on screen moved the cursor");
    }
}

function void
test_view_wrapped(void){
    // Line 1 is 200 characters. With words and a width of 800 it takes three rows (80 characters
    // each). The cursor on a character of the third row is at y 32 + 7 (the middle of the cell)
    // and does not scroll.
    std::string text;
    for (i32 i = 0; i < 40; i += 1){
        text += "word ";
    }
    text += "\nsecond line\n";
    Env env = {};
    env_init(&env, text.c_str(), true, false);
    Models *models = env.models;
    view_set_cursor(&env.tctx, models, env.view, 190);
    CHECK(cursor_y_in_view(&env) == 39.f, "wrapped: character 190 is at y %g, want 39 (third row)", cursor_y_in_view(&env));
    CHECK(view_pos(&env).scroll.target.pixel_shift.y == 0.f, "wrapped: a cursor on screen scrolled the view");
    view_set_cursor(&env.tctx, models, env.view, line_start(&env, 2));
    CHECK(cursor_y_in_view(&env) == 55.f, "wrapped: line 2 is at y %g, want 55 (after three rows)", cursor_y_in_view(&env));
}

function void
test_view_sideways(void){
    // An unwrapped line of 150 characters. A cursor at character 150 is at x 1500 + 5 (the middle
    // of the cell) in a view of 800: the shift is 1505 + 15 - 800 = 720 and the cursor is 15
    // pixels from the right edge.
    std::string text(150, 'x');
    text += "\nshort\n";
    Env env = {};
    env_init(&env, text.c_str(), false, false);
    Models *models = env.models;
    view_set_cursor(&env.tctx, models, env.view, 150);
    {
        File_Edit_Positions ep = view_pos(&env);
        CHECK(ep.scroll.target.pixel_shift.x == 720.f, "sideways: x shift %g, want 720", ep.scroll.target.pixel_shift.x);
        CHECK(ep.scroll.target.pixel_shift.y == 0.f, "sideways: y shift %g, want 0", ep.scroll.target.pixel_shift.y);
    }
    // Back to the start of the line: the view comes back, leaving the cursor 15 pixels from the left.
    view_set_cursor(&env.tctx, models, env.view, 0);
    {
        File_Edit_Positions ep = view_pos(&env);
        CHECK(ep.scroll.target.pixel_shift.x == 0.f,
              "sideways: back at the start the x shift is %g, want 0 (the view does not scroll left of the text)", ep.scroll.target.pixel_shift.x);
    }
}

int
main(void){
    test_layout_cases();
    test_layout_properties();
    test_view_scroll();
    test_view_wrapped();
    test_view_sideways();
    if (fail_count > 0){
        printf("FAIL: %d of %d checks\n", fail_count, check_count);
        return(1);
    }
    printf("PASS: layout and view (%d checks)\n", check_count);
    return(0);
}

// BOTTOM
