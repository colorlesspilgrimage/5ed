/*
 * C++ lexer. Also lexes the .5ed config files.
 */

// TOP

// This lexer replaced a generated state machine and gives the same tokens,
// quirks included (src/base/tests/5ed_lexer_golden_test.cpp checks it):
// - A literal prefix (L, u, U, u8, R) is a string prefix only before '"'.
//   L'x' is the identifier L and then a character literal.
// - "#include" turns '<' and '"' into include file names until the end of the
//   line. "#error" turns the rest of the line into one message token.
// - The literal flags (hex, octal, prefixes, character) are cleared after a
//   token, but not when lex_full_input_cpp_breaks stops at max. The next call
//   starts with them still set, so chunked lexing can differ from one call.
// - A line comment that ends in '\' (and any '\r') at the end of the input is
//   not emitted. The call returns true without a token. A later call gives an
//   EOF token that covers the comment.
// - A token that ends because the input ends does not count against max.

#include "base/5ed_base.h"

// literal_flags
enum{
    LexCpp_Hex = 0x1,
    LexCpp_Oct = 0x2,
    LexCpp_Wide = 0x4,
    LexCpp_UTF8 = 0x8,
    LexCpp_UTF16 = 0x10,
    LexCpp_UTF32 = 0x20,
    LexCpp_Char = 0x40,
};

// line_flags: set by a directive, cleared at the next newline.
enum{
    LexCpp_IncludeBody = 0x1,
    LexCpp_ErrorBody = 0x2,
};

// Sorted for the binary search in lex_cpp_keyword.
struct Lex_Cpp_Keyword{
    char *text;
    Token_Cpp_Kind kind;
};

global Lex_Cpp_Keyword lex_cpp_keywords[] = {
    {"alignas", TokenCppKind_AlignAs},
    {"alignof", TokenCppKind_AlignOf},
    {"asm", TokenCppKind_Asm},
    {"bool", TokenCppKind_Bool},
    {"break", TokenCppKind_Break},
    {"case", TokenCppKind_Case},
    {"catch", TokenCppKind_Catch},
    {"char", TokenCppKind_Char},
    {"class", TokenCppKind_Class},
    {"const", TokenCppKind_Const},
    {"const_cast", TokenCppKind_ConstCast},
    {"continue", TokenCppKind_Continue},
    {"decltype", TokenCppKind_DeclType},
    {"default", TokenCppKind_Default},
    {"delete", TokenCppKind_Delete},
    {"do", TokenCppKind_Do},
    {"double", TokenCppKind_Double},
    {"dynamic_cast", TokenCppKind_DynamicCast},
    {"else", TokenCppKind_Else},
    {"enum", TokenCppKind_Enum},
    {"explicit", TokenCppKind_Explicit},
    {"export", TokenCppKind_Export},
    {"extern", TokenCppKind_Extern},
    {"false", TokenCppKind_LiteralFalse},
    {"float", TokenCppKind_Float},
    {"for", TokenCppKind_For},
    {"friend", TokenCppKind_Friend},
    {"goto", TokenCppKind_Goto},
    {"if", TokenCppKind_If},
    {"inline", TokenCppKind_Inline},
    {"int", TokenCppKind_Int},
    {"long", TokenCppKind_Long},
    {"namespace", TokenCppKind_Namespace},
    {"new", TokenCppKind_New},
    {"noexcept", TokenCppKind_NoExcept},
    {"nullptr", TokenCppKind_NullPtr},
    {"operator", TokenCppKind_Operator},
    {"private", TokenCppKind_Private},
    {"protected", TokenCppKind_Protected},
    {"public", TokenCppKind_Public},
    {"register", TokenCppKind_Register},
    {"reinterpret_cast", TokenCppKind_ReinterpretCast},
    {"return", TokenCppKind_Return},
    {"short", TokenCppKind_Short},
    {"signed", TokenCppKind_Signed},
    {"sizeof", TokenCppKind_SizeOf},
    {"static", TokenCppKind_Static},
    {"static_assert", TokenCppKind_StaticAssert},
    {"static_cast", TokenCppKind_StaticCast},
    {"struct", TokenCppKind_Struct},
    {"switch", TokenCppKind_Switch},
    {"template", TokenCppKind_Template},
    {"this", TokenCppKind_This},
    {"thread_local", TokenCppKind_ThreadLocal},
    {"true", TokenCppKind_LiteralTrue},
    {"try", TokenCppKind_Try},
    {"typedef", TokenCppKind_Typedef},
    {"typeid", TokenCppKind_TypeID},
    {"typename", TokenCppKind_Typename},
    {"union", TokenCppKind_Union},
    {"unsigned", TokenCppKind_Unsigned},
    {"using", TokenCppKind_Using},
    {"virtual", TokenCppKind_Virtual},
    {"void", TokenCppKind_Void},
    {"volatile", TokenCppKind_Volatile},
    {"while", TokenCppKind_While},
};

