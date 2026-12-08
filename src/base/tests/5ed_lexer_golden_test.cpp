/*
5ed_lexer_golden_test.cpp - Golden test of the C++ lexer.
*/

// TOP

// Usage: test_lexer_golden [-v] [-write] <data-dir> <golden-file>
// Lexes a fixed corpus with the C++ lexer in 5ed_base and compares digests
// with <golden-file> (src/base/tests/lexer_golden.txt). Each digest covers
// every token field (pos, size, kind, flags, sub_kind, sub_flags) and every
// return value of lex_full_input_cpp_breaks. The corpus:
//   - every file in <data-dir> (src/base/tests/lexer_data/), whole and in
//     4 seeded chunk schedules (a random max for each call),
//   - fixed edge inputs in 8 chunk schedules,
//   - GOLDEN_FUZZ_COUNT inputs from each of 5 seeded fuzz generators:
//     random bytes, lexer-relevant ASCII, C++ token soup, slices of the data
//     files, mutated slices of the data files.
// The digests come from the old generated lexer, which this lexer replaced
// (differential test: 12M fuzz inputs and every file in src/ and ship_files/,
// whole and in chunks, no mismatch). The fuzz digests were regenerated once,
// when the lexer stopped carrying literal flags across chunk breaks; the file
// and edge digests did not change. Changing the corpus, the generators or
// the schedules changes the digests. -write rewrites the file from the current
// lexer: use it only for an intended change of the lexer's behaviour.
// The test also fails when lexing in chunks gives other tokens than one call.

#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <ftw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <vector>
#include <algorithm>

