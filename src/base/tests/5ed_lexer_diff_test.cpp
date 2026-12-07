/*
5ed_lexer_diff_test.cpp - Differential test of the C++ lexer.
*/

// TOP

// Usage: test_lexer_diff [-n inputs] [-seed s] [-v] <data-dir> [file or dir ...]
// Compares the C++ lexer in 5ed_base (lex_full_input_cpp and
// lex_full_input_cpp_breaks) with the old generated lexer, which this file
// includes in the namespace old_cpp. Both must give the same tokens (pos,
// size, kind, flags, sub_kind, sub_flags) and the same return values.
// Inputs:
//   - every file in <data-dir> and in the other files and dirs,
//   - fixed edge inputs,
//   - -n seeded fuzz inputs (default 100000): random bytes, C++ token soup,
//     slices of the data files, mutated slices of all files.
// Every input is lexed in one call and again in chunks: a seeded random
// max per call of lex_full_input_cpp_breaks. Old and new get the same chunks.

#include "base/5ed_base.h"
#include "base/5ed_lexer_cpp_api.h"

namespace old_cpp{
#include "base/generated/lexer_cpp.h"
#include "base/generated/lexer_cpp.cpp"
}

#include <ftw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <vector>

global b32 verbose = false;
global i64 mismatch_count = 0;
global i64 input_count = 0;
global i64 chunked_count = 0;
global i64 chunk_dependent_count = 0;

////////////////////////////////

struct Rng{
    u64 state;
};

function u64
rng_next(Rng *rng){
    // splitmix64
    rng->state += 0x9E3779B97F4A7C15ull;
    u64 z = rng->state;
    z = (z ^ (z >> 30))*0xBF58476D1CE4E5B9ull;
    z = (z ^ (z >> 27))*0x94D049BB133111EBull;
    return(z ^ (z >> 31));
}

function u64
rng_below(Rng *rng, u64 n){
    return(n == 0 ? 0 : rng_next(rng) % n);
}

////////////////////////////////

struct Run{
    std::vector<Token> tokens;
    std::vector<u8> results;
};

// A chunk schedule. seed 0 lexes the whole input with lex_full_input_cpp.
// Any other seed picks a max for each call of lex_full_input_cpp_breaks.
function u64
schedule_max(Rng *rng){
    switch (rng_below(rng, 6)){
        case 0: return(1);
        case 1: return(2);
        case 2: return(3);
        case 3: return(1 + rng_below(rng, 16));
        case 4: return(1 + rng_below(rng, 1000));
    }
    return(1 + rng_below(rng, 5));
}

function void
collect(Token_List *list, Run *out){
    for (Token_Block *block = list->first; block != 0; block = block->next){
        for (i64 i = 0; i < block->count; i += 1){
            out->tokens.push_back(block->tokens[i]);
        }
    }
}

function void
run_new(Arena *arena, String_Const_u8 input, u64 schedule_seed, Run *out){
    out->tokens.clear();
    out->results.clear();
    if (schedule_seed == 0){
        Token_List list = lex_full_input_cpp(arena, input);
        collect(&list, out);
    }
    else{
        Rng rng = {schedule_seed};
        Lex_State_Cpp state = {};
        lex_full_input_cpp_init(&state, input);
        Token_List list = {};
        for (i32 round = 0; round < 1000000; round += 1){
            b32 done = lex_full_input_cpp_breaks(arena, &list, &state, schedule_max(&rng));
            out->results.push_back((u8)(done != 0));
            if (done){
                break;
            }
        }
        collect(&list, out);
    }
    linalloc_clear(arena);
}

function void
run_old(Arena *arena, String_Const_u8 input, u64 schedule_seed, Run *out){
    out->tokens.clear();
    out->results.clear();
    if (schedule_seed == 0){
        Token_List list = old_cpp::lex_full_input_cpp(arena, input);
        collect(&list, out);
    }
    else{
        Rng rng = {schedule_seed};
        old_cpp::Lex_State_Cpp state = {};
        old_cpp::lex_full_input_cpp_init(&state, input);
        Token_List list = {};
        for (i32 round = 0; round < 1000000; round += 1){
            b32 done = old_cpp::lex_full_input_cpp_breaks(arena, &list, &state, schedule_max(&rng));
            out->results.push_back((u8)(done != 0));
            if (done){
                break;
            }
        }
        collect(&list, out);
    }
    linalloc_clear(arena);
}

function b32
token_equal(Token *a, Token *b){
    return(a->pos == b->pos && a->size == b->size && a->kind == b->kind &&
           a->flags == b->flags && a->sub_kind == b->sub_kind && a->sub_flags == b->sub_flags);
}

