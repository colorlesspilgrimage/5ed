// Default color slots.

// The newest theme file format this 5ed reads. A theme says which one it is written for with
// version(N); at the top, and a theme with no such line is version 1.
#define THEME_VERSION 1

struct Color_Table_Node{
    Color_Table_Node *next;
    String_Const_u8 name;
    Color_Table table;
    // The file the theme was loaded from, watched for changes ("" for the built-in colors).
    String_Const_u8 path;
};

struct Color_Table_List{
    Color_Table_Node *first;
    Color_Table_Node *last;
    i32 count;
};

global Color_Table active_color_table = {};
global Color_Table default_color_table = {};

global Arena global_theme_arena = {};
global Color_Table_List global_theme_list = {};

function Color_Array
finalize_color_array(Color_Table table, u64 id){
    return(table.arrays[id % table.count]);
}

function ARGB_Color
finalize_color(Color_Array array, i32 sub_index){
    ARGB_Color result = 0xFFFFFFFF;
    if (array.count > 0){
        result = array.vals[sub_index % array.count];
    }
    return(result);
}

function ARGB_Color
finalize_color(Color_Table color_table, u64 id, i32 sub_index){
    Color_Array array = finalize_color_array(color_table, id);
    return(finalize_color(array, sub_index));
}

function Color_Array
finalize_color_array(u64 id){
	return(finalize_color_array(active_color_table, id));
}

function ARGB_Color
finalize_color(u64 id, i32 sub_index){
	return(finalize_color(active_color_table, id, sub_index));
}

function Color_Array
make_colors(Arena *arena, ARGB_Color color){
    Color_Array result = {};
    result.count = 1;
    result.vals = push_array(arena, ARGB_Color, 1);
    result.vals[0] = color;
    return(result);
}

function Color_Array
make_colors(Arena *arena, ARGB_Color c1, ARGB_Color c2){
    Color_Array result = {};
    result.count = 2;
    result.vals = push_array(arena, ARGB_Color, 2);
    result.vals[0] = c1;
    result.vals[1] = c2;
    return(result);
}

function Color_Array
make_colors(Arena *arena, ARGB_Color c1, ARGB_Color c2, ARGB_Color c3, ARGB_Color c4){
    Color_Array result = {};
    result.count = 4;
    result.vals = push_array(arena, ARGB_Color, 4);
    result.vals[0] = c1;
    result.vals[1] = c2;
    result.vals[2] = c3;
    result.vals[3] = c4;
    return(result);
}

function Color_Array
make_colors(Arena *arena, ARGB_Color *colors, i32 count){
    Color_Array result = {};
    result.count = count;
    result.vals = push_array_write(arena, ARGB_Color, count, colors);
    return(result);
}

function Color_Table
make_color_table(Application_Links *app, Arena *arena){
    Managed_ID highest_color_id = managed_ids_group_highest_id(&api_models(app)->managed_id_set, string_u8_litexpr("colors"));
    Color_Table result = {};
    result.count = (u32)(clamp_top(highest_color_id + 1, max_u32));
    result.arrays = push_array(arena, Color_Array, result.count);
    u32 *dummy = push_array(arena, u32, 1);
    *dummy = 0xFF990099;
    for (i32 i = 0; i < result.count; i += 1){
        result.arrays[i].vals = dummy;
        result.arrays[i].count = 1;
    }
    return(result);
}

// The non-color look of a theme. A style property is an entry of the color table whose value is
// one integer, in pixels at scale 1 (the roundness values are percents), so a theme sets it with
// style_name = 3; and it loads, reloads and switches with the colors. THEME_STYLE_UNSET means the
// theme does not say, and the config value stays in use.
#define THEME_STYLE_UNSET 0xFFFFFFFFu

struct Theme_Style_Default{
    Managed_ID *id;
    u32 value;
};

function void
theme_style_defaults(Color_Table *table, Arena *arena){
    Theme_Style_Default defaults[] = {
        {&style_panel_border, 3},
        {&style_bar_padding, 2},
        {&style_bar_text_inset, 2},
        {&style_line_number_padding, 2},
        {&style_list_border, 3},
        {&style_list_text_inset, 3},
        {&style_frame_width, 1},
        {&style_list_roundness, THEME_STYLE_UNSET},
        {&style_cursor_roundness, THEME_STYLE_UNSET},
        {&style_mark_thickness, THEME_STYLE_UNSET},
        {&style_cursor_shape, 0},
        {&style_cursor_width, 2},
        {&style_fade_undo_ms, 330},
        {&style_fade_paste_ms, 667},
        {&style_fade_reload_ms, 1500},
        {&style_shader_fps, 0},
        {&style_anim_cursor_ms, 0},
        {&style_anim_curve, 0},
    };
    for (i32 i = 0; i < (i32)(sizeof(defaults)/sizeof(defaults[0])); i += 1){
        u64 id = *defaults[i].id;
        table->arrays[id % table->count] = make_colors(arena, defaults[i].value);
    }
}

// The value of a style property of the active theme, kept in min..max. With no value in the
// theme, it is fallback.
function i32
theme_style(Managed_ID id, i32 min, i32 max, i32 fallback){
    u32 value = finalize_color(id, 0);
    if (value == THEME_STYLE_UNSET){
        return(fallback);
    }
    return(clamp(min, (i32)Min(value, (u32)max), max));
}

// The time of a fade, from a style property in milliseconds. 0 means no fade.
function f32
theme_fade_seconds(Managed_ID id){
    return((f32)theme_style(id, 0, 5000, 0)*0.001f);
}

