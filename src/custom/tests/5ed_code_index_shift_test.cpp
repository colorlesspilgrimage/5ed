/*
5ed_code_index_shift_test.cpp - Differential test of code_index_shift (test_code_index_shift).
*/

// TOP

// Usage: test_code_index_shift <input-file>...
// Each input is parsed twice. One index takes seeded random edits with code_index_shift,
// which moves a whole subtree with one sub_shift. The other takes the same edits with the
// reference below, which changes every nest. After each edit both must hold the same
// positions (read with code_index_nest_open and code_index_nest_close) and
// code_index_get_nest must find the same nest at 64 random positions.

#include "core/tests/5ed_golden_core.cpp"
#include "custom/5ed_default_include.cpp"

// 5ed_default_bindings.cpp defines this for the real custom layer.
void
custom_layer_init(Application_Links */*app*/){
    (void)&set_all_default_hooks;
}

#include <stdio.h>
#include <string>
#include <vector>

// The shift as it was before sub_shift: every nest is visited.
function void
reference_index_shift(i64 *ptr, Range_i64 old_range, u64 new_size){
    i64 i = *ptr;
    if (old_range.min <= i && i < old_range.max){
        *ptr = old_range.first;
    }
    else if (old_range.max <= i){
        *ptr = i + new_size - (old_range.max - old_range.min);
    }
}

function void
reference_shift(Code_Index_Nest_Ptr_Array *array, Range_i64 old_range, u64 new_size){
    for (i32 i = 0; i < array->count; i += 1){
        Code_Index_Nest *nest = array->ptrs[i];
        reference_index_shift(&nest->open.min, old_range, new_size);
        reference_index_shift(&nest->open.max, old_range, new_size);
        if (nest->is_closed){
            reference_index_shift(&nest->close.min, old_range, new_size);
            reference_index_shift(&nest->close.max, old_range, new_size);
        }
        reference_shift(&nest->nest_array, old_range, new_size);
    }
}

// The lookup as it was before the binary search: the first nest of the array that holds pos.
function Code_Index_Nest*
reference_get_nest(Code_Index_Nest_Ptr_Array *array, i64 pos){
    for (i32 i = 0; i < array->count; i += 1){
        Code_Index_Nest *nest = array->ptrs[i];
        if (nest->open.max <= pos && pos <= nest->close.min){
            Code_Index_Nest *sub_nest = reference_get_nest(&nest->nest_array, pos);
            return((sub_nest != 0)?sub_nest:nest);
        }
    }
    return(0);
}

function void
collect(Code_Index_Nest_Ptr_Array *array, std::vector<Code_Index_Nest*> *out){
    for (i32 i = 0; i < array->count; i += 1){
        out->push_back(array->ptrs[i]);
        collect(&array->ptrs[i]->nest_array, out);
    }
}

global u64 rng_state = 88172645463325252ull;
function u64
rng(void){
    rng_state ^= rng_state << 13;
    rng_state ^= rng_state >> 7;
    rng_state ^= rng_state << 17;
    return(rng_state);
}

function Code_Index_File*
parse(Application_Links *app, Arena *arena, String_Const_u8 contents){
    Token_List list = lex_full_input_cpp(arena, contents);
    Token_Array *tokens = push_array_zero(arena, Token_Array, 1);
    *tokens = token_array_from_list(arena, &list);
    Code_Index_File *index = push_array_zero(arena, Code_Index_File, 1);
    Generic_Parse_State *state = push_array_zero(arena, Generic_Parse_State, 1);
    generic_parse_init(app, arena, contents, tokens, state);
    state->do_cpp_parse = true;
    generic_parse_full_input_breaks(index, state, max_i32);
    return(index);
}

