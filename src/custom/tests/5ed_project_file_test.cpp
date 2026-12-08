/*
5ed_project_file_test.cpp - Checks that the config parser accepts project and config files.
*/

// TOP

// Usage: project_file_test <empty-dir> [file.5ed ...]
// The test writes a few small config files into <empty-dir>, then parses them.
// A parse error fails the test.
// The test calls no host API.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"
#include "core/5ed_app_target.cpp"
#include "custom/5ed_default_bindings.cpp"

function b32
test_string_var(Config *config, String_Const_u8 var_name, i32 subscript, String_Const_u8 *var_out){
    Config_Get_Result result = config_var(config, var_name, subscript);
    b32 success = result.success && result.type == ConfigRValueType_String;
    if (success){
        *var_out = result.string;
    }
    return(success);
}

function Config*
test_parse_data(Arena *arena, String8 file_name, String8 data){
    Token_List list = lex_full_input_cpp(arena, data);
    Token_Array array = token_array_from_list(arena, &list);
    Config_Parser ctx = def_config_parser_init(arena, file_name, data, array);
    return(def_config_parser_top(&ctx));
}

function Config*
test_open_config(Arena *arena, String8 file_name){
    FILE *file = fopen((char*)file_name.str, "rb");
    if (file == 0){
        printf("FAIL: cannot open %.*s\n", string_expand(file_name));
        return(0);
    }
    String8 data = data_from_file(arena, file);
    fclose(file);
    Config *config = test_parse_data(arena, file_name, data);
    if (config == 0){
        printf("FAIL: no parse result for %.*s\n", string_expand(file_name));
    }
    return(config);
}

function b32
test_parse_file(Arena *arena, String8 file_name){
    b32 result = false;
    Config *config = test_open_config(arena, file_name);
    if (config == 0){
        result = false;
    }
    else if (config->errors.count > 0){
        printf("FAIL: %d parse errors in %.*s\n", config->errors.count, string_expand(file_name));
        for (Config_Error *error = config->errors.first; error != 0; error = error->next){
            printf("  %.*s\n", string_expand(error->text));
        }
    }
    else{
        printf("PASS: parse %.*s\n", string_expand(file_name));
        result = true;
    }
    return(result);
}

function b32
test_version1_file(Arena *arena, String8 dir){
    b32 ok = true;
    String8 ver_path = push_u8_stringf(arena, "%.*s/version1.5ed", string_expand(dir));
    FILE *vf = fopen((char*)ver_path.str, "wb");
    if (vf == 0){
        printf("FAIL: cannot write version file\n");
        ok = false;
    }
    else{
        fputs("version(1);\nproject_name = \"x\";\n", vf);
        fclose(vf);
        Config *ver = test_open_config(arena, ver_path);
        if (ver == 0 || ver->version == 0 || *ver->version != 1){
            printf("FAIL: version(1) parse\n");
            ok = false;
        }
        else{
            printf("PASS: version(1) parses\n");
        }
    }
    return(ok);
}

function Config*
test_parse_text(Arena *arena, String8 data){
    return(test_parse_data(arena, str8_lit("limits"), data));
}

function String8
test_nested_assign(u8 *dst, i32 depth, b32 put_one){
    u64 n = 0;
    block_copy(dst, "x = ", 4);
    n = 4;
    for (i32 i = 0; i < depth; i += 1){
        dst[n] = '{';
        n += 1;
    }
    if (put_one){
        dst[n] = '1';
        n += 1;
    }
    for (i32 i = 0; i < depth; i += 1){
        dst[n] = '}';
        n += 1;
    }
    dst[n] = ';';
    n += 1;
    return(SCu8(dst, n));
}

