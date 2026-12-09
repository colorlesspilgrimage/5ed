/*
5ed_golden_test.cpp - Golden dumps of the shipped bindings, config, themes and project file.
*/

// TOP

// Usage: test_golden <source-root> <out-dir>
// The test loads the shipped *.5ed files with the real loaders of the custom
// layer and writes one text dump per area into <out-dir>:
//   bindings.txt          ship_files/bindings.5ed through dynamic_binding_load_from_file
//                         and setup_essential_mapping (the startup path).
//   bindings-builtin.txt  setup_default_mapping and setup_essential_mapping
//                         (used when bindings.5ed is missing).
//   config.txt            ship_files/config.5ed through load_config_and_apply.
//   themes.txt            the built-in colors and every ship_files/themes/*.5ed
//                         through load_theme_file_into_live_set.
//   project.txt           this repo's project.5ed through the load_project steps.
// scripts/test-golden.sh compares the dumps with src/custom/tests/golden/.
// The test itself fails when a file has a parse error or a binding names an
// unknown command or key.
// It also checks the hooks: after set_all_default_hooks, get_custom_hook and
// the fields the core calls hold each default function.

#include "core/tests/5ed_golden_core.cpp"
#include "custom/5ed_default_include.cpp"

// 5ed_default_bindings.cpp defines this for the real custom layer.
void
custom_layer_init(Application_Links */*app*/){
    // Not called by the test.
}

#include <dirent.h>
#include <string.h>
#include <stdlib.h>

global b32 golden_ok = true;

#define GOLDEN_FAIL(...) do{ golden_ok = false; printf("FAIL: "); printf(__VA_ARGS__); printf("\n"); }while(0)

////////////////////////////////
// Output helpers

function FILE*
golden_open_out(Arena *arena, char *out_dir, const char *name){
    String_Const_u8 path = push_u8_stringf(arena, "%s/%s", out_dir, name);
    FILE *out = fopen((char*)path.str, "wb");
    if (out == 0){
        GOLDEN_FAIL("cannot write %.*s", string_expand(path));
        exit(1);
    }
    return(out);
}

function void
golden_put_string(FILE *out, String_Const_u8 s){
    fputc('"', out);
    for (u64 i = 0; i < s.size; i += 1){
        u8 c = s.str[i];
        if (c == '"' || c == '\\'){
            fprintf(out, "\\%c", c);
        }
        else if (c == '\n'){
            fputs("\\n", out);
        }
        else if (c == '\t'){
            fputs("\\t", out);
        }
        else if (c < 0x20 || c >= 0x7F){
            fprintf(out, "\\x%02X", c);
        }
        else{
            fputc(c, out);
        }
    }
    fputc('"', out);
}

function void
golden_indent(FILE *out, i32 indent){
    for (i32 i = 0; i < indent; i += 1){
        fputs("  ", out);
    }
}

// The message text with the search folder replaced by "<search>/".
function void
golden_put_messages_text(FILE *out, String_Const_u8 text){
    String_Const_u8 dir = SCu8(golden_search_dir);
    fputs("messages:\n", out);
    b32 line_start = true;
    for (u64 j = 0; j < text.size;){
        if (line_start){
            fputs("  | ", out);
            line_start = false;
        }
        String_Const_u8 rest = string_skip(text, j);
        if (dir.size > 0 && string_match(string_prefix(rest, dir.size), dir)){
            fputs("<search>/", out);
            j += dir.size;
        }
        else{
            fputc(text.str[j], out);
            line_start = (text.str[j] == '\n');
            j += 1;
        }
    }
    if (!line_start){
        fputs("\n", out);
    }
}

function void
golden_put_messages(FILE *out, Arena *arena){
    golden_put_messages_text(out, golden_messages_take(arena));
}

////////////////////////////////
// Raw parse dump: every assignment as the parser stored it.

function void
golden_put_rvalue(FILE *out, Config_RValue *r, i32 indent){
    if (r == 0){
        fputs("<null>", out);
        return;
    }
    switch (r->type){
        case ConfigRValueType_LValue:
        {
            if (r->lvalue == 0){
                fputs("ref <null>", out);
            }
            else{
                fprintf(out, "ref %.*s[%d]", string_expand(r->lvalue->identifier), r->lvalue->index);
            }
        }break;
        case ConfigRValueType_Boolean:
        {
            fputs(r->boolean?"bool true":"bool false", out);
        }break;
        case ConfigRValueType_Integer:
        {
            fprintf(out, "int %d (0x%08X)", r->integer, r->uinteger);
        }break;
        case ConfigRValueType_String:
        {
            fputs("string ", out);
            golden_put_string(out, r->string);
        }break;
        case ConfigRValueType_Compound:
        {
            fprintf(out, "compound %d {\n", r->compound->count);
            for (Config_Compound_Element *node = r->compound->first; node != 0; node = node->next){
                golden_indent(out, indent + 1);
                switch (node->l.type){
                    case ConfigLayoutType_Unset: break;
                    case ConfigLayoutType_Identifier:
                    {
                        fprintf(out, ".%.*s = ", string_expand(node->l.identifier));
                    }break;
                    case ConfigLayoutType_Integer:
                    {
                        fprintf(out, ".%d = ", node->l.integer);
                    }break;
                    default:
                    {
                        fprintf(out, ".<layout %d> = ", node->l.type);
                    }break;
                }
                golden_put_rvalue(out, node->r, indent + 1);
                fputs("\n", out);
            }
            golden_indent(out, indent);
            fputs("}", out);
        }break;
        default:
        {
            fprintf(out, "<type %d>", r->type);
        }break;
    }
}

