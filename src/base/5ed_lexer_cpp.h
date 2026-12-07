/*
 * C++ lexer: token sub kinds and the lexer API. The lexer is 5ed_lexer_cpp.cpp.
 */

// TOP

#if !defined(FIVEED_LEXER_CPP_H)
#define FIVEED_LEXER_CPP_H

// X(name, base kind). The order gives the TokenCppKind_ values. Do not reorder.
#define TOKEN_CPP_KIND_LIST(X) \
X(EOF, EOF) X(Whitespace, Whitespace) X(LexError, LexError) \
X(BlockComment, Comment) X(LineComment, Comment) X(Backslash, Whitespace) \
X(LiteralInteger, LiteralInteger) X(LiteralIntegerU, LiteralInteger) X(LiteralIntegerL, LiteralInteger) \
X(LiteralIntegerUL, LiteralInteger) X(LiteralIntegerLL, LiteralInteger) X(LiteralIntegerULL, LiteralInteger) \
X(LiteralIntegerHex, LiteralInteger) X(LiteralIntegerHexU, LiteralInteger) X(LiteralIntegerHexL, LiteralInteger) \
X(LiteralIntegerHexUL, LiteralInteger) X(LiteralIntegerHexLL, LiteralInteger) X(LiteralIntegerHexULL, LiteralInteger) \
X(LiteralIntegerOct, LiteralInteger) X(LiteralIntegerOctU, LiteralInteger) X(LiteralIntegerOctL, LiteralInteger) \
X(LiteralIntegerOctUL, LiteralInteger) X(LiteralIntegerOctLL, LiteralInteger) X(LiteralIntegerOctULL, LiteralInteger) \
X(LiteralFloat32, LiteralFloat) X(LiteralFloat64, LiteralFloat) \
X(LiteralString, LiteralString) X(LiteralStringWide, LiteralString) X(LiteralStringUTF8, LiteralString) \
X(LiteralStringUTF16, LiteralString) X(LiteralStringUTF32, LiteralString) \
X(LiteralStringRaw, LiteralString) X(LiteralStringWideRaw, LiteralString) X(LiteralStringUTF8Raw, LiteralString) \
X(LiteralStringUTF16Raw, LiteralString) X(LiteralStringUTF32Raw, LiteralString) \
X(LiteralCharacter, LiteralString) X(LiteralCharacterWide, LiteralString) X(LiteralCharacterUTF8, LiteralString) \
X(LiteralCharacterUTF16, LiteralString) X(LiteralCharacterUTF32, LiteralString) \
X(PPIncludeFile, LiteralString) X(PPErrorMessage, LiteralString) X(KeywordGeneric, Keyword) \
X(BraceOp, ScopeOpen) X(BraceCl, ScopeClose) \
X(ParenOp, ParentheticalOpen) X(BrackOp, ParentheticalOpen) \
X(ParenCl, ParentheticalClose) X(BrackCl, ParentheticalClose) \
X(Semicolon, StatementClose) X(Colon, StatementClose) \
X(DotDotDot, Operator) X(ColonColon, Operator) X(PlusPlus, Operator) X(MinusMinus, Operator) \
X(Dot, Operator) X(Arrow, Operator) X(Plus, Operator) X(Minus, Operator) X(Not, Operator) \
X(Tilde, Operator) X(Star, Operator) X(And, Operator) X(DotStar, Operator) X(ArrowStar, Operator) \
X(Div, Operator) X(Mod, Operator) X(LeftLeft, Operator) X(RightRight, Operator) X(Compare, Operator) \
X(Less, Operator) X(LessEq, Operator) X(Grtr, Operator) X(GrtrEq, Operator) X(EqEq, Operator) \
X(NotEq, Operator) X(Xor, Operator) X(Or, Operator) X(AndAnd, Operator) X(OrOr, Operator) \
X(Ternary, Operator) X(Eq, Operator) X(PlusEq, Operator) X(MinusEq, Operator) X(StarEq, Operator) \
X(DivEq, Operator) X(ModEq, Operator) X(LeftLeftEq, Operator) X(RightRightEq, Operator) \
X(Comma, StatementClose) X(PPStringify, StatementClose) X(PPConcat, StatementClose) \
X(Void, Keyword) X(Bool, Keyword) X(Char, Keyword) X(Int, Keyword) X(Float, Keyword) \
X(Double, Keyword) X(Long, Keyword) X(Short, Keyword) X(Unsigned, Keyword) X(Signed, Keyword) \
X(Const, Keyword) X(Volatile, Keyword) X(Asm, Keyword) X(Break, Keyword) X(Case, Keyword) \
X(Catch, Keyword) X(Continue, Keyword) X(Default, Keyword) X(Do, Keyword) X(Else, Keyword) \
X(For, Keyword) X(Goto, Keyword) X(If, Keyword) X(Return, Keyword) X(Switch, Keyword) \
X(Try, Keyword) X(While, Keyword) X(StaticAssert, Keyword) X(ConstCast, Keyword) \
X(DynamicCast, Keyword) X(ReinterpretCast, Keyword) X(StaticCast, Keyword) X(Class, Keyword) \
X(Enum, Keyword) X(Struct, Keyword) X(Typedef, Keyword) X(Union, Keyword) X(Template, Keyword) \
X(Typename, Keyword) X(Friend, Keyword) X(Namespace, Keyword) X(Private, Keyword) \
X(Protected, Keyword) X(Public, Keyword) X(Using, Keyword) X(Extern, Keyword) X(Export, Keyword) \
X(Inline, Keyword) X(Static, Keyword) X(Virtual, Keyword) X(AlignAs, Keyword) X(Explicit, Keyword) \
X(NoExcept, Keyword) X(NullPtr, Keyword) X(Operator, Keyword) X(Register, Keyword) X(This, Keyword) \
X(ThreadLocal, Keyword) X(SizeOf, Keyword) X(AlignOf, Keyword) X(DeclType, Keyword) \
X(TypeID, Keyword) X(New, Keyword) X(Delete, Keyword) \
X(LiteralTrue, LiteralInteger) X(LiteralFalse, LiteralInteger) X(Identifier, Identifier) \
X(PPInclude, Preprocessor) X(PPVersion, Preprocessor) X(PPDefine, Preprocessor) \
X(PPUndef, Preprocessor) X(PPIf, Preprocessor) X(PPIfDef, Preprocessor) X(PPIfNDef, Preprocessor) \
X(PPElse, Preprocessor) X(PPElIf, Preprocessor) X(PPEndIf, Preprocessor) X(PPError, Preprocessor) \
X(PPImport, Preprocessor) X(PPUsing, Preprocessor) X(PPLine, Preprocessor) X(PPPragma, Preprocessor) \
X(PPUnknown, LexError) X(PPDefined, Keyword)

typedef u16 Token_Cpp_Kind;
enum{
#define X(name, base) TokenCppKind_##name,
    TOKEN_CPP_KIND_LIST(X)
#undef X
    TokenCppKind_COUNT,
};

static __attribute__((unused)) char *token_cpp_kind_names[] = {
#define X(name, base) #name,
    TOKEN_CPP_KIND_LIST(X)
#undef X
};

// The lexer stops only between tokens. The state keeps the flags that carry
// over from one token to the next.
struct Lex_State_Cpp{
    u32 literal_flags;
    u32 line_flags;
    u16 token_flags;
    u8 *base;
    u8 *emit_ptr;
    u8 *ptr;
    u8 *opl_ptr;
};

void
lex_full_input_cpp_init(Lex_State_Cpp *state_ptr, String_Const_u8 input);
// Lexes at most max tokens (0: no limit) and returns true at the end of the input.
b32
lex_full_input_cpp_breaks(Arena *arena, Token_List *list, Lex_State_Cpp *state_ptr, u64 max);
Token_List
lex_full_input_cpp(Arena *arena, String_Const_u8 input);

#endif

// BOTTOM