int
main(int argc, char **argv){
    if (argc < 2){
        printf("FAIL: usage test_code_index_shift <input-file>...\n");
        return(1);
    }
    Application_Links app_value = golden_app_make();
    Application_Links *app = &app_value;
    default_framework_init(app);
    i64 edits = 0;
    for (i32 arg = 1; arg < argc; arg += 1){
        FILE *file = fopen(argv[arg], "rb");
        if (file == 0){
            printf("FAIL: cannot read %s\n", argv[arg]);
            return(1);
        }
        std::string text;
        char chunk[4096];
        for (size_t n = 0; (n = fread(chunk, 1, sizeof(chunk), file)) > 0;){
            text.append(chunk, n);
        }
        fclose(file);
        String_Const_u8 contents = SCu8((u8*)text.data(), (u64)text.size());
        Arena arena_a = make_arena_system(KB(16));
        Arena arena_b = make_arena_system(KB(16));
        Code_Index_File *a = parse(app, &arena_a, contents);
        Code_Index_File *b = parse(app, &arena_b, contents);
        std::vector<Code_Index_Nest*> list_a;
        std::vector<Code_Index_Nest*> list_b;
        collect(&a->nest_array, &list_a);
        collect(&b->nest_array, &list_b);
        if (list_a.size() != list_b.size() || list_a.empty()){
            printf("FAIL: %s: the two parses differ or have no nests (%zu, %zu)\n", argv[arg], list_a.size(), list_b.size());
            return(1);
        }
        i64 size = (i64)text.size();
        for (i32 round = 0; round < 300; round += 1){
            // Short edits are the common ones, a few are long.
            i64 first = (i64)(rng()%(u64)(size + 1));
            i64 old_size = (rng()%4 == 0)?(i64)(rng()%200):(i64)(rng()%3);
            if (first + old_size > size){
                old_size = size - first;
            }
            u64 new_size = (rng()%4 == 0)?(rng()%200):(rng()%3);
            Range_i64 old_range = Ii64(first, first + old_size);
            code_index_shift(a, old_range, new_size);
            reference_shift(&b->nest_array, old_range, new_size);
            size += (i64)new_size - old_size;
            edits += 1;

            for (size_t i = 0; i < list_a.size(); i += 1){
                Range_i64 open = code_index_nest_open(list_a[i]);
                Range_i64 close = code_index_nest_close(list_a[i]);
                Code_Index_Nest *r = list_b[i];
                if (open.min != r->open.min || open.max != r->open.max ||
                    close.min != r->close.min || close.max != r->close.max){
                    printf("FAIL: %s: round %d, nest %zu: open %lld..%lld close %lld..%lld, expected open %lld..%lld close %lld..%lld (edit %lld..%lld to %llu)\n",
                           argv[arg], round, i,
                           (long long)open.min, (long long)open.max, (long long)close.min, (long long)close.max,
                           (long long)r->open.min, (long long)r->open.max, (long long)r->close.min, (long long)r->close.max,
                           (long long)old_range.min, (long long)old_range.max, (unsigned long long)new_size);
                    return(1);
                }
            }
            for (i32 probe = 0; probe < 64; probe += 1){
                i64 pos = (i64)(rng()%(u64)(size + 1));
                Code_Index_Nest *na = code_index_get_nest(a, pos);
                Code_Index_Nest *nb = reference_get_nest(&b->nest_array, pos);
                i64 ia = -1;
                i64 ib = -1;
                for (size_t i = 0; i < list_a.size(); i += 1){
                    if (list_a[i] == na){ ia = (i64)i; }
                    if (list_b[i] == nb){ ib = (i64)i; }
                }
                if (ia != ib){
                    printf("FAIL: %s: round %d: code_index_get_nest(%lld) found nest %lld, expected %lld\n",
                           argv[arg], round, (long long)pos, (long long)ia, (long long)ib);
                    return(1);
                }
            }
        }
        linalloc_clear(&arena_a);
        linalloc_clear(&arena_b);
    }
    printf("PASS: %d inputs, %lld edits, positions and lookups equal the reference\n", argc - 1, (long long)edits);
    return(0);
}

// BOTTOM