// A hostile project.5ed must not use all the stack or memory.
function b32
test_config_limits(Arena *arena){
    b32 ok = true;
    
    // Deep compound nesting is a parse error, not a stack overflow.
    i32 depth = 200000;
    u8 *deep = push_array(arena, u8, depth*2 + 16);
    Config *config = test_parse_text(arena, test_nested_assign(deep, depth, false));
    if (config == 0 || config->errors.count == 0){
        printf("FAIL: deep nesting gave no parse error\n");
        ok = false;
    }
    else{
        printf("PASS: deep nesting is a parse error\n");
    }
    
    config = test_parse_text(arena, test_nested_assign(deep, config_parser_max_depth, true));
    if (config == 0 || config->errors.count != 0){
        printf("FAIL: nesting at the limit gave a parse error\n");
        ok = false;
    }
    else{
        printf("PASS: nesting at the limit parses\n");
    }
    
    // A compound that refers to itself must not recurse without end.
    const char *cycles[] = {
        "version(2);\na = { a };\n",
        "version(2);\na = { b, b };\nb = { a, a };\n",
    };
    for (i32 i = 0; i < ArrayCount(cycles); i += 1){
        config = test_parse_text(arena, SCu8(cycles[i]));
        b32 complete = true;
        if (config == 0 || config->errors.count != 0){
            printf("FAIL: cycle %d parse\n", i);
            ok = false;
            continue;
        }
        def_fill_var_from_config(arena, vars_get_root(), vars_save_string_lit("limits_test"), config, &complete);
        if (complete){
            printf("FAIL: cycle %d dump was not stopped\n", i);
            ok = false;
        }
        else{
            printf("PASS: cycle %d dump is stopped\n", i);
        }
    }
    
    config = test_parse_text(arena, str8_lit("version(2);\nb = 1;\na = { b, { .c = \"x\" } };\n"));
    b32 complete = false;
    if (config != 0){
        def_fill_var_from_config(arena, vars_get_root(), vars_save_string_lit("limits_test"), config, &complete);
    }
    if (!complete){
        printf("FAIL: normal dump was stopped\n");
        ok = false;
    }
    else{
        printf("PASS: normal dump is complete\n");
    }
    return(ok);
}

// A loaded value can hold a newline, a tab or NUL.
// The escaped text must parse back to the same bytes.
function b32
test_escape_round_trip(Arena *arena, String8 dir){
    b32 ok = true;
    u8 raw_bytes[] = {'a', '\n', 'b', '\t', 'c', 0, 'd', '\\', 'e', '"', 'f'};
    String8 raw = SCu8(raw_bytes, sizeof(raw_bytes));
    String8 escaped = prj_escape_string(arena, raw);
    String8 path = push_u8_stringf(arena, "%.*s/escape.5ed", string_expand(dir));
    FILE *file = fopen((char*)path.str, "wb");
    if (file == 0){
        printf("FAIL: cannot write %.*s\n", string_expand(path));
        return(false);
    }
    fprintf(file, "version(2);\nx = \"%.*s\";\ny = \"z\";\n", string_expand(escaped));
    fclose(file);
    Config *config = test_open_config(arena, path);
    String8 got_x = {};
    String8 got_y = {};
    if (config == 0 || config->errors.count > 0){
        printf("FAIL: escaped string does not parse\n");
        ok = false;
    }
    else if (!test_string_var(config, str8_lit("x"), 0, &got_x) || !string_match(got_x, raw) ||
             !test_string_var(config, str8_lit("y"), 0, &got_y) || !string_match(got_y, str8_lit("z"))){
        printf("FAIL: escaped string round trip\n");
        ok = false;
    }
    else{
        printf("PASS: escaped string round trip\n");
    }
    return(ok);
}

