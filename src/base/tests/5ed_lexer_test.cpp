#include "base/5ed_base.cpp"
#include "custom/tests/5ed_project_file_stubs.cpp"

#include <stdio.h>
#include <string.h>
#include <string>
#include <vector>

global b32 verbose = false;

#include "base/tests/5ed_check.h"

struct Lexed{
    Arena arena;
    std::string source;
    std::vector<Token> tokens;
};

function void
lex(Lexed *out, const std::string &source){
    out->source = source;
    out->arena = make_arena_system();
    String_Const_u8 input = SCu8((u8*)out->source.data(), out->source.size());
    Token_List list = lex_full_input_cpp(&out->arena, input);
    out->tokens.clear();
    for (Token_Block *block = list.first; block != 0; block = block->next){
        for (i64 i = 0; i < block->count; i += 1){
            out->tokens.push_back(block->tokens[i]);
        }
    }
}

function std::string
lexeme(Lexed *lexed, Token *token){
    return(lexed->source.substr((size_t)token->pos, (size_t)token->size));
}

function void
check_invariants(Lexed *lexed, const char *what){
    i64 pos = 0;
    b32 ok = true;
    for (size_t i = 0; i < lexed->tokens.size(); i += 1){
        Token *token = &lexed->tokens[i];
        if (token->pos != pos || token->size < 0 || (token->size == 0 && token->kind != TokenBaseKind_EOF)){
            printf("  %s: token %zu at %lld size %lld, expected start %lld\n", what, i,
                   (long long)token->pos, (long long)token->size, (long long)pos);
            ok = false;
            break;
        }
        pos += token->size;
    }
    CHECK(ok, "%s: tokens are not contiguous", what);
    CHECK(pos == (i64)lexed->source.size(), "%s: tokens cover %lld of %zu bytes", what,
          (long long)pos, lexed->source.size());
    CHECK(!lexed->tokens.empty() && lexed->tokens.back().kind == TokenBaseKind_EOF, "%s: no EOF token", what);
}

struct Expect{
    Token_Base_Kind kind;
    const char *text;
};

function void
check_tokens(const char *what, const std::string &source, Expect *expected, i32 count){
    Lexed lexed = {};
    lex(&lexed, source);
    check_invariants(&lexed, what);
    std::vector<Token> tokens;
    for (size_t i = 0; i < lexed.tokens.size(); i += 1){
        if (verbose){
            printf("  %s: kind %d sub %d flags %d '%s'\n", what, (int)lexed.tokens[i].kind,
                   (int)lexed.tokens[i].sub_kind, (int)lexed.tokens[i].flags,
                   lexeme(&lexed, &lexed.tokens[i]).c_str());
        }
        if (lexed.tokens[i].kind != TokenBaseKind_Whitespace && lexed.tokens[i].kind != TokenBaseKind_EOF){
            tokens.push_back(lexed.tokens[i]);
        }
    }
    CHECK((i32)tokens.size() == count, "%s: got %zu tokens, want %d", what, tokens.size(), count);
    for (i32 i = 0; i < count && i < (i32)tokens.size(); i += 1){
        std::string text = lexeme(&lexed, &tokens[(size_t)i]);
        CHECK(tokens[(size_t)i].kind == expected[i].kind && text == expected[i].text,
              "%s: token %d is kind %d '%s', want kind %d '%s'", what, i,
              (int)tokens[(size_t)i].kind, text.c_str(), (int)expected[i].kind, expected[i].text);
    }
    linalloc_clear(&lexed.arena);
}

#define EXPECT(name, source, ...) do{ \
Expect expected_[] = {__VA_ARGS__}; \
check_tokens(name, source, expected_, (i32)ArrayCount(expected_)); \
} while(0)