// Parses the text with the real parser and dumps errors and assignments.
function Config*
golden_put_parse(FILE *out, Application_Links *app, Arena *arena, String_Const_u8 label, String_Const_u8 data){
    Config *config = def_config_from_text(app, arena, label, data);
    fprintf(out, "parse %.*s\n", string_expand(label));
    if (config == 0){
        fputs("  no parse result\n", out);
        GOLDEN_FAIL("no parse result for %.*s", string_expand(label));
        return(0);
    }
    if (config->version != 0){
        fprintf(out, "  version %d\n", *config->version);
    }
    else{
        fputs("  version none\n", out);
    }
    fprintf(out, "  errors %d\n", config->errors.count);
    for (Config_Error *error = config->errors.first; error != 0; error = error->next){
        Error_Location loc = get_error_location(app, config->data.str, error->pos);
        fprintf(out, "  error %d:%d %.*s\n", loc.line_number, loc.column_number, string_expand(error->text));
    }
    if (config->errors.count > 0){
        GOLDEN_FAIL("%d parse errors in %.*s", config->errors.count, string_expand(label));
    }
    fprintf(out, "  assignments %d\n", config->count);
    for (Config_Assignment *node = config->first; node != 0; node = node->next){
        golden_indent(out, 1);
        if (node->l != 0){
            fprintf(out, "%.*s[%d] = ", string_expand(node->l->identifier), node->l->index);
        }
        else{
            fputs("<no lvalue> = ", out);
        }
        golden_put_rvalue(out, node->r, 1);
        fputs("\n", out);
    }
    return(config);
}

function String_Const_u8
golden_read_file(Arena *arena, String_Const_u8 path){
    String_Const_u8 z = push_string_copy(arena, path);
    FILE *file = fopen((char*)z.str, "rb");
    if (file == 0){
        GOLDEN_FAIL("cannot open %.*s", string_expand(path));
        exit(1);
    }
    String_Const_u8 data = dump_file_handle(arena, file);
    fclose(file);
    return(data);
}

////////////////////////////////
// Variables dump

function void
golden_put_var(FILE *out, Arena *arena, Variable_Handle var, i32 indent){
    Temp_Memory_Block temp(arena);
    String_Const_u8 key = vars_key_from_var(arena, var);
    String_Const_u8 val = vars_string_from_var(arena, var);
    golden_indent(out, indent);
    fprintf(out, "%.*s = ", string_expand(key));
    golden_put_string(out, val);
    fputs("\n", out);
    for (Variable_Handle child = vars_first_child(var); !vars_is_nil(child); child = vars_next_sibling(child)){
        golden_put_var(out, arena, child, indent + 1);
    }
}

////////////////////////////////
// Mappings

function const char*
golden_command_name(Command_Binding binding){
    const char *result = "<none>";
    if (binding.custom != 0){
        Command_Metadata *meta = get_command_metadata(binding.custom);
        result = (meta != 0)?meta->name:"<not in the command table>";
        if (meta == 0){
            GOLDEN_FAIL("a binding calls a function that is not in the command table");
        }
    }
    return(result);
}

function String_Const_u8
golden_map_name(Arena *arena, Command_Map_ID id){
    String_Const_u8 name = {};
    if (id != 0){
        name = vars_read_string(arena, (String_ID)id);
    }
    if (name.size == 0){
        name = push_u8_stringf(arena, "#%lld", (long long)id);
    }
    return(name);
}

function String_Const_u8
golden_trigger_string(Arena *arena, Command_Trigger *trigger){
    List_String_Const_u8 list = {};
    command_trigger_stringize(arena, &list, trigger);
    return(string_list_flatten(arena, list));
}

struct Golden_Key{
    u64 key;
    Command_Binding_List *list;
};

function int
golden_key_compare(const void *a, const void *b){
    u64 ka = ((Golden_Key*)a)->key;
    u64 kb = ((Golden_Key*)b)->key;
    return((ka < kb)?-1:(ka > kb)?1:0);
}

