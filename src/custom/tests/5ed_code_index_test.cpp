#include "core/tests/5ed_golden_core.cpp"
#include "custom/5ed_default_include.cpp"

void
custom_layer_init(Application_Links *){
    (void)&set_all_default_hooks;
}

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>

global std::string dump;
global i32 nest_count = 0;

function void
dump_nest(Code_Index_Nest *nest, i32 depth){
    char line[256];
    snprintf(line, sizeof(line), "%*snest kind=%d closed=%d open=%lld..%lld close=%lld..%lld\n",
             depth*2, "", nest->kind, nest->is_closed,
             (long long)nest->open.min, (long long)nest->open.max,
             (long long)nest->close.min, (long long)nest->close.max);
    dump += line;
    nest_count += 1;
    for (Code_Index_Nest *child = nest->nest_list.first; child != 0; child = child->next){
        dump_nest(child, depth + 1);
    }
}

function u64
fnv1a(std::string &s){
    u64 h = 14695981039346656037ull;
    for (size_t i = 0; i < s.size(); i += 1){
        h ^= (u8)s[i];
        h *= 1099511628211ull;
    }
    return(h);
}

function i32
max_nest_depth(Code_Index_Nest_List *list){
    i32 result = 0;
    Code_Index_Nest *nest = list->first;
    i32 depth = (nest != 0)?1:0;
    for (;nest != 0;){
        result = Max(result, depth);
        if (nest->nest_list.first != 0){
            nest = nest->nest_list.first;
            depth += 1;
            continue;
        }
        for (;nest != 0 && nest->next == 0;){
            nest = nest->parent;
            depth -= 1;
        }
        if (nest != 0){
            nest = nest->next;
        }
    }
    return(result);
}

function b32
deep_nesting_is_bounded(Application_Links *app, const char *prefix, const char *unit, i32 count){
    std::string text = prefix;
    for (i32 i = 0; i < count; i += 1){
        text += unit;
    }
    Arena arena = make_arena_system(KB(16));
    String_Const_u8 contents = SCu8((u8*)text.data(), (u64)text.size());
    Token_List list = lex_full_input_cpp(&arena, contents);
    Token_Array tokens = token_array_from_list(&arena, &list);
    Code_Index_File *index = push_array_zero(&arena, Code_Index_File, 1);
    Generic_Parse_State state = {};
    generic_parse_init(app, &arena, contents, &tokens, &state);
    state.do_cpp_parse = true;
    generic_parse_full_input_breaks(index, &state, max_i32);
    i32 depth = max_nest_depth(&index->nest_list);
    b32 result = (depth > 0 && depth <= generic_parse_max_nest_depth + 1 &&
                  state.scope_counter == 0 && state.paren_counter == 0);
    if (!result){
        printf("FAIL: %d x '%s' after '%s' nests %d deep\n", count, unit, prefix, depth);
    }
    linalloc_clear(&arena);
    return(result);
}

int
main(int argc, char **argv){
    if (argc < 3){
        printf("FAIL: usage test_code_index <golden-file> <input-file>...\n");
        return(1);
    }
    Application_Links app_value = golden_app_make();
    Application_Links *app = &app_value;
    default_framework_init(app);
    b32 bounded = true;
    bounded = deep_nesting_is_bounded(app, "", "{", 1000000) && bounded;
    bounded = deep_nesting_is_bounded(app, "", "(", 1000000) && bounded;
    bounded = deep_nesting_is_bounded(app, "", "{(", 500000) && bounded;
    bounded = deep_nesting_is_bounded(app, "", "f(){", 250000) && bounded;
    bounded = deep_nesting_is_bounded(app, "#define X ", "{(\\\n", 250000) && bounded;
    if (!bounded){
        return(1);
    }
    std::string summary;
    std::string full;
    for (i32 i = 2; i < argc; i += 1){
        FILE *file = fopen(argv[i], "rb");
        if (file == 0){
            printf("FAIL: cannot read %s\n", argv[i]);
            return(1);
        }
        std::string text;
        char chunk[4096];
        for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), file)) > 0;){
            text.append(chunk, n);
        }
        fclose(file);

        Arena arena = make_arena_system(KB(16));
        String_Const_u8 contents = SCu8((u8*)text.data(), (u64)text.size());
        Token_List list = lex_full_input_cpp(&arena, contents);
        Token_Array tokens = token_array_from_list(&arena, &list);
        Code_Index_File *index = push_array_zero(&arena, Code_Index_File, 1);
        Generic_Parse_State state = {};
        generic_parse_init(app, &arena, contents, &tokens, &state);
        state.do_cpp_parse = true;
        generic_parse_full_input_breaks(index, &state, max_i32);

        dump.clear();
        nest_count = 0;
        for (Code_Index_Nest *nest = index->nest_list.first; nest != 0; nest = nest->next){
            dump_nest(nest, 0);
        }
        i32 note_count = 0;
        for (Code_Index_Note *note = index->note_list.first; note != 0; note = note->next){
            char line[256];
            snprintf(line, sizeof(line), "note kind=%lld pos=%lld..%lld parent=%d text=",
                     (long long)note->note_kind, (long long)note->pos.min, (long long)note->pos.max,
                     note->parent != 0);
            dump += line;
            dump.append((char*)note->text.str, (size_t)note->text.size);
            dump += "\n";
            note_count += 1;
        }
        char *base = strrchr(argv[i], '/');
        base = (base != 0)?(base + 1):(argv[i]);
        char line[512];
        snprintf(line, sizeof(line), "%s tokens=%lld nests=%d notes=%d hash=%016llx\n",
                 base, (long long)tokens.count, nest_count, note_count, (unsigned long long)fnv1a(dump));
        summary += line;
        full += std::string("== ") + base + "\n" + dump;
        linalloc_clear(&arena);
    }

    char *dump_path = getenv("FIVEED_CODE_INDEX_DUMP");
    if (dump_path != 0){
        FILE *out = fopen(dump_path, "wb");
        if (out != 0){
            fwrite(full.data(), 1, full.size(), out);
            fclose(out);
        }
    }

    char *update = getenv("FIVEED_GOLDEN_UPDATE");
    if (update != 0 && strcmp(update, "1") == 0){
        FILE *out = fopen(argv[1], "wb");
        if (out == 0){
            printf("FAIL: cannot write %s\n", argv[1]);
            return(1);
        }
        fwrite(summary.data(), 1, summary.size(), out);
        fclose(out);
        printf("wrote %s\n", argv[1]);
        return(0);
    }
    std::string golden;
    FILE *in = fopen(argv[1], "rb");
    if (in == 0){
        printf("FAIL: cannot read %s\n", argv[1]);
        return(1);
    }
    char chunk[4096];
    for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), in)) > 0;){
        golden.append(chunk, n);
    }
    fclose(in);
    if (golden != summary){
        printf("FAIL: the code index differs from %s\n--- golden\n%s--- now\n%s", argv[1], golden.c_str(), summary.c_str());
        return(1);
    }
    printf("PASS: %d inputs equal the golden file\n", argc - 2);
    return(0);
}