function void
test_basic_tokens(void){
    EXPECT("declaration", "int x = 42;",
           {TokenBaseKind_Keyword, "int"},
           {TokenBaseKind_Identifier, "x"},
           {TokenBaseKind_Operator, "="},
           {TokenBaseKind_LiteralInteger, "42"},
           {TokenBaseKind_StatementClose, ";"});
    EXPECT("function", "void f(int a){ return a; }",
           {TokenBaseKind_Keyword, "void"},
           {TokenBaseKind_Identifier, "f"},
           {TokenBaseKind_ParentheticalOpen, "("},
           {TokenBaseKind_Keyword, "int"},
           {TokenBaseKind_Identifier, "a"},
           {TokenBaseKind_ParentheticalClose, ")"},
           {TokenBaseKind_ScopeOpen, "{"},
           {TokenBaseKind_Keyword, "return"},
           {TokenBaseKind_Identifier, "a"},
           {TokenBaseKind_StatementClose, ";"},
           {TokenBaseKind_ScopeClose, "}"});
    EXPECT("comments", "a // line\n/* block\nacross */ b",
           {TokenBaseKind_Identifier, "a"},
           {TokenBaseKind_Comment, "// line"},
           {TokenBaseKind_Comment, "/* block\nacross */"},
           {TokenBaseKind_Identifier, "b"});
    EXPECT("literals", "0x1F 1.5f 'c' \"a\\\"b\" 10u",
           {TokenBaseKind_LiteralInteger, "0x1F"},
           {TokenBaseKind_LiteralFloat, "1.5f"},
           {TokenBaseKind_LiteralString, "'c'"},
           {TokenBaseKind_LiteralString, "\"a\\\"b\""},
           {TokenBaseKind_LiteralInteger, "10u"});
    EXPECT("operators", "a->b << c == d",
           {TokenBaseKind_Identifier, "a"},
           {TokenBaseKind_Operator, "->"},
           {TokenBaseKind_Identifier, "b"},
           {TokenBaseKind_Operator, "<<"},
           {TokenBaseKind_Identifier, "c"},
           {TokenBaseKind_Operator, "=="},
           {TokenBaseKind_Identifier, "d"});
    EXPECT("preprocessor", "#include <stdio.h>\nint y;",
           {TokenBaseKind_Preprocessor, "#include"},
           {TokenBaseKind_LiteralString, "<stdio.h>"},
           {TokenBaseKind_Keyword, "int"},
           {TokenBaseKind_Identifier, "y"},
           {TokenBaseKind_StatementClose, ";"});
}

function void
test_sub_kinds(void){
    Lexed lexed = {};
    lex(&lexed, "if (a) return;");
    i32 saw_if = 0;
    i32 saw_return = 0;
    for (size_t i = 0; i < lexed.tokens.size(); i += 1){
        if (lexed.tokens[i].sub_kind == TokenCppKind_If){
            saw_if += 1;
            CHECK(lexeme(&lexed, &lexed.tokens[i]) == "if", "sub kind If is the word if");
        }
        if (lexed.tokens[i].sub_kind == TokenCppKind_Return){
            saw_return += 1;
        }
    }
    CHECK(saw_if == 1 && saw_return == 1, "if and return sub kinds (%d, %d)", saw_if, saw_return);
    linalloc_clear(&lexed.arena);
}

function void
test_edge_inputs(void){
    const char *inputs[] = {
        "",
        " ",
        "\n",
        "\r\n\r\n",
        "x",
        "/*",
        "/* unterminated",
        "// no newline",
        "\"unterminated",
        "'",
        "'\\",
        "\"\\",
        "R\"(raw",
        "R\"x(raw)x\" tail",
        "0x",
        "1e",
        "1e+",
        ".5",
        "#",
        "#define",
        "#define A \\\n  1 \\\n  2\nint b;",
        "\\",
        "\t\t  \t",
        "@ $ ` ?",
        "((((((((((",
        "}}}}}}}}",
        "<<=>>= ->* .* ::",
    };
    for (i32 i = 0; i < ArrayCount(inputs); i += 1){
        Lexed lexed = {};
        std::string source = inputs[i];
        lex(&lexed, source);
        char name[64];
        snprintf(name, sizeof(name), "edge input %d", i);
        check_invariants(&lexed, name);
        linalloc_clear(&lexed.arena);
    }
    Lexed lexed = {};
    lex(&lexed, std::string("int a\0b;", 8));
    check_invariants(&lexed, "nul byte");
    linalloc_clear(&lexed.arena);
}

function void
test_resumable(void){
    std::string source =
        "#include <x.h>\n"
        "struct A{ int a; float b = 1.0f; };\n"
        "/* comment */ static const char *s = \"text\"; // end\n"
        "int main(){ return a->b << 2; }\n";
    Lexed whole = {};
    lex(&whole, source);
    check_invariants(&whole, "resumable whole");

    Arena arena = make_arena_system();
    String_Const_u8 input = SCu8((u8*)source.data(), source.size());
    Lex_State_Cpp state = {};
    lex_full_input_cpp_init(&state, input);
    Token_List list = {};
    i32 rounds = 0;
    for (;;){
        rounds += 1;
        if (lex_full_input_cpp_breaks(&arena, &list, &state, 5)){
            break;
        }
        if (rounds > 10000){
            break;
        }
    }
    std::vector<Token> pieces;
    for (Token_Block *block = list.first; block != 0; block = block->next){
        for (i64 i = 0; i < block->count; i += 1){
            pieces.push_back(block->tokens[i]);
        }
    }
    CHECK(rounds > 1 && rounds <= 10000, "lexer ran in %d rounds", rounds);
    CHECK(pieces.size() == whole.tokens.size(), "resumable gives %zu tokens, whole gives %zu",
          pieces.size(), whole.tokens.size());
    b32 same = (pieces.size() == whole.tokens.size());
    for (size_t i = 0; same && i < pieces.size(); i += 1){
        same = (pieces[i].pos == whole.tokens[i].pos && pieces[i].size == whole.tokens[i].size &&
                pieces[i].kind == whole.tokens[i].kind && pieces[i].sub_kind == whole.tokens[i].sub_kind);
    }
    CHECK(same, "resumable tokens differ from the whole lex");
    linalloc_clear(&arena);
    linalloc_clear(&whole.arena);
}