function int
golden_cstring_compare(const void *a, const void *b){
    return(strcmp(*(const char**)a, *(const char**)b));
}

// For every map: the parent, the text input command, and every binding list in
// key order. A list keeps its order: the first match wins. Then the binding
// that the real lookup (map_get_binding_recursive) returns for each trigger,
// and the triggers that the command lister shows for each command.
function i32
golden_put_mapping(FILE *out, Arena *arena, Mapping *mapping){
    i32 keystroke_count = 0;
    for (Command_Map *map = mapping->first_map; map != 0; map = map->next){
        Temp_Memory_Block temp(arena);
        String_Const_u8 map_name = golden_map_name(arena, map->id);
        fprintf(out, "map %.*s\n", string_expand(map_name));
        if (map->parent != 0){
            String_Const_u8 parent_name = golden_map_name(arena, map->parent);
            fprintf(out, "  parent %.*s\n", string_expand(parent_name));
        }
        fprintf(out, "  text_input -> %s\n", golden_command_name(map->text_input_command));

        Table_u64_u64 *table = &map->event_code_to_binding_list;
        Golden_Key *keys = push_array(arena, Golden_Key, table->slot_count + 1);
        i32 key_count = 0;
        for (u32 i = 0; i < table->slot_count; i += 1){
            u64 k = table->keys[i];
            if (k != table_empty_key && k != table_erased_key){
                keys[key_count].key = k;
                keys[key_count].list = (Command_Binding_List*)IntAsPtr(table->vals[i]);
                key_count += 1;
            }
        }
        qsort(keys, key_count, sizeof(*keys), golden_key_compare);

        for (i32 i = 0; i < key_count; i += 1){
            for (SNode *node = keys[i].list->first; node != 0; node = node->next){
                Command_Modified_Binding *mb = CastFromMember(Command_Modified_Binding, order_node, node);
                Command_Trigger trigger = {};
                trigger.kind = (Input_Event_Kind)(keys[i].key >> 32);
                trigger.sub_code = (u32)(keys[i].key & max_u32);
                trigger.mods = mb->mods;
                if (trigger.kind == InputEventKind_KeyStroke){
                    keystroke_count += 1;
                }
                String_Const_u8 t = golden_trigger_string(arena, &trigger);
                Input_Event event = map_trigger_as_event(&trigger);
                Command_Binding found = map_get_binding_recursive(mapping, map, &event);
                fprintf(out, "  %.*s -> %s", string_expand(t), golden_command_name(mb->binding));
                fprintf(out, " (lookup %s)\n", golden_command_name(found));
            }
        }
    }

    // Triggers by command, as get_command_triggers gives them to the lister.
    fputs("triggers\n", out);
    const char **names = push_array(arena, const char*, command_table_count);
    for (i32 i = 0; i < command_table_count; i += 1){
        names[i] = fcoder_metacmd_table[i].name;
    }
    qsort(names, command_table_count, sizeof(*names), golden_cstring_compare);
    for (i32 i = 0; i < command_table_count; i += 1){
        Command_Metadata *meta = get_command_metadata_from_name(SCu8(names[i]));
        for (Command_Map *map = mapping->first_map; map != 0; map = map->next){
            Temp_Memory_Block temp(arena);
            Command_Trigger_List list = map_get_triggers_non_recursive(0, map, meta->proc);
            if (list.first == 0){
                continue;
            }
            String_Const_u8 map_name = golden_map_name(arena, map->id);
            fprintf(out, "  %s in %.*s:", names[i], string_expand(map_name));
            for (Command_Trigger *t = list.first; t != 0; t = t->next){
                String_Const_u8 s = golden_trigger_string(arena, t);
                fprintf(out, " %.*s", string_expand(s));
            }
            fputs("\n", out);
        }
    }
    return(keystroke_count);
}