function b32
run_equal(Run *a, Run *b){
    if (a->tokens.size() != b->tokens.size() || a->results != b->results){
        return(false);
    }
    for (size_t i = 0; i < a->tokens.size(); i += 1){
        if (!token_equal(&a->tokens[i], &b->tokens[i])){
            return(false);
        }
    }
    return(true);
}

function void
print_escaped(const std::string &text, size_t max){
    for (size_t i = 0; i < text.size() && i < max; i += 1){
        u8 c = (u8)text[i];
        if (c == '\\'){
            printf("\\\\");
        }
        else if (c >= 0x20 && c < 0x7f){
            printf("%c", c);
        }
        else{
            printf("\\x%02x", c);
        }
    }
    if (text.size() > max){
        printf("...");
    }
}

function void
print_token(const char *who, Token *token){
    printf("  %s: pos %lld size %lld kind %d flags %d sub %d (%s) sub_flags %d\n", who,
           (long long)token->pos, (long long)token->size, (int)token->kind, (int)token->flags,
           (int)token->sub_kind,
           (token->sub_kind >= 0 && token->sub_kind < TokenCppKind_COUNT) ? token_cpp_kind_names[token->sub_kind] : "?",
           (int)token->sub_flags);
}

function void
report_mismatch(const char *what, const std::string &text, u64 schedule_seed, Run *a, Run *b){
    mismatch_count += 1;
    if (mismatch_count > 20){
        return;
    }
    printf("MISMATCH: %s, schedule %llu, %zu bytes: \"", what, (unsigned long long)schedule_seed, text.size());
    print_escaped(text, 400);
    printf("\"\n");
    size_t count = Min(a->tokens.size(), b->tokens.size());
    size_t i = 0;
    for (; i < count; i += 1){
        if (!token_equal(&a->tokens[i], &b->tokens[i])){
            break;
        }
    }
    printf("  old %zu tokens, new %zu tokens, old %zu calls, new %zu calls, first difference at %zu\n",
           a->tokens.size(), b->tokens.size(), a->results.size(), b->results.size(), i);
    if (i < a->tokens.size()){
        print_token("old", &a->tokens[i]);
    }
    if (i < b->tokens.size()){
        print_token("new", &b->tokens[i]);
    }
}

global Arena arena_old;
global Arena arena_new;

// Lexes one input whole and in chunks with both lexers.
function void
check_input(const char *what, const std::string &text, u64 schedule_seed){
    String_Const_u8 input = SCu8((u8*)text.data(), text.size());
    Run old_whole = {};
    Run new_whole = {};
    run_old(&arena_old, input, 0, &old_whole);
    run_new(&arena_new, input, 0, &new_whole);
    input_count += 1;
    if (!run_equal(&old_whole, &new_whole)){
        report_mismatch(what, text, 0, &old_whole, &new_whole);
        return;
    }
    if (schedule_seed != 0){
        Run old_chunks = {};
        Run new_chunks = {};
        run_old(&arena_old, input, schedule_seed, &old_chunks);
        run_new(&arena_new, input, schedule_seed, &new_chunks);
        chunked_count += 1;
        if (!run_equal(&old_chunks, &new_chunks)){
            report_mismatch(what, text, schedule_seed, &old_chunks, &new_chunks);
        }
        // Chunks do not always give the tokens of one call: the old lexer
        // keeps literal prefix flags across a break. Count it, do not fail.
        if (old_chunks.tokens.size() != old_whole.tokens.size()){
            chunk_dependent_count += 1;
        }
        else{
            for (size_t i = 0; i < old_whole.tokens.size(); i += 1){
                if (!token_equal(&old_chunks.tokens[i], &old_whole.tokens[i])){
                    chunk_dependent_count += 1;
                    break;
                }
            }
        }
    }
}

////////////////////////////////

struct Corpus_File{
    std::string name;
    std::string text;
};

global std::vector<Corpus_File> data_files;
global std::vector<Corpus_File> other_files;
global std::vector<Corpus_File> *walk_target = 0;

function b32
read_file(const char *name, std::string *out){
    FILE *file = fopen(name, "rb");
    if (file == 0){
        return(false);
    }
    out->clear();
    char buffer[1 << 16];
    for (;;){
        size_t got = fread(buffer, 1, sizeof(buffer), file);
        if (got == 0){
            break;
        }
        out->append(buffer, got);
    }
    fclose(file);
    return(true);
}

function int
walk_callback(const char *path, const struct stat *info, int type, struct FTW *ftw){
    if (type == FTW_F){
        Corpus_File file = {};
        file.name = path;
        if (read_file(path, &file.text)){
            walk_target->push_back(file);
        }
    }
    return(0);
}