global Lex_Cpp_Keyword lex_cpp_directives[] = {
    {"include", TokenCppKind_PPInclude},
    {"version", TokenCppKind_PPVersion},
    {"define", TokenCppKind_PPDefine},
    {"undef", TokenCppKind_PPUndef},
    {"if", TokenCppKind_PPIf},
    {"ifdef", TokenCppKind_PPIfDef},
    {"ifndef", TokenCppKind_PPIfNDef},
    {"else", TokenCppKind_PPElse},
    {"elif", TokenCppKind_PPElIf},
    {"endif", TokenCppKind_PPEndIf},
    {"error", TokenCppKind_PPError},
    {"import", TokenCppKind_PPImport},
    {"using", TokenCppKind_PPUsing},
    {"line", TokenCppKind_PPLine},
    {"pragma", TokenCppKind_PPPragma},
};

global Token_Base_Kind lex_cpp_base_kinds[] = {
#define X(name, base) TokenBaseKind_##base,
    TOKEN_CPP_KIND_LIST(X)
#undef X
};

// Byte order, shorter string first on a tie. The keyword table is sorted this way.
function i32
lex_cpp_compare(String_Const_u8 a, String_Const_u8 b){
    for (u64 i = 0; i < a.size || i < b.size; i += 1){
        u8 ca = (i < a.size)?a.str[i]:0;
        u8 cb = (i < b.size)?b.str[i]:0;
        if (ca != cb){
            return((ca > cb)?1:-1);
        }
    }
    return(0);
}

function Token_Cpp_Kind
lex_cpp_keyword(String_Const_u8 word){
    i32 first = 0;
    i32 one_past_last = ArrayCount(lex_cpp_keywords);
    while (first < one_past_last){
        i32 mid = (first + one_past_last)/2;
        i32 cmp = lex_cpp_compare(word, SCu8(lex_cpp_keywords[mid].text));
        if (cmp == 0){
            return(lex_cpp_keywords[mid].kind);
        }
        if (cmp < 0){
            one_past_last = mid;
        }
        else{
            first = mid + 1;
        }
    }
    return(TokenCppKind_Identifier);
}

function Token_Cpp_Kind
lex_cpp_directive(String_Const_u8 word){
    for (i32 i = 0; i < ArrayCount(lex_cpp_directives); i += 1){
        if (string_match(word, SCu8(lex_cpp_directives[i].text))){
            return(lex_cpp_directives[i].kind);
        }
    }
    return(TokenCppKind_PPUnknown);
}

function b32
lex_cpp_is_digit(u8 c){
    return(c >= '0' && c <= '9');
}