// Every binding in the file must name a real command and a real key.
function i32
golden_check_binding_names(Application_Links *app, Arena *arena, String_Const_u8 data){
    i32 count = 0;
    Config *parsed = def_config_from_text(app, arena, str8_lit("bindings.5ed"), data);
    if (parsed == 0){
        GOLDEN_FAIL("bindings.5ed does not parse");
        return(0);
    }
    for (Config_Assignment *assignment = parsed->first; assignment != 0; assignment = assignment->next){
        Config_Get_Result rvalue = config_evaluate_rvalue(parsed, assignment, assignment->r);
        if (rvalue.type != ConfigRValueType_Compound){
            continue;
        }
        for (i32 i = 0;; i += 1){
            Config_Get_Result item = config_compound_item(parsed, rvalue.compound, i);
            if (!item.success){
                break;
            }
            if (item.type != ConfigRValueType_Compound){
                continue;
            }
            String_Const_u8 cmd = {};
            String_Const_u8 key = {};
            config_compound_string_member(parsed, item.compound, str8_lit("cmd"), 0, &cmd);
            config_compound_string_member(parsed, item.compound, str8_lit("key"), 1, &key);
            count += 1;
            if (get_command_metadata_from_name(cmd) == 0){
                GOLDEN_FAIL("bindings.5ed: unknown command \"%.*s\"", string_expand(cmd));
            }
            if (dynamic_binding_key_code_from_string(key) == 0){
                GOLDEN_FAIL("bindings.5ed: unknown key \"%.*s\" for %.*s", string_expand(key), string_expand(cmd));
            }
            for (i32 m = 0; m < 9; m += 1){
                String_Const_u8 mod = {};
                String_Const_u8 mod_name = push_stringf(arena, "mod_%i", m);
                if (config_compound_string_member(parsed, item.compound, mod_name, 2 + m, &mod) &&
                    dynamic_binding_key_code_from_string(mod) == 0){
                    GOLDEN_FAIL("bindings.5ed: unknown modifier \"%.*s\" for %.*s", string_expand(mod), string_expand(cmd));
                }
            }
        }
    }
    return(count);
}

function b32
golden_messages_have(String_Const_u8 text, const char *needle){
    return(string_find_first(text, SCu8(needle), StringMatch_Exact) < text.size);
}

////////////////////////////////

function void
golden_bindings(Application_Links *app, Arena *arena, char *root, char *out_dir){
    FILE *out = golden_open_out(arena, out_dir, "bindings.txt");
    String_Const_u8 path = push_u8_stringf(arena, "%s/ship_files/bindings.5ed", root);
    String_Const_u8 data = golden_read_file(arena, path);
    golden_put_parse(out, app, arena, str8_lit("bindings.5ed"), data);
    i32 file_count = golden_check_binding_names(app, arena, data);

    // The startup path (default_5ed_initialize): the file, then the essentials.
    Thread_Context *tctx = get_thread_context(app);
    String_ID global_map_id = vars_save_string_lit("keys_global");
    String_ID file_map_id = vars_save_string_lit("keys_file");
    String_ID code_map_id = vars_save_string_lit("keys_code");
    mapping_init(tctx, &framework_mapping);
    golden_messages_take(arena);
    if (!dynamic_binding_load_from_file(app, &framework_mapping, str8_lit("bindings.5ed"))){
        GOLDEN_FAIL("dynamic_binding_load_from_file did not load bindings.5ed");
    }
    setup_essential_mapping(&framework_mapping, global_map_id, file_map_id, code_map_id);

    String_Const_u8 messages = golden_messages_take(arena);
    if (golden_messages_have(messages, "Invalid") || golden_messages_have(messages, "required")){
        GOLDEN_FAIL("the bindings loader reported errors:\n%.*s", string_expand(messages));
    }
    golden_put_messages_text(out, messages);
    
    i32 keystroke_count = golden_put_mapping(out, arena, &framework_mapping);
    fprintf(out, "file bindings %d, keystroke bindings in the mapping %d\n", file_count, keystroke_count);
    if (file_count != keystroke_count){
        GOLDEN_FAIL("bindings.5ed has %d bindings, the mapping has %d key strokes", file_count, keystroke_count);
    }
    if (file_count < 100){
        GOLDEN_FAIL("bindings.5ed has only %d bindings", file_count);
    }
    fclose(out);

    // The built-in mapping, used when there is no bindings.5ed.
    out = golden_open_out(arena, out_dir, "bindings-builtin.txt");
    Mapping builtin = {};
    mapping_init(tctx, &builtin);
    setup_default_mapping(&builtin, global_map_id, file_map_id, code_map_id);
    setup_essential_mapping(&builtin, global_map_id, file_map_id, code_map_id);
    golden_put_mapping(out, arena, &builtin);
    fclose(out);
}