function void
load_path(const char *path, std::vector<Corpus_File> *target){
    walk_target = target;
    nftw(path, walk_callback, 16, FTW_PHYS);
}

////////////////////////////////
// Fuzz inputs.

global const char *soup_fragments[] = {
    " ", "  ", "\t", "\n", "\r\n", "\r", "\v", "\f", "\\", "\\\n", "\\\r\n", "\\\r",
    "a", "x", "_", "$", "id", "L", "R", "U", "u", "u8", "LR", "uR", "UR", "u8R", "Lx",
    "int", "if", "else", "return", "static_assert", "thread_local", "true", "false", "defined",
    "nullptr", "sizeof", "alignas", "typeid", "decltype", "operator", "delete",
    "0", "1", "9", "00", "07", "08", "0x", "0X", "0x1F", "0xg", "012", "123", "1'0",
    "u", "U", "l", "L", "ul", "LL", "llu", "ULL", "uLL", "Lu", "lU",
    ".", "..", "...", ".5", "1.", "1.5", "e", "E", "e+", "e-", "1e5", "f", "F",
    "\"", "'", "\"abc\"", "'c'", "\\\"", "\\'", "\\\\", "\\x41", "\\101", "\\u00e9", "\\U0001F600",
    "R\"(", ")\"", "R\"d(", ")d\"", ")d", "(", ")", "d", "R\"", "\"(",
    "/*", "*/", "*", "/", "//", "/**/",
    "#", "##", "#include", "#include <a.h>", "#include \"a.h\"", "<", ">", "#define", "#if",
    "#error", "#pragma", "#elif", "#endif", "#ifdef", "#undef", "#line", "#import", "#using",
    "#version", "#unknown", "# define", "#\tinclude", "#1",
    "{", "}", "[", "]", ";", ":", "::", ",", "?", "~", "!", "!=", "=", "==", "+", "++", "+=",
    "-", "--", "-=", "->", "->*", ".*", "&", "&&", "|", "||", "^", "%", "%=", "*=", "/=",
    "<<", ">>", "<=", ">=", "<=>", "<<=", ">>=", "@", "`",
    "\x7f", "\x01", "\x00", "\xc3\xa9", "\xe2\x82\xac", "\xff",
};

function std::string
fuzz_random_bytes(Rng *rng){
    std::string text;
    u64 length = rng_below(rng, 64);
    for (u64 i = 0; i < length; i += 1){
        text.push_back((char)rng_below(rng, 256));
    }
    return(text);
}

function std::string
fuzz_ascii(Rng *rng){
    // Bytes that matter to the lexer, with more weight on punctuation.
    static const char alphabet[] = "abxzLRUuel09_$ \t\n\r\v\f#<>(){}[];,.+-*/%&|^!~=?:\"'\\@`xXeEfF";
    std::string text;
    u64 length = rng_below(rng, 64);
    for (u64 i = 0; i < length; i += 1){
        text.push_back(alphabet[rng_below(rng, sizeof(alphabet) - 1)]);
    }
    return(text);
}

function std::string
fuzz_soup(Rng *rng){
    std::string text;
    u64 count = rng_below(rng, 24);
    for (u64 i = 0; i < count; i += 1){
        const char *fragment = soup_fragments[rng_below(rng, ArrayCount(soup_fragments))];
        if (fragment[0] == 0){
            text.push_back(0);
        }
        else{
            text.append(fragment);
        }
    }
    return(text);
}

function std::string
fuzz_slice(Rng *rng, std::vector<Corpus_File> *files){
    if (files->empty()){
        return(std::string());
    }
    std::string &source = (*files)[rng_below(rng, files->size())].text;
    u64 length = rng_below(rng, 512);
    u64 start = rng_below(rng, source.size() + 1);
    return(source.substr(start, length));
}

function std::string
fuzz_mutate(Rng *rng, std::vector<Corpus_File> *files){
    std::string text = fuzz_slice(rng, files);
    u64 count = 1 + rng_below(rng, 8);
    for (u64 i = 0; i < count; i += 1){
        u64 at = rng_below(rng, text.size() + 1);
        switch (rng_below(rng, 5)){
            case 0:{
                if (at < text.size()){
                    text[at] = (char)rng_below(rng, 256);
                }
            }break;
            case 1:{
                const char *fragment = soup_fragments[rng_below(rng, ArrayCount(soup_fragments))];
                text.insert(at, fragment[0] == 0 ? std::string(1, 0) : std::string(fragment));
            }break;
            case 2:{
                text.erase(at, rng_below(rng, 16));
            }break;
            case 3:{
                text.insert(at, text.substr(rng_below(rng, text.size() + 1), rng_below(rng, 32)));
            }break;
            case 4:{
                text.resize(at);
            }break;
        }
    }
    return(text);
}

