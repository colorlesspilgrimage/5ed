use super::{Category, Kind::*, Lexer, Token};
use std::sync::mpsc::{self, Receiver, SyncSender};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Type,
    Macro,
    Function,
    Declaration,
}
pub struct Symbol {
    pub kind: SymbolKind,
    pub name: Vec<u8>,
    pub offset: usize,
}
#[derive(Default)]
pub struct Index {
    pub tokens: Vec<Token>,
    pub symbols: Vec<Symbol>,
    pub declarations: Vec<Symbol>,
}

impl Index {
    pub fn parse(src: &[u8]) -> Self {
        let tokens = Lexer::new(src).collect::<Vec<_>>();
        let mut symbols = vec![];
        let mut declarations = vec![];
        let mut typedef = None;
        let mut braces = 0usize;
        let mut prev = Eof;
        let mut potential = None;
        let mut function = None;
        let mut depth = 0usize;
        for &t in &tokens {
            if matches!(t.kind.category(), Category::Whitespace | Category::Comment) {
                continue;
            }
            let symbol = |name: Token, kind| Symbol {
                kind,
                name: src[name.at..name.end].to_vec(),
                offset: name.at,
            };
            if t.kind == Identifier && matches!(prev, Struct | Class | Union | Enum | PPDefine) {
                symbols.push(symbol(
                    t,
                    if prev == PPDefine {
                        SymbolKind::Macro
                    } else {
                        SymbolKind::Type
                    },
                ));
            }
            if !t.preprocessor {
                match t.kind {
                    Typedef => typedef = Some(braces),
                    ParenOp => {
                        if depth == 0 {
                            function = potential;
                        }
                        depth += 1;
                    }
                    ParenCl => depth = depth.saturating_sub(1),
                    BraceOp => {
                        braces += 1;
                        if depth == 0
                            && let Some(name) = function.take()
                        {
                            symbols.push(symbol(name, SymbolKind::Function))
                        }
                    }
                    BraceCl => {
                        braces = braces.saturating_sub(1);
                        if depth == 0 {
                            function = None
                        }
                    }
                    Semicolon if depth == 0 => {
                        if typedef == Some(braces) {
                            if let Some(name) = potential {
                                symbols.push(symbol(name, SymbolKind::Type))
                            }
                            typedef = None;
                        } else if let Some(name) = function
                            && braces == 0
                        {
                            declarations.push(symbol(name, SymbolKind::Declaration))
                        }
                        function = None;
                    }
                    Eq if depth == 0 => function = None,
                    _ => (),
                }
                potential = (t.kind == Identifier).then_some(t);
            }
            prev = t.kind;
        }
        Self {
            tokens,
            symbols,
            declarations,
        }
    }
    pub fn at(&self, pos: usize) -> Option<Token> {
        let i = self.tokens.partition_point(|t| t.end <= pos);
        self.tokens.get(i).copied().filter(|t| t.at <= pos)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub ticket: usize,
    pub revision: u64,
}

/// One worker with bounded in-flight snapshots. The event loop never waits
/// for the lexer, even when an entire project opens in one frame.
pub struct Worker {
    queue: SyncSender<(Snapshot, Vec<u8>)>,
    finished: Receiver<(Snapshot, Index)>,
}
impl Worker {
    pub fn spawn() -> Self {
        let (queue, rx) = mpsc::sync_channel::<(Snapshot, Vec<u8>)>(2);
        let (tx, finished) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            for (id, bytes) in rx {
                if tx.send((id, Index::parse(&bytes))).is_err() {
                    break;
                }
            }
        });
        Self { queue, finished }
    }
    pub fn submit(&self, id: Snapshot, bytes: Vec<u8>) -> bool {
        self.queue.try_send((id, bytes)).is_ok()
    }
    pub fn ready(&self) -> impl Iterator<Item = (Snapshot, Index)> + '_ {
        self.finished.try_iter()
    }
}

#[test]
fn declarations_are_not_definitions() {
    let src = b"#define A 5\nstruct Point {}; void f(); /* void g(){} */ int h(int a){return a;}";
    let index = Index::parse(src);
    let names: Vec<&[u8]> = index.symbols.iter().map(|s| s.name.as_slice()).collect();
    assert_eq!(names, [&b"A"[..], b"Point", b"h"]);
    assert_eq!(index.at(8).unwrap().kind, Identifier);
}