// The result is wrapped in single quotes. A single quote becomes '\''.
function b32
test_shell_quote(Arena *arena){
    b32 ok = true;
    struct Quote_Case{
        const char *raw;
        const char *quoted;
    };
    Quote_Case cases[] = {
        {"", "''"},
        {"out dir/a\"b\\c $(x)", "'out dir/a\"b\\c $(x)'"},
        {"it's", "'it'\\''s'"},
        {"''", "''\\'''\\'''"},
    };
    for (i32 i = 0; i < ArrayCount(cases); i += 1){
        String8 got = prj_shell_quote(arena, SCu8(cases[i].raw));
        if (!string_match(got, SCu8(cases[i].quoted))){
            printf("FAIL: shell quote of case %d is %.*s\n", i, string_expand(got));
            ok = false;
        }
    }
    if (ok){
        printf("PASS: shell quote\n");
    }
    return(ok);
}

function b32
test_command_table(void){
    b32 ok = true;
    if (command_table_count <= 200){
        printf("FAIL: command table count %d\n", (i32)command_table_count);
        ok = false;
    }
    for (i32 i = 0; i < command_table_count; i += 1){
        Command_Metadata *entry = &fcoder_metacmd_table[i];
        if (entry->proc == 0){
            printf("FAIL: null proc %s\n", entry->name);
            ok = false;
        }
        if (entry->name_len != (i32)cstring_length(entry->name)){
            printf("FAIL: name length %s\n", entry->name);
            ok = false;
        }
        if (entry->description_len != (i32)cstring_length(entry->description) ||
            entry->description_len <= 0){
            printf("FAIL: description length %s\n", entry->name);
            ok = false;
        }
        for (i32 j = i + 1; j < command_table_count; j += 1){
            if (string_match(SCu8(entry->name), SCu8(fcoder_metacmd_table[j].name))){
                printf("FAIL: duplicate name %s\n", entry->name);
                ok = false;
            }
        }
        Command_Metadata *by_name = get_command_metadata_from_name(SCu8(entry->name));
        if (by_name != entry){
            printf("FAIL: name lookup %s\n", entry->name);
            ok = false;
        }
        Command_Metadata *by_proc = get_command_metadata(entry->proc);
        if (by_proc != entry){
            printf("FAIL: proc lookup %s\n", entry->name);
            ok = false;
        }
    }
    if (get_command_metadata_from_name(SCu8("no_such_command")) != 0){
        printf("FAIL: unknown command lookup\n");
        ok = false;
    }
    Command_Metadata *lister = get_command_metadata_from_name(SCu8("command_lister"));
    Command_Metadata *open = get_command_metadata_from_name(SCu8("interactive_open"));
    Command_Metadata *undo_cmd = get_command_metadata_from_name(SCu8("undo"));
    if (lister == 0 || !lister->is_ui){
        printf("FAIL: command_lister is_ui\n");
        ok = false;
    }
    if (open == 0 || !open->is_ui){
        printf("FAIL: interactive_open is_ui\n");
        ok = false;
    }
    if (undo_cmd == 0 || undo_cmd->is_ui){
        printf("FAIL: undo is_ui\n");
        ok = false;
    }
    if (get_command_metadata_from_name(SCu8("custom_api_documentation")) != 0 ||
        get_command_metadata_from_name(SCu8("command_documentation")) != 0){
        printf("FAIL: removed documentation command is in the table\n");
        ok = false;
    }
    if (ok){
        printf("PASS: command table\n");
    }
    return(ok);
}

int
main(int argc, char **argv){
    if (argc < 2){
        printf("FAIL: usage project_file_test <empty-dir> [file.5ed ...]\n");
        return(1);
    }
    Arena arena = make_arena_malloc();
    b32 ok = test_command_table();
    
    String8 dir = SCu8(argv[1]);
    ok = test_version1_file(&arena, dir) && ok;
    ok = test_shell_quote(&arena) && ok;
    ok = test_config_limits(&arena) && ok;
    ok = test_escape_round_trip(&arena, dir) && ok;
    for (int i = 2; i < argc; i += 1){
        ok = test_parse_file(&arena, SCu8(argv[i])) && ok;
    }
    return(ok?0:1);
}

// BOTTOM