function std::string
fuzz_input(Rng *rng, i32 generator){
    switch (generator){
        case 0: return(fuzz_random_bytes(rng));
        case 1: return(fuzz_ascii(rng));
        case 2: return(fuzz_soup(rng));
        case 3: return(fuzz_slice(rng, &data_files));
        case 4: return(fuzz_mutate(rng, &data_files));
    }
    return(fuzz_mutate(rng, &other_files));
}

global const char *edge_inputs[] = {
    "", " ", "\n", "\r\n\r\n", "x", "/*", "/* unterminated", "// no newline", "\"unterminated",
    "'", "'\\", "\"\\", "R\"(raw", "R\"x(raw)x\" tail", "0x", "1e", "1e+", ".5", "#", "#define",
    "#define A \\\n  1 \\\n  2\nint b;", "\\", "\t\t  \t", "@ $ ` ?", "((((((((((", "}}}}}}}}",
    "<<=>>= ->* .* ::", "// \\", "// \\\r", "// \\\r\r", "x // \\", "#error", "#error x",
    "#include", "#include <", "#include \"", "R\"", "R\"(", "R\"()", "R\")", "u8", "u8R\"(", "..",
    "'a' \"b\"", "0x1 1u", "L1 \"x\"", "#if defined", "/**", "/* *", "#include <a.h> <b.h>",
};

////////////////////////////////

int
main(int argc, char **argv){
    i64 fuzz_count = 100000;
    u64 seed = 1;
    std::vector<const char*> paths;
    for (i32 i = 1; i < argc; i += 1){
        if (strcmp(argv[i], "-v") == 0){
            verbose = true;
        }
        else if (strcmp(argv[i], "-n") == 0 && i + 1 < argc){
            fuzz_count = strtoll(argv[i + 1], 0, 10);
            i += 1;
        }
        else if (strcmp(argv[i], "-seed") == 0 && i + 1 < argc){
            seed = strtoull(argv[i + 1], 0, 10);
            i += 1;
        }
        else{
            paths.push_back(argv[i]);
        }
    }
    if (paths.empty()){
        printf("usage: test_lexer_diff [-n inputs] [-seed s] [-v] <data-dir> [file or dir ...]\n");
        return(1);
    }
    arena_old = make_arena_system();
    arena_new = make_arena_system();

    load_path(paths[0], &data_files);
    for (size_t i = 1; i < paths.size(); i += 1){
        load_path(paths[i], &other_files);
    }
    if (data_files.empty()){
        printf("FAIL: no data files in %s\n", paths[0]);
        return(1);
    }

    Rng rng = {seed};
    i64 file_count = 0;
    std::vector<Corpus_File> *lists[] = {&data_files, &other_files};
    for (i32 l = 0; l < 2; l += 1){
        for (size_t i = 0; i < lists[l]->size(); i += 1){
            Corpus_File *file = &(*lists[l])[i];
            if (verbose){
                printf("file %s (%zu bytes)\n", file->name.c_str(), file->text.size());
            }
            for (i32 k = 0; k < 4; k += 1){
                check_input(file->name.c_str(), file->text, 1 + rng_next(&rng));
            }
            file_count += 1;
        }
    }
    for (i32 i = 0; i < ArrayCount(edge_inputs); i += 1){
        std::string text = edge_inputs[i];
        for (u64 k = 1; k <= 8; k += 1){
            check_input("edge", text, k);
        }
    }
    check_input("nul byte", std::string("int a\0b;", 8), 3);

    i32 generator_count = other_files.empty() ? 5 : 6;
    for (i64 i = 0; i < fuzz_count; i += 1){
        i32 generator = (i32)(i % generator_count);
        std::string text = fuzz_input(&rng, generator);
        char what[32];
        snprintf(what, sizeof(what), "fuzz %d/%lld", generator, (long long)i);
        check_input(what, text, 1 + rng_next(&rng));
        if (mismatch_count > 20){
            break;
        }
    }

    printf("%s: lexer diff: %lld files, %lld inputs, %lld chunked runs, %lld mismatches"
           " (old lexer chunk-dependent on %lld inputs)\n",
           mismatch_count == 0 ? "PASS" : "FAIL",
           (long long)file_count, (long long)input_count, (long long)chunked_count,
           (long long)mismatch_count, (long long)chunk_dependent_count);
    return(mismatch_count == 0 ? 0 : 1);
}

// BOTTOM