// Style properties: a theme that does not set one has today's value, one that sets it has its
// value (kept in range), and the properties with no default say so.
function void
golden_theme_style(Application_Links *app, Arena *arena){
    struct Case{ const char *label; const char *text; i32 border; i32 list_round; i32 cursor_round; i32 shape; f32 fade; f32 paste; f32 reload; };
    Case cases[] = {
        {"no style",       "defcolor_back = 0xFF112233;\n",                      3, -1, -1, 0, 0.33f, 0.667f, 1.5f},
        {"set",            "style_panel_border = 7;\nstyle_list_roundness = 40;\nstyle_cursor_roundness = 0;\n", 7, 40, 0, 0, 0.33f, 0.667f, 1.5f},
        {"too big",        "style_panel_border = 500;\nstyle_list_roundness = 900;\n", 16, 100, -1, 0, 0.33f, 0.667f, 1.5f},
        {"zero",           "style_panel_border = 0;\n",                          0, -1, -1, 0, 0.33f, 0.667f, 1.5f},
        {"cursor and fades", "style_cursor_shape = 2;\nstyle_fade_undo_ms = 0;\nstyle_fade_paste_ms = 9000;\nstyle_fade_reload_ms = 250;\n", 3, -1, -1, 2, 0.f, 5.f, 0.25f},
        {"bad shape",      "style_cursor_shape = 7;\n",                          3, -1, -1, 2, 0.33f, 0.667f, 1.5f},
    };
    for (i32 i = 0; i < (i32)(sizeof(cases)/sizeof(cases[0])); i += 1){
        Case *c = &cases[i];
        Scratch_Block scratch(app, arena);
        Arena color_arena = make_arena_system();
        Color_Table table = make_color_table(app, &color_arena);
        golden_messages_take(scratch);
        Config *parsed = theme_parse__data(app, scratch, str8_lit("style.5ed"), SCu8((u8*)c->text), &color_arena, &table);
        String_Const_u8 messages = golden_messages_take(scratch);
        if (parsed == 0 || parsed->errors.count > 0 || messages.size > 0){
            GOLDEN_FAIL("style case '%s': did not load cleanly: %.*s", c->label, string_expand(messages));
            linalloc_clear(&color_arena);
            continue;
        }
        Color_Table saved = active_color_table;
        active_color_table = table;
        i32 border = theme_style(style_panel_border, 0, 16, -1);
        i32 list_round = theme_style(style_list_roundness, 0, 100, -1);
        i32 cursor_round = theme_style(style_cursor_roundness, 0, 100, -1);
        i32 shape = theme_style(style_cursor_shape, 0, 2, -1);
        f32 fade = theme_fade_seconds(style_fade_undo_ms);
        f32 paste = theme_fade_seconds(style_fade_paste_ms);
        f32 reload = theme_fade_seconds(style_fade_reload_ms);
        active_color_table = saved;
        if (shape != c->shape || fade < c->fade - 0.0001f || fade > c->fade + 0.0001f ||
            paste < c->paste - 0.0001f || paste > c->paste + 0.0001f || reload < c->reload - 0.0001f || reload > c->reload + 0.0001f){
            GOLDEN_FAIL("style case '%s': shape %d fades %.3f %.3f %.3f, expected %d %.3f %.3f %.3f", c->label, shape, fade, paste, reload,
                        c->shape, c->fade, c->paste, c->reload);
        }
        if (border != c->border || list_round != c->list_round || cursor_round != c->cursor_round){
            GOLDEN_FAIL("style case '%s': got %d %d %d, expected %d %d %d", c->label, border, list_round, cursor_round,
                        c->border, c->list_round, c->cursor_round);
        }
        linalloc_clear(&color_arena);
    }
    // The animation properties: off by default, kept in range, and the curve is 0 at 0, 1 at 1
    // and never goes back for any of the three kinds.
    struct Anim{ const char *text; i32 ms; i32 curve; };
    Anim anims[] = {
        {"", 0, 0},
        {"style_anim_cursor_ms = 120;\nstyle_anim_curve = 2;\n", 120, 2},
        {"style_anim_cursor_ms = 90000;\nstyle_anim_curve = 9;\n", 1000, 2},
    };
    for (i32 i = 0; i < (i32)(sizeof(anims)/sizeof(anims[0])); i += 1){
        Scratch_Block scratch(app, arena);
        Arena color_arena = make_arena_system();
        Color_Table table = make_color_table(app, &color_arena);
        golden_messages_take(scratch);
        theme_parse__data(app, scratch, str8_lit("anim.5ed"), SCu8((u8*)anims[i].text), &color_arena, &table);
        golden_messages_take(scratch);
        Color_Table saved = active_color_table;
        active_color_table = table;
        i32 ms = theme_style(style_anim_cursor_ms, 0, 1000, -1);
        i32 curve = theme_style(style_anim_curve, 0, 2, -1);
        for (i32 kind = 0; kind < 3; kind += 1){
            // Make the curve of this kind the active one, then walk it.
            Color_Table with_kind = table;
            with_kind.arrays[style_anim_curve % table.count] = make_colors(&color_arena, kind);
            active_color_table = with_kind;
            f32 prev = theme_ease(0.f);
            if (prev != 0.f || theme_ease(1.f) != 1.f){
                GOLDEN_FAIL("anim curve %d: the ends are %.3f and %.3f", kind, prev, theme_ease(1.f));
            }
            for (i32 step = 1; step <= 100; step += 1){
                f32 e = theme_ease(step/100.f);
                if (e < prev || e < 0.f || e > 1.f){
                    GOLDEN_FAIL("anim curve %d: goes from %.3f to %.3f at %d", kind, prev, e, step);
                    break;
                }
                prev = e;
            }
        }
        active_color_table = saved;
        if (ms != anims[i].ms || curve != anims[i].curve){
            GOLDEN_FAIL("anim case %d: got %d %d, expected %d %d", i, ms, curve, anims[i].ms, anims[i].curve);
        }
        linalloc_clear(&color_arena);
    }
}