function f32
theme_style_f32(Managed_ID id, i32 min, i32 max){
    return((f32)theme_style(id, min, max, min));
}

function void
set_default_color_scheme(Application_Links *app){
    if (global_theme_arena.base_allocator == 0){
        global_theme_arena = make_arena_system();
    }
    
    Arena *arena = &global_theme_arena;
    
    default_color_table = make_color_table(app, arena);
    
    default_color_table.arrays[0] = make_colors(arena, 0xFF90B080);
    default_color_table.arrays[defcolor_bar] = make_colors(arena, 0xFF888888);
    default_color_table.arrays[defcolor_base] = make_colors(arena, 0xFF000000);
    default_color_table.arrays[defcolor_pop1] = make_colors(arena, 0xFF3C57DC);
    default_color_table.arrays[defcolor_pop2] = make_colors(arena, 0xFFFF0000);
    default_color_table.arrays[defcolor_back] = make_colors(arena, 0xFF0C0C0C);
    default_color_table.arrays[defcolor_margin] = make_colors(arena, 0xFF181818);
    default_color_table.arrays[defcolor_margin_hover] = make_colors(arena, 0xFF252525);
    default_color_table.arrays[defcolor_margin_active] = make_colors(arena, 0xFF323232);
    default_color_table.arrays[defcolor_list_item] = make_colors(arena, 0xFF181818, 0xFF0C0C0C);
    default_color_table.arrays[defcolor_list_item_hover] = make_colors(arena, 0xFF252525, 0xFF181818);
    default_color_table.arrays[defcolor_list_item_active] = make_colors(arena, 0xFF323232, 0xFF323232);
    default_color_table.arrays[defcolor_cursor] = make_colors(arena, 0xFF00EE00, 0xFFEE7700);
    default_color_table.arrays[defcolor_at_cursor] = make_colors(arena, 0xFF0C0C0C);
    default_color_table.arrays[defcolor_highlight_cursor_line] = make_colors(arena, 0xFF1E1E1E);
    default_color_table.arrays[defcolor_highlight] = make_colors(arena, 0xFFDDEE00);
    default_color_table.arrays[defcolor_at_highlight] = make_colors(arena, 0xFFFF44DD);
    default_color_table.arrays[defcolor_mark] = make_colors(arena, 0xFF494949);
    default_color_table.arrays[defcolor_text_default] = make_colors(arena, 0xFF90B080);
    default_color_table.arrays[defcolor_comment] = make_colors(arena, 0xFF2090F0);
    default_color_table.arrays[defcolor_comment_pop] = make_colors(arena, 0xFF00A000, 0xFFA00000);
    default_color_table.arrays[defcolor_keyword] = make_colors(arena, 0xFFD08F20);
    default_color_table.arrays[defcolor_str_constant] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_char_constant] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_int_constant] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_float_constant] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_bool_constant] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_preproc] = make_colors(arena, 0xFFA0B8A0);
    default_color_table.arrays[defcolor_include] = make_colors(arena, 0xFF50FF30);
    default_color_table.arrays[defcolor_special_character] = make_colors(arena, 0xFFFF0000);
    default_color_table.arrays[defcolor_ghost_character] = make_colors(arena, 0xFF4E5E46);
    default_color_table.arrays[defcolor_highlight_junk] = make_colors(arena, 0xFF3A0000);
    default_color_table.arrays[defcolor_highlight_white] = make_colors(arena, 0xFF003A3A);
    default_color_table.arrays[defcolor_paste] = make_colors(arena, 0xFFDDEE00);
    default_color_table.arrays[defcolor_undo] = make_colors(arena, 0xFF00DDEE);
    default_color_table.arrays[defcolor_back_cycle] = make_colors(arena, 0xFF130707, 0xFF071307, 0xFF070713, 0xFF131307);
    default_color_table.arrays[defcolor_text_cycle] = make_colors(arena, 0xFFA00000, 0xFF00A000, 0xFF0030B0, 0xFFA0A000);
    default_color_table.arrays[defcolor_line_numbers_back] = make_colors(arena, 0xFF101010);
    default_color_table.arrays[defcolor_line_numbers_text] = make_colors(arena, 0xFF404040);
    
    theme_style_defaults(&default_color_table, arena);
    
    active_color_table = default_color_table;
}

function void
set_active_color(Color_Table *table){
    if (table != 0){
        active_color_table = *table;
    }
}

function void
save_theme(Color_Table table, String_Const_u8 name){
    Color_Table_Node *node = push_array(&global_theme_arena, Color_Table_Node, 1);
    sll_queue_push(global_theme_list.first, global_theme_list.last, node);
    global_theme_list.count += 1;
    node->name = push_string_copy(&global_theme_arena, name);
    node->table = table;
}

function void
theme_node_set_path(Color_Table_Node *node, String_Const_u8 path){
    node->path = push_string_copy(&global_theme_arena, path);
}

// A theme file theme-NAME.5ed is saved as "theme-NAME". The name NAME finds it too.
function Color_Table*
get_color_table_by_name(String_Const_u8 name){
    Color_Table *result = 0;
    for (i32 pass = 0; pass < 2 && result == 0; pass += 1){
        for (Color_Table_Node *node = global_theme_list.first;
             node != 0;
             node = node->next){
            String_Const_u8 node_name = node->name;
            if (pass == 1){
                if (!string_match(string_prefix(node_name, 6), string_u8_litexpr("theme-"))){
                    continue;
                }
                node_name = string_skip(node_name, 6);
            }
            if (string_match(node_name, name)){
                result = &node->table;
                break;
            }
        }
    }
    return(result);
}