global b32 verbose = false;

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
run_lexer(Arena *arena, String_Const_u8 input, u64 schedule_seed, Run *out){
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

global Arena arena;

////////////////////////////////

struct Corpus_File{
    std::string name;
    std::string text;
};

global std::vector<Corpus_File> data_files;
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
walk_callback(const char *path, const struct stat */*info*/, int type, struct FTW */*ftw*/){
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
    }
    return(fuzz_mutate(rng, &data_files));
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
// FNV-1a over every token field and every return value.
function u64
digest_bytes(u64 h, void *data, u64 size){
    for (u64 i = 0; i < size; i += 1){
        h = (h ^ ((u8*)data)[i])*0x100000001B3ull;
    }
    return(h);
}

function u64
digest_run(u64 h, Run *run){
    u64 count = run->tokens.size();
    h = digest_bytes(h, &count, sizeof(count));
    for (size_t i = 0; i < run->tokens.size(); i += 1){
        Token *t = &run->tokens[i];
        i64 fields[] = {t->pos, t->size, t->kind, t->flags, t->sub_kind, t->sub_flags};
        h = digest_bytes(h, fields, sizeof(fields));
    }
    if (!run->results.empty()){
        h = digest_bytes(h, &run->results[0], run->results.size());
    }
    return(h);
}

// Lexing in chunks must give the tokens of one call. Counted over the corpus.
global i64 chunk_mismatches = 0;

function b32
same_tokens(const Run &a, const Run &b){
    if (a.tokens.size() != b.tokens.size()){
        return(false);
    }
    for (size_t i = 0; i < a.tokens.size(); i += 1){
        const Token &x = a.tokens[i];
        const Token &y = b.tokens[i];
        if (x.pos != y.pos || x.size != y.size || x.kind != y.kind || x.flags != y.flags ||
            x.sub_kind != y.sub_kind || x.sub_flags != y.sub_flags){
            return(false);
        }
    }
    return(true);
}

// The input whole, then in chunks.
function u64
digest_input(u64 h, const std::string &text, u64 schedule_seed){
    String_Const_u8 input = SCu8((u8*)text.data(), text.size());
    Run whole = {};
    run_lexer(&arena, input, 0, &whole);
    h = digest_run(h, &whole);
    Run run = {};
    run_lexer(&arena, input, schedule_seed, &run);
    if (!same_tokens(whole, run)){
        if (chunk_mismatches < 5){
            printf("chunked lexing differs from one call (seed %llu): '%s'\n",
                   (unsigned long long)schedule_seed, text.substr(0, 60).c_str());
        }
        chunk_mismatches += 1;
    }
    return(digest_run(h, &run));
}

#define GOLDEN_FUZZ_COUNT 30000

function std::vector<std::string>
golden_lines(void){
    std::vector<std::string> lines;
    char line[256];
    u64 basis = 0xCBF29CE484222325ull;
    for (size_t i = 0; i < data_files.size(); i += 1){
        u64 h = basis;
        for (u64 k = 1; k <= 4; k += 1){
            h = digest_input(h, data_files[i].text, k);
        }
        std::string name = data_files[i].name;
        name = name.substr(name.find_last_of('/') + 1);
        snprintf(line, sizeof(line), "file %s %016llx", name.c_str(), (unsigned long long)h);
        lines.push_back(line);
    }
    u64 h = basis;
    for (i32 i = 0; i < ArrayCount(edge_inputs); i += 1){
        for (u64 k = 1; k <= 8; k += 1){
            h = digest_input(h, edge_inputs[i], k);
        }
    }
    h = digest_input(h, std::string("int a\0b;", 8), 3);
    snprintf(line, sizeof(line), "edge %016llx", (unsigned long long)h);
    lines.push_back(line);
    for (i32 generator = 0; generator < 5; generator += 1){
        u64 seed = 1000 + generator;
        Rng rng = {seed};
        h = basis;
        for (i32 i = 0; i < GOLDEN_FUZZ_COUNT; i += 1){
            std::string text = fuzz_input(&rng, generator);
            h = digest_input(h, text, 1 + rng_next(&rng));
        }
        snprintf(line, sizeof(line), "fuzz %d %llu %d %016llx", generator, (unsigned long long)seed,
                 GOLDEN_FUZZ_COUNT, (unsigned long long)h);
        lines.push_back(line);
    }
    return(lines);
}

function int
golden_main(const char *golden_name, b32 write){
    if (write){
        std::vector<std::string> lines = golden_lines();
        FILE *file = fopen(golden_name, "wb");
        if (file == 0){
            printf("FAIL: cannot write %s\n", golden_name);
            return(1);
        }
        for (size_t i = 0; i < lines.size(); i += 1){
            fprintf(file, "%s\n", lines[i].c_str());
        }
        fclose(file);
        printf("wrote %zu digests to %s\n", lines.size(), golden_name);
        return(0);
    }
    std::string text;
    if (!read_file(golden_name, &text)){
        printf("FAIL: cannot read %s\n", golden_name);
        return(1);
    }
    std::vector<std::string> expected;
    for (size_t at = 0; at < text.size();){
        size_t nl = text.find('\n', at);
        if (nl == std::string::npos){
            nl = text.size();
        }
        expected.push_back(text.substr(at, nl - at));
        at = nl + 1;
    }
    std::vector<std::string> got = golden_lines();
    i32 bad = 0;
    for (size_t i = 0; i < Max(expected.size(), got.size()); i += 1){
        std::string e = i < expected.size() ? expected[i] : "(none)";
        std::string g = i < got.size() ? got[i] : "(none)";
        if (e != g){
            printf("FAIL: golden line %zu: want '%s', got '%s'\n", i + 1, e.c_str(), g.c_str());
            bad += 1;
        }
        else if (verbose){
            printf("ok %s\n", g.c_str());
        }
    }
    if (chunk_mismatches != 0){
        printf("FAIL: %lld inputs lexed differently in chunks\n", (long long)chunk_mismatches);
        bad += 1;
    }
    printf("%s: lexer golden: %zu digests, %d differ\n", bad == 0 ? "PASS" : "FAIL", got.size(), bad);
    return(bad == 0 ? 0 : 1);
}

////////////////////////////////

function b32
corpus_file_less(const Corpus_File &a, const Corpus_File &b){
    return(a.name < b.name);
}

int
main(int argc, char **argv){
    b32 write = false;
    std::vector<const char*> paths;
    for (i32 i = 1; i < argc; i += 1){
        if (strcmp(argv[i], "-v") == 0){
            verbose = true;
        }
        else if (strcmp(argv[i], "-write") == 0){
            write = true;
        }
        else{
            paths.push_back(argv[i]);
        }
    }
    if (paths.size() != 2){
        printf("usage: test_lexer_golden [-v] [-write] <data-dir> <golden-file>\n");
        return(1);
    }
    arena = make_arena_system();

    load_path(paths[0], &data_files);
    std::sort(data_files.begin(), data_files.end(), corpus_file_less);
    if (data_files.empty()){
        printf("FAIL: no data files in %s\n", paths[0]);
        return(1);
    }
    return(golden_main(paths[1], write));
}

// BOTTOM