// Parsing a theme from text: the version header, unknown names and bad values.
function void
golden_theme_notes(Application_Links *app, Arena *arena){
    struct Case{ const char *label; const char *text; b32 errors; b32 too_new; i32 names; i32 values; b32 applied; };
    Case cases[] = {
        {"no header",       "defcolor_back = 0xFF112233;\n",                                  false, false, 0, 0, true},
        {"version 1",       "version(1);\ndefcolor_back = 0xFF112233;\n",                     false, false, 0, 0, true},
        {"version 2",       "version(2);\ndefcolor_back = 0xFF112233;\n",                     true,  true,  0, 0, false},
        {"unknown name",    "defcolor_back = 0xFF112233;\ndefcolor_nothing = 0xFF000000;\n",  false, false, 1, 0, true},
        {"bad value",       "defcolor_back = 0xFF112233;\ndefcolor_text_default = true;\n",   false, false, 0, 1, true},
    };
    for (i32 i = 0; i < (i32)(sizeof(cases)/sizeof(cases[0])); i += 1){
        Case *c = &cases[i];
        Scratch_Block scratch(app, arena);
        Arena color_arena = make_arena_system();
        Color_Table table = make_color_table(app, &color_arena);
        table.arrays[defcolor_back] = make_colors(&color_arena, 0xFF000000);
        golden_messages_take(scratch);
        Config *parsed = theme_parse__data(app, scratch, str8_lit("case.5ed"), SCu8((u8*)c->text), &color_arena, &table);
        String_Const_u8 messages = golden_messages_take(scratch);
        if (parsed == 0){
            GOLDEN_FAIL("theme case '%s' did not parse", c->label);
            linalloc_clear(&color_arena);
            continue;
        }
        if ((parsed->errors.count > 0) != c->errors){
            GOLDEN_FAIL("theme case '%s': errors %d", c->label, parsed->errors.count);
        }
        if (theme_is_too_new(parsed) != c->too_new){
            GOLDEN_FAIL("theme case '%s': too_new is wrong", c->label);
        }
        if (theme_last_notes.skipped_names != c->names || theme_last_notes.skipped_values != c->values){
            GOLDEN_FAIL("theme case '%s': skipped %d names %d values", c->label, theme_last_notes.skipped_names, theme_last_notes.skipped_values);
        }
        if (c->names + c->values > 0 && messages.size == 0){
            GOLDEN_FAIL("theme case '%s': no warning printed", c->label);
        }
        if (c->names + c->values == 0 && messages.size > 0){
            GOLDEN_FAIL("theme case '%s': printed: %.*s", c->label, string_expand(messages));
        }
        b32 applied = (table.arrays[defcolor_back].vals[0] == 0xFF112233);
        if (applied != c->applied){
            GOLDEN_FAIL("theme case '%s': applied is %d", c->label, applied);
        }
        linalloc_clear(&color_arena);
    }
}

function void
golden_themes(Application_Links *app, Arena *arena, char *root, char *out_dir){
    FILE *out = golden_open_out(arena, out_dir, "themes.txt");

    // Names of the color ids.
    Managed_ID highest = managed_ids_group_highest_id(&api_models(app)->managed_id_set, str8_lit("colors"));
    const char **color_names = push_array_zero(arena, const char*, highest + 1);
#define GOLDEN_COLOR_NAME(group, name) if (string_match(str8_lit(#group), str8_lit("colors")) && name <= highest){ color_names[name] = #name; }
    MANAGED_ID_LIST(GOLDEN_COLOR_NAME)
#undef GOLDEN_COLOR_NAME

    String_Const_u8 dir = push_u8_stringf(arena, "%s/ship_files/themes", root);
    DIR *d = opendir((char*)dir.str);
    if (d == 0){
        GOLDEN_FAIL("cannot open %.*s", string_expand(dir));
        exit(1);
    }
    char *files[256];
    i32 file_count = 0;
    for (struct dirent *e = readdir(d); e != 0; e = readdir(d)){
        String_Const_u8 name = SCu8(e->d_name);
        if (string_match(string_postfix(name, 4), str8_lit(".5ed")) && file_count < 256){
            files[file_count] = (char*)push_string_copy(arena, name).str;
            file_count += 1;
        }
    }
    closedir(d);
    qsort(files, file_count, sizeof(*files), golden_cstring_compare);
    if (file_count < 11){
        GOLDEN_FAIL("only %d themes in %.*s", file_count, string_expand(dir));
    }

    golden_messages_take(arena);
    for (i32 i = 0; i < file_count; i += 1){
        String_Const_u8 path = push_u8_stringf(arena, "%.*s/%s", string_expand(dir), files[i]);
        golden_put_parse(out, app, arena, SCu8(files[i]), golden_read_file(arena, path));
        load_theme_file_into_live_set(app, (char*)path.str);
        String_Const_u8 messages = golden_messages_take(arena);
        if (messages.size > 0){
            GOLDEN_FAIL("loading %s printed:\n%.*s", files[i], string_expand(messages));
        }
    }

    golden_theme_notes(app, arena);
    golden_theme_style(app, arena);

    fprintf(out, "color ids %d\n", (i32)highest);
    Color_Table_Node builtin = {};
    builtin.name = str8_lit("(built-in default)");
    builtin.table = default_color_table;
    builtin.next = global_theme_list.first;
    fprintf(out, "themes %d\n", global_theme_list.count);
    for (Color_Table_Node *node = &builtin; node != 0; node = node->next){
        fprintf(out, "theme %.*s\n", string_expand(node->name));
        Color_Table table = node->table;
        fprintf(out, "  count %d\n", table.count);
        for (i32 id = 0; id < table.count; id += 1){
            Color_Array array = table.arrays[id];
            const char *name = (id <= (i32)highest && color_names[id] != 0)?color_names[id]:"<unnamed>";
            fprintf(out, "  %d %s =", id, name);
            for (i32 k = 0; k < array.count; k += 1){
                fprintf(out, " 0x%08X", array.vals[k]);
            }
            fputs("\n", out);
        }
    }
    fclose(out);
}