function void
test_token_lookup(void){
    Lexed lexed = {};
    lex(&lexed, "int abc = 12;");
    Token_Array array = {};
    array.tokens = &lexed.tokens[0];
    array.count = (i64)lexed.tokens.size();
    array.max = array.count;
    Token *token = token_from_pos(&array, 5);
    CHECK(token != 0 && lexeme(&lexed, token) == "abc", "token at position 5 is abc");
    token = token_from_pos(&array, 0);
    CHECK(token != 0 && lexeme(&lexed, token) == "int", "token at position 0 is int");
    i64 index = token_index_from_pos(&array, 11);
    CHECK(index >= 0 && index < array.count && lexeme(&lexed, &array.tokens[index]) == "12",
          "token index at position 11 is 12");
    linalloc_clear(&lexed.arena);
}

function std::string
walk_tokens(Lexed *lexed, b32 (*move)(Token_Iterator_Array*), b32 from_end){
    Token_Array array = {};
    array.tokens = &lexed->tokens[0];
    array.count = (i64)lexed->tokens.size();
    array.max = array.count;
    Token_Iterator_Array it = token_iterator_index(0, &array, from_end ? array.count - 1 : 0);
    std::string result;
    for (;;){
        Token *token = token_it_read(&it);
        result += "[" + lexeme(lexed, token) + "]";
        if (!move(&it)){
            break;
        }
    }
    result += "@" + std::to_string(token_it_index(&it));
    return(result);
}

function void
test_token_iterators(void){
    Lexed lexed = {};
    lex(&lexed, "a /*c*/ b // d\nc");
    CHECK(walk_tokens(&lexed, token_it_inc_all, false) == "[a][ ][/*c*/][ ][b][ ][// d][\n][c][]@9", "inc_all: %s", walk_tokens(&lexed, token_it_inc_all, false).c_str());
    CHECK(walk_tokens(&lexed, token_it_inc, false) == "[a][b][c][]@9", "inc: %s", walk_tokens(&lexed, token_it_inc, false).c_str());
    CHECK(walk_tokens(&lexed, token_it_inc_non_whitespace, false) == "[a][/*c*/][b][// d][c][]@9", "inc_non_whitespace: %s", walk_tokens(&lexed, token_it_inc_non_whitespace, false).c_str());
    CHECK(walk_tokens(&lexed, token_it_dec_all, true) == "[][c][\n][// d][ ][b][ ][/*c*/][ ][a]@0", "dec_all: %s", walk_tokens(&lexed, token_it_dec_all, true).c_str());
    CHECK(walk_tokens(&lexed, token_it_dec, true) == "[][c][b][a]@0", "dec: %s", walk_tokens(&lexed, token_it_dec, true).c_str());
    CHECK(walk_tokens(&lexed, token_it_dec_non_whitespace, true) == "[][c][// d][b][/*c*/][a]@0", "dec_non_whitespace: %s", walk_tokens(&lexed, token_it_dec_non_whitespace, true).c_str());
    linalloc_clear(&lexed.arena);
}

function void
test_random_input(u64 seed, i32 rounds){
    const char alphabet[] = "abz09_ \t\n\r#<>(){}[];,.+-*/%&|^!~=?:\"'\\@$`xX.eE";
    u64 state = seed;
    for (i32 round = 0; round < rounds; round += 1){
        state = state*6364136223846793005ull + 1442695040888963407ull;
        i32 length = (i32)((state >> 33) % 96);
        std::string source;
        for (i32 i = 0; i < length; i += 1){
            state = state*6364136223846793005ull + 1442695040888963407ull;
            source.push_back(alphabet[(state >> 33) % (sizeof(alphabet) - 1)]);
        }
        Lexed lexed = {};
        lex(&lexed, source);
        char name[64];
        snprintf(name, sizeof(name), "random %llu/%d", (unsigned long long)seed, round);
        check_invariants(&lexed, name);
        linalloc_clear(&lexed.arena);
        if (fail_count > 5){
            break;
        }
    }
}

int
main(int argc, char **argv){
    for (i32 i = 1; i < argc; i += 1){
        if (strcmp(argv[i], "-v") == 0){
            verbose = true;
        }
    }
    test_basic_tokens();
    test_sub_kinds();
    test_edge_inputs();
    test_resumable();
    test_token_lookup();
    test_token_iterators();
    test_random_input(1, 300);
    test_random_input(7, 300);
    if (fail_count == 0){
        printf("PASS: lexer (%d checks)\n", check_count);
        return(0);
    }
    printf("FAIL: %d of %d checks failed\n", fail_count, check_count);
    return(1);
}
