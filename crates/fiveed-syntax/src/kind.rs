// Keep discriminants in the order used by the frozen 5ed token digests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Category {
    Eof,
    Whitespace,
    LexError,
    Comment,
    Keyword,
    Preprocessor,
    Identifier,
    Operator,
    LiteralInteger,
    LiteralFloat,
    LiteralString,
    ScopeOpen,
    ScopeClose,
    ParentheticalOpen,
    ParentheticalClose,
    StatementClose,
}
macro_rules! define_kinds {
    ($($kind:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Kind {
            $($kind,)*
        }
        pub(super) const KINDS: &[Kind] = &[$(Kind::$kind),*];
    };
}
// The variant list below is the single source for the enum and KINDS; keep
// it in the order used by the frozen 5ed token digests.
define_kinds! {
    Eof,
    Whitespace,
    LexError,
    BlockComment,
    LineComment,
    Backslash,
    LiteralInteger,
    LiteralIntegerU,
    LiteralIntegerL,
    LiteralIntegerUL,
    LiteralIntegerLL,
    LiteralIntegerULL,
    LiteralIntegerHex,
    LiteralIntegerHexU,
    LiteralIntegerHexL,
    LiteralIntegerHexUL,
    LiteralIntegerHexLL,
    LiteralIntegerHexULL,
    LiteralIntegerOct,
    LiteralIntegerOctU,
    LiteralIntegerOctL,
    LiteralIntegerOctUL,
    LiteralIntegerOctLL,
    LiteralIntegerOctULL,
    LiteralFloat32,
    LiteralFloat64,
    LiteralString,
    LiteralStringWide,
    LiteralStringUTF8,
    LiteralStringUTF16,
    LiteralStringUTF32,
    LiteralStringRaw,
    LiteralStringWideRaw,
    LiteralStringUTF8Raw,
    LiteralStringUTF16Raw,
    LiteralStringUTF32Raw,
    LiteralCharacter,
    LiteralCharacterWide,
    LiteralCharacterUTF8,
    LiteralCharacterUTF16,
    LiteralCharacterUTF32,
    PPIncludeFile,
    PPErrorMessage,
    KeywordGeneric,
    BraceOp,
    BraceCl,
    ParenOp,
    BrackOp,
    ParenCl,
    BrackCl,
    Semicolon,
    Colon,
    DotDotDot,
    ColonColon,
    PlusPlus,
    MinusMinus,
    Dot,
    Arrow,
    Plus,
    Minus,
    Not,
    Tilde,
    Star,
    And,
    DotStar,
    ArrowStar,
    Div,
    Mod,
    LeftLeft,
    RightRight,
    Compare,
    Less,
    LessEq,
    Grtr,
    GrtrEq,
    EqEq,
    NotEq,
    Xor,
    Or,
    AndAnd,
    OrOr,
    Ternary,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    DivEq,
    ModEq,
    LeftLeftEq,
    RightRightEq,
    Comma,
    PPStringify,
    PPConcat,
    Void,
    Bool,
    Char,
    Int,
    Float,
    Double,
    Long,
    Short,
    Unsigned,
    Signed,
    Const,
    Volatile,
    Asm,
    Break,
    Case,
    Catch,
    Continue,
    Default,
    Do,
    Else,
    For,
    Goto,
    If,
    Return,
    Switch,
    Try,
    While,
    StaticAssert,
    ConstCast,
    DynamicCast,
    ReinterpretCast,
    StaticCast,
    Class,
    Enum,
    Struct,
    Typedef,
    Union,
    Template,
    Typename,
    Friend,
    Namespace,
    Private,
    Protected,
    Public,
    Using,
    Extern,
    Export,
    Inline,
    Static,
    Virtual,
    AlignAs,
    Explicit,
    NoExcept,
    NullPtr,
    Operator,
    Register,
    This,
    ThreadLocal,
    SizeOf,
    AlignOf,
    DeclType,
    TypeID,
    New,
    Delete,
    LiteralTrue,
    LiteralFalse,
    Identifier,
    PPInclude,
    PPVersion,
    PPDefine,
    PPUndef,
    PPIf,
    PPIfDef,
    PPIfNDef,
    PPElse,
    PPElIf,
    PPEndIf,
    PPError,
    PPImport,
    PPUsing,
    PPLine,
    PPPragma,
    PPUnknown,
    PPDefined,
}
use Kind::*;
impl Kind {
    pub fn category(self) -> Category {
        match self {
            Eof => Category::Eof,
            Whitespace | Backslash => Category::Whitespace,
            LexError | PPUnknown => Category::LexError,
            BlockComment | LineComment => Category::Comment,
            KeywordGeneric | Void | Bool | Char | Int | Float | Double | Long | Short
            | Unsigned | Signed | Const | Volatile | Asm | Break | Case | Catch | Continue
            | Default | Do | Else | For | Goto | If | Return | Switch | Try | While
            | StaticAssert | ConstCast | DynamicCast | ReinterpretCast | StaticCast | Class
            | Enum | Struct | Typedef | Union | Template | Typename | Friend | Namespace
            | Private | Protected | Public | Using | Extern | Export | Inline | Static
            | Virtual | AlignAs | Explicit | NoExcept | NullPtr | Operator | Register | This
            | ThreadLocal | SizeOf | AlignOf | DeclType | TypeID | New | Delete | PPDefined => {
                Category::Keyword
            }
            PPInclude | PPVersion | PPDefine | PPUndef | PPIf | PPIfDef | PPIfNDef | PPElse
            | PPElIf | PPEndIf | PPError | PPImport | PPUsing | PPLine | PPPragma => {
                Category::Preprocessor
            }
            Identifier => Category::Identifier,
            DotDotDot | ColonColon | PlusPlus | MinusMinus | Dot | Arrow | Plus | Minus | Not
            | Tilde | Star | And | DotStar | ArrowStar | Div | Mod | LeftLeft | RightRight
            | Compare | Less | LessEq | Grtr | GrtrEq | EqEq | NotEq | Xor | Or | AndAnd | OrOr
            | Ternary | Eq | PlusEq | MinusEq | StarEq | DivEq | ModEq | LeftLeftEq
            | RightRightEq => Category::Operator,
            LiteralInteger | LiteralIntegerU | LiteralIntegerL | LiteralIntegerUL
            | LiteralIntegerLL | LiteralIntegerULL | LiteralIntegerHex | LiteralIntegerHexU
            | LiteralIntegerHexL | LiteralIntegerHexUL | LiteralIntegerHexLL
            | LiteralIntegerHexULL | LiteralIntegerOct | LiteralIntegerOctU
            | LiteralIntegerOctL | LiteralIntegerOctUL | LiteralIntegerOctLL
            | LiteralIntegerOctULL | LiteralTrue | LiteralFalse => Category::LiteralInteger,
            LiteralFloat32 | LiteralFloat64 => Category::LiteralFloat,
            LiteralString
            | LiteralStringWide
            | LiteralStringUTF8
            | LiteralStringUTF16
            | LiteralStringUTF32
            | LiteralStringRaw
            | LiteralStringWideRaw
            | LiteralStringUTF8Raw
            | LiteralStringUTF16Raw
            | LiteralStringUTF32Raw
            | LiteralCharacter
            | LiteralCharacterWide
            | LiteralCharacterUTF8
            | LiteralCharacterUTF16
            | LiteralCharacterUTF32
            | PPIncludeFile
            | PPErrorMessage => Category::LiteralString,
            BraceOp => Category::ScopeOpen,
            BraceCl => Category::ScopeClose,
            ParenOp | BrackOp => Category::ParentheticalOpen,
            ParenCl | BrackCl => Category::ParentheticalClose,
            Semicolon | Colon | Comma | PPStringify | PPConcat => Category::StatementClose,
        }
    }
}
pub(super) fn keywords(word: &[u8]) -> Kind {
    match word {
        b"alignas" => AlignAs,
        b"alignof" => AlignOf,
        b"asm" => Asm,
        b"bool" => Bool,
        b"break" => Break,
        b"case" => Case,
        b"catch" => Catch,
        b"char" => Char,
        b"class" => Class,
        b"const" => Const,
        b"const_cast" => ConstCast,
        b"continue" => Continue,
        b"decltype" => DeclType,
        b"default" => Default,
        b"delete" => Delete,
        b"do" => Do,
        b"double" => Double,
        b"dynamic_cast" => DynamicCast,
        b"else" => Else,
        b"enum" => Enum,
        b"explicit" => Explicit,
        b"export" => Export,
        b"extern" => Extern,
        b"false" => LiteralFalse,
        b"float" => Float,
        b"for" => For,
        b"friend" => Friend,
        b"goto" => Goto,
        b"if" => If,
        b"inline" => Inline,
        b"int" => Int,
        b"long" => Long,
        b"namespace" => Namespace,
        b"new" => New,
        b"noexcept" => NoExcept,
        b"nullptr" => NullPtr,
        b"operator" => Operator,
        b"private" => Private,
        b"protected" => Protected,
        b"public" => Public,
        b"register" => Register,
        b"reinterpret_cast" => ReinterpretCast,
        b"return" => Return,
        b"short" => Short,
        b"signed" => Signed,
        b"sizeof" => SizeOf,
        b"static" => Static,
        b"static_assert" => StaticAssert,
        b"static_cast" => StaticCast,
        b"struct" => Struct,
        b"switch" => Switch,
        b"template" => Template,
        b"this" => This,
        b"thread_local" => ThreadLocal,
        b"true" => LiteralTrue,
        b"try" => Try,
        b"typedef" => Typedef,
        b"typeid" => TypeID,
        b"typename" => Typename,
        b"union" => Union,
        b"unsigned" => Unsigned,
        b"using" => Using,
        b"virtual" => Virtual,
        b"void" => Void,
        b"volatile" => Volatile,
        b"while" => While,
        _ => Identifier,
    }
}
pub(super) fn directives(word: &[u8]) -> Kind {
    match word {
        b"include" => PPInclude,
        b"version" => PPVersion,
        b"define" => PPDefine,
        b"undef" => PPUndef,
        b"if" => PPIf,
        b"ifdef" => PPIfDef,
        b"ifndef" => PPIfNDef,
        b"else" => PPElse,
        b"elif" => PPElIf,
        b"endif" => PPEndIf,
        b"error" => PPError,
        b"import" => PPImport,
        b"using" => PPUsing,
        b"line" => PPLine,
        b"pragma" => PPPragma,
        _ => PPUnknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_table_matches_kind_discriminants() {
        for (i, kind) in KINDS.iter().enumerate() {
            assert_eq!(*kind as usize, i, "KINDS[{i}] is {kind:?}");
        }
    }
}