function void
golden_config(Application_Links *app, Arena *arena, char *root, char *out_dir){
    FILE *out = golden_open_out(arena, out_dir, "config.txt");
    String_Const_u8 path = push_u8_stringf(arena, "%s/ship_files/config.5ed", root);
    golden_put_parse(out, app, arena, str8_lit("config.5ed"), golden_read_file(arena, path));

    // The real startup step. It finds config.5ed in the search folder.
    golden_messages_take(arena);
    load_config_and_apply(app, &global_config_arena, 0, false);
    golden_put_messages(out, arena);

    Variable_Handle def_config = vars_read_key(vars_get_root(), vars_save_string_lit("def_config"));
    if (vars_is_nil(def_config)){
        GOLDEN_FAIL("load_config_and_apply made no def_config");
    }
    fputs("def_config\n", out);
    golden_put_var(out, arena, def_config, 1);

    // Every value as the getters read it.
    fputs("getters\n", out);
    for (Variable_Handle var = vars_first_child(def_config); !vars_is_nil(var); var = vars_next_sibling(var)){
        Temp_Memory_Block temp(arena);
        String_ID key = vars_key_id_from_var(var);
        String_Const_u8 key_string = vars_key_from_var(arena, var);
        String_Const_u8 s = def_get_config_string(arena, key);
        fprintf(out, "  %.*s: b32 %d, u64 %llu, string ", string_expand(key_string),
                def_get_config_b32(key) != 0, (unsigned long long)def_get_config_u64(app, key));
        golden_put_string(out, s);
        fputs("\n", out);
    }

    // The settings load_config_and_apply writes outside the variables.
    fputs("applied\n", out);
    fprintf(out, "  fcoder_mode %d\n", (i32)fcoder_mode);
    fprintf(out, "  lalt_lctrl_is_altgr %d\n", golden_lalt_lctrl_is_altgr() != 0);
    String_Const_u8 active = str8_lit("<none>");
    if (active_color_table.arrays == default_color_table.arrays){
        active = str8_lit("(built-in default)");
    }
    for (Color_Table_Node *node = global_theme_list.first; node != 0; node = node->next){
        if (node->table.arrays == active_color_table.arrays){
            active = node->name;
        }
    }
    fprintf(out, "  active theme %.*s\n", string_expand(active));
    fclose(out);
}

function void
golden_project(Application_Links *app, Arena *arena, char *root, char *out_dir){
    FILE *out = golden_open_out(arena, out_dir, "project.txt");
    String_Const_u8 path = push_u8_stringf(arena, "%s/project.5ed", root);
    String_Const_u8 data = golden_read_file(arena, path);
    golden_put_parse(out, app, arena, str8_lit("project.5ed"), data);

    // The steps of load_project after the file is found.
    golden_messages_take(arena);
    Config *config = def_config_from_text(app, arena, str8_lit("project.5ed"), data);
    Variable_Handle prj_var = vars_get_nil();
    if (config == 0 || config->version == 0 || *config->version != 2){
        GOLDEN_FAIL("project.5ed has no version(2)");
    }
    else{
        prj_var = def_fill_var_from_config(app, vars_get_root(), vars_save_string_lit("prj_config"), config);
    }
    golden_put_messages(out, arena);
    fputs("prj_config\n", out);
    golden_put_var(out, arena, prj_var, 1);

    // The text that a project write-out (prj_stringize_project) makes.
    String8List list = {};
    prj_stringize_project(app, arena, prj_var, &list);
    String_Const_u8 text = string_list_flatten(arena, list);
    fputs("stringize\n", out);
    fprintf(out, "%.*s", string_expand(text));
    fputs("end stringize\n", out);
    fclose(out);
}