function b32
lex_cpp_is_hex(u8 c){
    return(lex_cpp_is_digit(c) || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F'));
}

// The characters of a directive name: letters, digits and '_'.
function b32
lex_cpp_is_directive(u8 c){
    return(lex_cpp_is_digit(c) || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_');
}

// Identifiers also take '$' and every byte of a UTF-8 sequence.
function b32
lex_cpp_is_identifier(u8 c){
    return(lex_cpp_is_directive(c) || c == '$' || c >= 0x80);
}

// String and integer kinds come in rows: the plain kind, then one kind for each
// prefix or suffix. These pick the column from the literal flags.
function Token_Cpp_Kind
lex_cpp_prefixed(u32 flags, Token_Cpp_Kind plain){
    if (HasFlag(flags, LexCpp_Wide)){
        return(plain + 1);
    }
    if (HasFlag(flags, LexCpp_UTF8)){
        return(plain + 2);
    }
    if (HasFlag(flags, LexCpp_UTF16)){
        return(plain + 3);
    }
    if (HasFlag(flags, LexCpp_UTF32)){
        return(plain + 4);
    }
    return(plain);
}

// suffix: 1 U, 2 L, 3 UL, 4 LL, 5 ULL.
function Token_Cpp_Kind
lex_cpp_integer(u32 flags, i32 suffix){
    if (HasFlag(flags, LexCpp_Hex)){
        return(TokenCppKind_LiteralIntegerHex + suffix);
    }
    if (HasFlag(flags, LexCpp_Oct)){
        return(TokenCppKind_LiteralIntegerOct + suffix);
    }
    return(TokenCppKind_LiteralInteger + suffix);
}

// Lexes the token at state->ptr and moves state->ptr past it. Sets *at_end when
// the token ended because the input ended. Returns -1 for the line comment
// case in the header: no token, stop.
function i32
lex_cpp_token(Lex_State_Cpp *state, b32 *at_end){
    u8 *p = state->ptr;
    u8 *end = state->opl_ptr;
    i32 kind = TokenCppKind_LexError;
    b32 peeked = true;
    u8 *word = 0;
    u8 *delim = 0;
    u64 delim_size = 0;
    u64 matched = 0;
    u8 c = *p;
    p += 1;

#define NEXT_IS(ch) (p < end && *p == (ch))
    // The token ends before the next character.
#define END(k) do{ kind = (k); goto done; }while(0)
    // The token ends with the next character.
#define EAT(k) do{ p += 1; kind = (k); peeked = false; goto done; }while(0)
    // c is the last character of the token.
#define ONE(k) do{ kind = (k); peeked = false; goto done; }while(0)
#define PAIR(ch, k2, k1) do{ if (NEXT_IS(ch)){ EAT(k2); } END(k1); }while(0)

    switch (c){
        case '\n':{
            state->token_flags &= ~TokenBaseFlag_PreprocessorBody;
            state->line_flags = 0;
        }goto whitespace;
        case ' ': case '\t': case '\r': case '\v': case '\f':{
            if (HasFlag(state->line_flags, LexCpp_ErrorBody)){
                while (p < end && *p != '\n'){
                    p += 1;
                }
                END(TokenCppKind_PPErrorMessage);
            }
        }goto whitespace;

        case '\\':{
            while (NEXT_IS('\r')){
                p += 1;
            }
            PAIR('\n', TokenCppKind_Backslash, TokenCppKind_Backslash);
        }

        case '(': ONE(TokenCppKind_ParenOp);
        case ')': ONE(TokenCppKind_ParenCl);
        case '[': ONE(TokenCppKind_BrackOp);
        case ']': ONE(TokenCppKind_BrackCl);
        case '{': ONE(TokenCppKind_BraceOp);
        case '}': ONE(TokenCppKind_BraceCl);
        case ';': ONE(TokenCppKind_Semicolon);
        case ',': ONE(TokenCppKind_Comma);
        case '?': ONE(TokenCppKind_Ternary);
        case '^': ONE(TokenCppKind_Xor);
        case '~': ONE(TokenCppKind_Tilde);
        case '!': PAIR('=', TokenCppKind_NotEq, TokenCppKind_Not);
        case '%': PAIR('=', TokenCppKind_ModEq, TokenCppKind_Mod);
        case '*': PAIR('=', TokenCppKind_StarEq, TokenCppKind_Star);
        case '=': PAIR('=', TokenCppKind_EqEq, TokenCppKind_Eq);
        case '&': PAIR('&', TokenCppKind_AndAnd, TokenCppKind_And);
        case '|': PAIR('|', TokenCppKind_OrOr, TokenCppKind_Or);
        case ':': PAIR(':', TokenCppKind_ColonColon, TokenCppKind_Colon);
        case '+':{
            if (NEXT_IS('+')){
                EAT(TokenCppKind_PlusPlus);
            }
            PAIR('=', TokenCppKind_PlusEq, TokenCppKind_Plus);
        }
        case '-':{
            if (NEXT_IS('-')){
                EAT(TokenCppKind_MinusMinus);
            }
            if (NEXT_IS('=')){
                EAT(TokenCppKind_MinusEq);
            }
            if (NEXT_IS('>')){
                p += 1;
                PAIR('*', TokenCppKind_ArrowStar, TokenCppKind_Arrow);
            }
            END(TokenCppKind_Minus);
        }
        case '<':{
            if (HasFlag(state->line_flags, LexCpp_IncludeBody)){
                for (; p < end; p += 1){
                    c = *p;
                    if (c == '>'){
                        EAT(TokenCppKind_PPIncludeFile);
                    }
                    if (!((c >= ' ' && c <= ';') || c == '=' || (c >= '?' && c <= '_') || (c >= 'a' && c <= '}'))){
                        break;
                    }
                }
                END(TokenCppKind_LexError);
            }
            if (NEXT_IS('<')){
                p += 1;
                PAIR('=', TokenCppKind_LeftLeftEq, TokenCppKind_LeftLeft);
            }
            if (NEXT_IS('=')){
                p += 1;
                PAIR('>', TokenCppKind_Compare, TokenCppKind_LessEq);
            }
            END(TokenCppKind_Less);
        }
        case '>':{
            if (NEXT_IS('=')){
                EAT(TokenCppKind_GrtrEq);
            }
            if (NEXT_IS('>')){
                p += 1;
                PAIR('=', TokenCppKind_RightRightEq, TokenCppKind_RightRight);
            }
            END(TokenCppKind_Grtr);
        }
        case '.':{
            if (p < end && lex_cpp_is_digit(*p)){
                p += 1;
                goto float_fraction;
            }
            if (NEXT_IS('.')){
                p += 1;
                PAIR('.', TokenCppKind_DotDotDot, TokenCppKind_LexError);
            }
            PAIR('*', TokenCppKind_DotStar, TokenCppKind_Dot);
        }
        case '/':{
            if (NEXT_IS('*')){
                p += 1;
                goto block_comment;
            }
            if (NEXT_IS('/')){
                p += 1;
                goto line_comment;
            }
            PAIR('=', TokenCppKind_DivEq, TokenCppKind_Div);
        }

        case '#':{
            if (HasFlag(state->token_flags, TokenBaseFlag_PreprocessorBody)){
                PAIR('#', TokenCppKind_PPConcat, TokenCppKind_PPStringify);
            }
            while (p < end && (*p == ' ' || *p == '\t' || *p == '\v' || *p == '\f')){
                p += 1;
            }
            if (!(p < end && lex_cpp_is_directive(*p))){
                END(TokenCppKind_LexError);
            }
            state->token_flags |= TokenBaseFlag_PreprocessorBody;
            word = p;
            while (p < end && lex_cpp_is_directive(*p)){
                p += 1;
            }
            kind = lex_cpp_directive(SCu8(word, p));
            if (kind == TokenCppKind_PPInclude){
                state->line_flags |= LexCpp_IncludeBody;
            }
            if (kind == TokenCppKind_PPError){
                state->line_flags |= LexCpp_ErrorBody;
            }
            END(kind);
        }

        case '"':{
            if (HasFlag(state->line_flags, LexCpp_IncludeBody)){
                for (; p < end; p += 1){
                    c = *p;
                    if (c == '"'){
                        EAT(TokenCppKind_PPIncludeFile);
                    }
                    if (!((c >= ' ' && c <= '!') || (c >= '#' && c <= '_') || (c >= 'a' && c <= '}'))){
                        break;
                    }
                }
                END(TokenCppKind_LexError);
            }
        }goto string;
        case '\'':{
            state->literal_flags |= LexCpp_Char;
        }goto string;

        case 'L':{
            state->literal_flags |= LexCpp_Wide;
        }goto prefix;
        case 'U':{
            state->literal_flags |= LexCpp_UTF32;
        }goto prefix;
        case 'u':{
            state->literal_flags |= LexCpp_UTF16;
            if (NEXT_IS('8')){
                p += 1;
                state->literal_flags |= LexCpp_UTF8;
            }
        }goto prefix;
        case 'R': goto raw_prefix;

        case '0':{
            if (p < end && *p >= '0' && *p <= '7'){
                goto octal;
            }
            if (NEXT_IS('x') || NEXT_IS('X')){
                p += 1;
                state->literal_flags |= LexCpp_Hex;
                if (!(p < end && lex_cpp_is_hex(*p))){
                    END(TokenCppKind_LexError);
                }
                while (p < end && lex_cpp_is_hex(*p)){
                    p += 1;
                }
                kind = TokenCppKind_LiteralIntegerHex;
                goto integer_suffix;
            }
        }goto decimal_tail;
        case '1': case '2': case '3': case '4': case '5': case '6': case '7': case '8': case '9':{
            while (p < end && lex_cpp_is_digit(*p)){
                p += 1;
            }
        }goto decimal_tail;

        default:{
            if (c < ' ' || c == '@' || c == '`' || c == 0x7f){
                ONE(TokenCppKind_LexError);
            }
        }goto identifier;
    }

    whitespace:
    for (; p < end; p += 1){
        c = *p;
        if (c == '\n'){
            state->token_flags &= ~TokenBaseFlag_PreprocessorBody;
            state->line_flags = 0;
        }
        else if (!(c == ' ' || c == '\t' || c == '\r' || c == '\v' || c == '\f')){
            break;
        }
    }
    END(TokenCppKind_Whitespace);

    prefix:
    if (NEXT_IS('"')){
        p += 1;
        goto string;
    }
    if (NEXT_IS('R')){
        p += 1;
        goto raw_prefix;
    }
    goto identifier;

    raw_prefix:
    if (NEXT_IS('"')){
        p += 1;
        goto raw_string;
    }
    goto identifier;

    identifier:
    word = state->ptr;
    while (p < end && lex_cpp_is_identifier(*p)){
        p += 1;
    }
    if (HasFlag(state->token_flags, TokenBaseFlag_PreprocessorBody) &&
        string_match(SCu8(word, p), string_u8_litexpr("defined"))){
        END(TokenCppKind_PPDefined);
    }
    END(lex_cpp_keyword(SCu8(word, p)));

    // An escape skips the next character. A newline ends the literal with an error.
    string:
    for (;;){
        if (p == end){
            END(TokenCppKind_LexError);
        }
        c = *p;
        if (c == '\n'){
            END(TokenCppKind_LexError);
        }
        p += 1;
        if (c == '\\'){
            if (p == end){
                END(TokenCppKind_LexError);
            }
            p += 1;
        }
        else if (c == '"' && !HasFlag(state->literal_flags, LexCpp_Char)){
            ONE(lex_cpp_prefixed(state->literal_flags, TokenCppKind_LiteralString));
        }
        else if (c == '\'' && HasFlag(state->literal_flags, LexCpp_Char)){
            ONE(lex_cpp_prefixed(state->literal_flags, TokenCppKind_LiteralCharacter));
        }
    }

    // R"delim( ... )delim"
    raw_string:
    delim = p;
    for (;;){
        if (p == end){
            END(TokenCppKind_LexError);
        }
        c = *p;
        if (c == '('){
            break;
        }
        p += 1;
        if (c == ' ' || c == ')' || c == '\\'){
            ONE(TokenCppKind_LexError);
        }
    }
    delim_size = (u64)(p - delim);
    p += 1;
    for (;;){
        if (p == end){
            END(TokenCppKind_LexError);
        }
        c = *p;
        p += 1;
        if (c != ')'){
            continue;
        }
        for (matched = 0; matched < delim_size && p < end && *p == delim[matched]; matched += 1){
            p += 1;
        }
        if (matched < delim_size && p < end){
            continue;
        }
        if (NEXT_IS('"')){
            EAT(lex_cpp_prefixed(state->literal_flags, TokenCppKind_LiteralStringRaw));
        }
    }

    // A newline in a block comment ends a directive, except right after a '*'.
    block_comment:
    for (;;){
        if (p == end){
            END(TokenCppKind_BlockComment);
        }
        c = *p;
        p += 1;
        if (c == '\n'){
            state->token_flags &= ~TokenBaseFlag_PreprocessorBody;
            state->line_flags &= ~LexCpp_IncludeBody;
        }
        else if (c == '*'){
            for (;;){
                if (p == end){
                    END(TokenCppKind_BlockComment);
                }
                c = *p;
                p += 1;
                if (c == '/'){
                    ONE(TokenCppKind_BlockComment);
                }
                if (c != '*'){
                    break;
                }
            }
        }
    }

    // A '\' (and any '\r') joins the next character to the comment.
    line_comment:
    for (;;){
        if (p == end){
            END(TokenCppKind_LineComment);
        }
        c = *p;
        if (c == '\n'){
            END(TokenCppKind_LineComment);
        }
        p += 1;
        if (c == '\\'){
            while (NEXT_IS('\r')){
                p += 1;
            }
            if (p == end){
                state->ptr = p;
                return(-1);
            }
            p += 1;
        }
    }

    octal:
    while (p < end && *p >= '0' && *p <= '7'){
        p += 1;
        state->literal_flags |= LexCpp_Oct;
    }
    kind = TokenCppKind_LiteralIntegerOct;
    goto integer_suffix;

    decimal_tail:
    if (NEXT_IS('.')){
        p += 1;
        goto float_fraction;
    }
    if (NEXT_IS('e') || NEXT_IS('E')){
        p += 1;
        goto float_exponent;
    }
    kind = TokenCppKind_LiteralInteger;
    goto integer_suffix;

    // U, L, l, UL, LU, LL, ll, ULL, LLU and the other spellings. LL and ll do not mix.
    integer_suffix:
    if (NEXT_IS('u') || NEXT_IS('U')){
        p += 1;
        if (NEXT_IS('L') || NEXT_IS('l')){
            c = *p;
            p += 1;
            PAIR(c, lex_cpp_integer(state->literal_flags, 5), lex_cpp_integer(state->literal_flags, 3));
        }
        END(lex_cpp_integer(state->literal_flags, 1));
    }
    if (NEXT_IS('L') || NEXT_IS('l')){
        c = *p;
        p += 1;
        if (NEXT_IS(c)){
            p += 1;
            if (NEXT_IS('u') || NEXT_IS('U')){
                EAT(lex_cpp_integer(state->literal_flags, 5));
            }
            END(lex_cpp_integer(state->literal_flags, 4));
        }
        if (NEXT_IS('u') || NEXT_IS('U')){
            EAT(lex_cpp_integer(state->literal_flags, 3));
        }
        END(lex_cpp_integer(state->literal_flags, 2));
    }
    END(kind);

    float_fraction:
    while (p < end && lex_cpp_is_digit(*p)){
        p += 1;
    }
    if (!(NEXT_IS('e') || NEXT_IS('E'))){
        goto float_suffix;
    }
    p += 1;
    float_exponent:
    if (NEXT_IS('+') || NEXT_IS('-')){
        p += 1;
    }
    while (p < end && lex_cpp_is_digit(*p)){
        p += 1;
    }
    float_suffix:
    if (NEXT_IS('f') || NEXT_IS('F')){
        EAT(TokenCppKind_LiteralFloat32);
    }
    if (NEXT_IS('l') || NEXT_IS('L')){
        EAT(TokenCppKind_LiteralFloat64);
    }
    END(TokenCppKind_LiteralFloat64);

#undef PAIR
#undef ONE
#undef EAT
#undef END
#undef NEXT_IS

    done:
    *at_end = (peeked && p == end);
    state->ptr = p;
    return(kind);
}

function void
lex_cpp_emit(Arena *arena, Token_List *list, Lex_State_Cpp *state, i32 kind){
    Token token = {};
    token.pos = (i64)(state->emit_ptr - state->base);
    token.size = (i64)(state->ptr - state->emit_ptr);
    token.kind = lex_cpp_base_kinds[kind];
    token.flags = state->token_flags;
    token.sub_kind = (i16)kind;
    token_list_push(arena, list, &token);
    state->emit_ptr = state->ptr;
}

void
lex_full_input_cpp_init(Lex_State_Cpp *state_ptr, String_Const_u8 input){
    block_zero_struct(state_ptr);
    state_ptr->base = input.str;
    state_ptr->emit_ptr = input.str;
    state_ptr->ptr = input.str;
    state_ptr->opl_ptr = input.str + input.size;
}

b32
lex_full_input_cpp_breaks(Arena *arena, Token_List *list, Lex_State_Cpp *state_ptr, u64 max){
    Lex_State_Cpp state = *state_ptr;
    b32 result = false;
    u64 count = 0;
    for (;;){
        if (state.ptr == state.opl_ptr){
            lex_cpp_emit(arena, list, &state, TokenCppKind_EOF);
            state.literal_flags = 0;
            result = true;
            break;
        }
        b32 at_end = false;
        i32 kind = lex_cpp_token(&state, &at_end);
        if (kind < 0){
            result = true;
            break;
        }
        lex_cpp_emit(arena, list, &state, kind);
        count += 1;
        if (!at_end && count == max){
            break;
        }
        state.literal_flags = 0;
    }
    *state_ptr = state;
    return(result);
}

Token_List
lex_full_input_cpp(Arena *arena, String_Const_u8 input){
    Lex_State_Cpp state = {};
    lex_full_input_cpp_init(&state, input);
    Token_List list = {};
    lex_full_input_cpp_breaks(arena, &list, &state, max_u64);
    return(list);
}

// BOTTOM
