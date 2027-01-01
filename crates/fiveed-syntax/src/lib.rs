//! Byte lexer for the C/C++ code buffers. Includes 5ed's historical token
//! boundaries, even on unfinished tokens typed into an editor.
#![forbid(unsafe_code)]
mod indent;
pub mod index;
mod kind;
pub use indent::indent_columns;
pub use kind::{Category, Kind};
use kind::{KINDS, Kind::*, directives, keywords};

/// Hard cap on tokens produced by a lexer or collected into an index. A
/// pathological source stops at a valid prefix instead of building unbounded
/// collections for the UI or worker.
pub const MAX_TOKENS: usize = 4_000_000;

/// A token's byte range and kind. Offsets are 32-bit so the index of a large
/// file stays compact; a file over 4 GiB is not lexed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    at: u32,
    end: u32,
    kind: Kind,
    preprocessor: bool,
}
impl Token {
    pub fn at(&self) -> usize {
        self.at as usize
    }
    pub fn end(&self) -> usize {
        self.end as usize
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn preprocessor(&self) -> bool {
        self.preprocessor
    }
}
pub struct Lexer<'a> {
    source: &'a [u8],
    at: usize,
    pp: bool,
    include: bool,
    error: bool,
    finished: bool,
    peeked: bool,
    limit: usize,
    produced: usize,
}
fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}
fn space(c: u8) -> bool {
    c.is_ascii_whitespace() || c == 11
}
impl<'a> Lexer<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        Self::with_limit(source, MAX_TOKENS)
    }
    /// Lex at most `limit` tokens. Used by callers that only need a bounded
    /// prefix of a large or hostile source.
    pub fn with_limit(source: &'a [u8], limit: usize) -> Self {
        Self {
            source,
            at: 0,
            pp: false,
            include: false,
            error: false,
            finished: source.len() > u32::MAX as usize,
            peeked: false,
            limit,
            produced: 0,
        }
    }
    /// The C++ chunk API emits EOF immediately if the last token needed
    /// lookahead. A self-delimiting token can instead end a chunk.
    pub fn saw_end(&self) -> bool {
        self.peeked && self.at == self.source.len()
    }
    fn peek(&self) -> u8 {
        self.source.get(self.at).copied().unwrap_or(0)
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.source.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn skip(&mut self, pred: impl Fn(u8) -> bool) {
        while self.at < self.source.len() && pred(self.peek()) {
            self.at += 1
        }
    }
    fn pair(&mut self, c: u8, yes: Kind, no: Kind) -> Kind {
        if self.eat(c) {
            self.peeked = false;
            yes
        } else {
            no
        }
    }
    fn number(&mut self, first: u8) -> Kind {
        let mut base = LiteralInteger;
        if first == b'0' && matches!(self.peek(), b'0'..=b'7') {
            self.skip(|c| matches!(c, b'0'..=b'7'));
            base = LiteralIntegerOct;
        } else if first == b'0' && (self.eat(b'x') || self.eat(b'X')) {
            if !self.peek().is_ascii_hexdigit() {
                return LexError;
            }
            self.skip(|c| c.is_ascii_hexdigit());
            base = LiteralIntegerHex;
        } else {
            if first != b'0' && first != b'.' {
                self.skip(|c| c.is_ascii_digit())
            }
            let dot = first == b'.' || self.eat(b'.');
            if dot {
                self.skip(|c| c.is_ascii_digit())
            }
            let exp = self.eat(b'e') || self.eat(b'E');
            if exp {
                if matches!(self.peek(), b'-' | b'+') {
                    self.at += 1
                }
                self.skip(|c| c.is_ascii_digit())
            }
            if exp || dot {
                if self.eat(b'f') || self.eat(b'F') {
                    self.peeked = false;
                    return LiteralFloat32;
                }
                if self.eat(b'l') || self.eat(b'L') {
                    self.peeked = false
                }
                return LiteralFloat64;
            }
        }
        let unsigned = self.eat(b'u') || self.eat(b'U');
        let mut suffix = usize::from(unsigned);
        let letter = self.peek();
        if matches!(letter, b'l' | b'L') {
            self.at += 1;
            let double = self.eat(letter);
            suffix += if double { 4 } else { 2 };
            if !unsigned && (self.eat(b'u') || self.eat(b'U')) {
                suffix += 1;
                self.peeked = false
            }
            if unsigned && double {
                self.peeked = false
            }
        }
        KINDS[base as usize + suffix]
    }
    fn quoted(&mut self, delimiter: u8, prefix: usize) -> Kind {
        while self.at < self.source.len() && self.peek() != b'\n' {
            let c = self.peek();
            self.at += 1;
            if c == b'\\' {
                if self.at < self.source.len() {
                    self.at += 1
                }
            } else if c == delimiter {
                self.peeked = false;
                let kind = if c == b'\'' {
                    LiteralCharacter
                } else {
                    LiteralString
                };
                return KINDS[kind as usize + prefix];
            }
        }
        LexError
    }
    fn raw(&mut self, prefix: usize) -> Kind {
        let start = self.at;
        while self.at < self.source.len() && self.peek() != b'(' {
            self.at += 1;
            if matches!(self.source[self.at - 1], b' ' | b')' | b'\\') {
                self.peeked = false;
                return LexError;
            }
        }
        let delim = &self.source[start..self.at];
        if !self.eat(b'(') {
            return LexError;
        }
        while self.at < self.source.len() {
            if !self.eat(b')') {
                self.at += 1;
                continue;
            }
            if delim.iter().all(|c| self.eat(*c)) && self.eat(b'"') {
                self.peeked = false;
                return KINDS[LiteralStringRaw as usize + prefix];
            }
        }
        LexError
    }
    fn token(&mut self, start: usize, c: u8) -> Kind {
        match c {
            b'\n' | b' ' | b'\t' | b'\r' | 11 | 12 => {
                if c != b'\n' && self.error {
                    self.skip(|c| c != b'\n');
                    return PPErrorMessage;
                }
                self.skip(space);
                if self.source[start..self.at].contains(&b'\n') {
                    self.pp = false;
                    self.include = false;
                    self.error = false
                }
                Whitespace
            }
            b'\\' => {
                self.skip(|c| c == b'\r');
                self.pair(b'\n', Backslash, Backslash)
            }
            b'!' => self.pair(b'=', NotEq, Not),
            b'%' => self.pair(b'=', ModEq, Mod),
            b'*' => self.pair(b'=', StarEq, Star),
            b'=' => self.pair(b'=', EqEq, Eq),
            b'&' => self.pair(b'&', AndAnd, And),
            b'|' => self.pair(b'|', OrOr, Or),
            b':' => self.pair(b':', ColonColon, Colon),
            b'+' if self.peek() != b'+' => self.pair(b'=', PlusEq, Plus),
            b'+' => self.pair(b'+', PlusPlus, Plus),
            b'-' if self.eat(b'>') => self.pair(b'*', ArrowStar, Arrow),
            b'-' if self.peek() == b'-' => self.pair(b'-', MinusMinus, Minus),
            b'-' => self.pair(b'=', MinusEq, Minus),
            b'<' | b'"' if self.include => {
                let close = if c == b'<' { b'>' } else { b'"' };
                self.skip(|ch| {
                    (32..=125).contains(&ch)
                        && ch != close
                        && ch != b'\x60'
                        && !(c == b'<' && ch == b'<')
                });
                self.pair(close, PPIncludeFile, LexError)
            }
            b'<' if self.eat(b'<') => self.pair(b'=', LeftLeftEq, LeftLeft),
            b'<' if self.eat(b'=') => self.pair(b'>', Compare, LessEq),
            b'<' => Less,
            b'>' if self.eat(b'>') => self.pair(b'=', RightRightEq, RightRight),
            b'>' => self.pair(b'=', GrtrEq, Grtr),
            b'.' if self.peek().is_ascii_digit() => self.number(c),
            b'.' if self.eat(b'.') => self.pair(b'.', DotDotDot, LexError),
            b'.' => self.pair(b'*', DotStar, Dot),
            b'/' if self.eat(b'*') => {
                while self.at < self.source.len() {
                    if self.eat(b'\n') {
                        self.pp = false;
                        self.include = false
                    } else if self.eat(b'*') {
                        self.skip(|c| c == b'*');
                        if self.eat(b'/') {
                            self.peeked = false;
                            break;
                        }
                        if self.at < self.source.len() {
                            self.at += 1
                        }
                    } else {
                        self.at += 1
                    }
                }
                BlockComment
            }
            b'/' if self.eat(b'/') => {
                while self.at < self.source.len() && self.peek() != b'\n' {
                    if self.eat(b'\\') {
                        self.skip(|c| c == b'\r');
                        if self.at == self.source.len() {
                            self.finished = true;
                            break;
                        }
                    }
                    self.at += 1;
                }
                LineComment
            }
            b'/' => self.pair(b'=', DivEq, Div),
            b'#' if self.pp => self.pair(b'#', PPConcat, PPStringify),
            b'#' => {
                self.skip(|c| matches!(c, 32 | 9 | 11 | 12));
                if !word(self.peek()) {
                    return LexError;
                }
                self.pp = true;
                let name = self.at;
                self.skip(word);
                let kind = directives(&self.source[name..self.at]);
                self.include |= kind == PPInclude;
                self.error |= kind == PPError;
                kind
            }
            b'"' | b'\'' => self.quoted(c, 0),
            b'0'..=b'9' => self.number(c),
            _ if word(c) || c == b'$' || c >= 128 => {
                let prefix = match c {
                    b'L' => 1,
                    b'u' if self.eat(b'8') => 2,
                    b'u' => 3,
                    b'U' => 4,
                    _ => 0,
                };
                if prefix != 0 && self.eat(b'"') {
                    return self.quoted(b'"', prefix);
                }
                if (c == b'R' || (prefix != 0 && self.eat(b'R'))) && self.eat(b'"') {
                    return self.raw(prefix);
                }
                self.skip(|c| word(c) || c == b'$' || c >= 128);
                let name = &self.source[start..self.at];
                if self.pp && name == b"defined" {
                    PPDefined
                } else {
                    keywords(name)
                }
            }
            _ => {
                self.peeked = false;
                match c {
                    b'(' => ParenOp,
                    b')' => ParenCl,
                    b'[' => BrackOp,
                    b']' => BrackCl,
                    b'{' => BraceOp,
                    b'}' => BraceCl,
                    b';' => Semicolon,
                    b',' => Comma,
                    b'?' => Ternary,
                    b'^' => Xor,
                    b'~' => Tilde,
                    _ => LexError,
                }
            }
        }
    }
}
impl Iterator for Lexer<'_> {
    type Item = Token;
    fn next(&mut self) -> Option<Token> {
        if self.finished {
            return None;
        }
        if self.produced >= self.limit {
            self.finished = true;
            return None;
        }
        self.produced += 1;
        let at = self.at;
        self.peeked = true;
        let kind = if let Some(&c) = self.source.get(at) {
            self.at += 1;
            let kind = self.token(at, c);
            if self.finished {
                return None;
            }
            kind
        } else {
            self.finished = true;
            Eof
        };
        Some(Token {
            at: at as u32,
            end: self.at as u32,
            kind,
            preprocessor: self.pp,
        })
    }
}