////////////////////////////////
// Hooks

#define GOLDEN_HOOK_COUNT 15

function void
golden_check_hooks(Application_Links */*app*/, const char *when, Void_Func **expect, u64 expect_memory_size){
    Void_Func *core[GOLDEN_HOOK_COUNT] = {};
    u64 memory_size = 0;
    golden_core_hooks(core, &memory_size);
    for (i32 id = 0; id < GOLDEN_HOOK_COUNT; id += 1){
        if (core[id] != expect[id]){
            GOLDEN_FAIL("hooks %s: core hook %d is not the expected function", when, id);
        }
    }
    if (memory_size != expect_memory_size){
        GOLDEN_FAIL("hooks %s: delta rule memory size %llu", when, (unsigned long long)memory_size);
    }
}

function void
golden_hooks(Application_Links *app){
    Void_Func *expect[GOLDEN_HOOK_COUNT] = {};
    expect[HookID_Tick] = (Void_Func*)default_tick;
    expect[HookID_RenderCaller] = (Void_Func*)default_render_caller;
    expect[HookID_WholeScreenRenderCaller] = (Void_Func*)default_whole_screen_render_caller;
    expect[HookID_DeltaRule] = (Void_Func*)fixed_time_cubic_delta;
    expect[HookID_BufferViewerUpdate] = (Void_Func*)default_view_adjust;
    expect[HookID_ViewEventHandler] = (Void_Func*)default_view_input_handler;
    expect[HookID_BufferNameResolver] = (Void_Func*)default_buffer_name_resolution;
    expect[HookID_BeginBuffer] = (Void_Func*)default_begin_buffer;
    expect[HookID_EndBuffer] = (Void_Func*)end_buffer_close_jump_list;
    expect[HookID_NewFile] = (Void_Func*)default_new_file;
    expect[HookID_SaveFile] = (Void_Func*)default_file_save;
    expect[HookID_BufferEditRange] = (Void_Func*)default_buffer_edit_range;
    expect[HookID_BufferRegion] = (Void_Func*)default_buffer_region;
    expect[HookID_Layout] = (Void_Func*)layout_unwrapped;
    expect[HookID_ViewChangeBuffer] = (Void_Func*)default_view_change_buffer;
    u64 memory_size = delta_ctx_size(fixed_time_cubic_delta_memory_size);
    
    Void_Func *none[GOLDEN_HOOK_COUNT] = {};
    golden_check_hooks(app, "at start", none, 0);
    
    set_all_default_hooks(app);
    golden_check_hooks(app, "after set_all_default_hooks", expect, memory_size);
    
    // An id outside Hook_ID changes nothing.
    set_custom_hook(app, -1, (Void_Func*)default_tick);
    set_custom_hook(app, GOLDEN_HOOK_COUNT, (Void_Func*)default_tick);
    golden_check_hooks(app, "after ids outside Hook_ID", expect, memory_size);
    
    // Each hook can be set to null and back, without touching the others.
    for (i32 id = 0; id < GOLDEN_HOOK_COUNT; id += 1){
        Void_Func *saved = expect[id];
        set_custom_hook(app, id, 0);
        expect[id] = 0;
        golden_check_hooks(app, "after a null hook", expect, memory_size);
        set_custom_hook(app, id, saved);
        expect[id] = saved;
    }
    golden_check_hooks(app, "after restoring", expect, memory_size);
    if (golden_ok){
        printf("PASS: hooks\n");
    }
}

int
main(int argc, char **argv){
    if (argc != 3){
        printf("FAIL: usage test_golden <source-root> <out-dir>\n");
        return(1);
    }
    char *root = argv[1];
    char *out_dir = argv[2];

    char *real_root = realpath(root, 0);
    if (real_root == 0){
        printf("FAIL: no source root %s\n", root);
        return(1);
    }
    snprintf(golden_search_dir, sizeof(golden_search_dir), "%s/ship_files/", real_root);

    Application_Links app_value = golden_app_make();
    Application_Links *app = &app_value;
    default_framework_init(app);

    Arena arena = make_arena_malloc();
    golden_themes(app, &arena, real_root, out_dir);
    golden_config(app, &arena, real_root, out_dir);
    golden_bindings(app, &arena, real_root, out_dir);
    golden_project(app, &arena, real_root, out_dir);
    golden_hooks(app);

    if (golden_ok){
        printf("PASS: golden dumps written to %s\n", out_dir);
    }
    return(golden_ok?0:1);
}

// BOTTOM
