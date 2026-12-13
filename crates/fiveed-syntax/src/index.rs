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
#[derive(Debug)]
pub struct Nest {
    pub open: usize,
    pub close: Option<usize>,
    pub brace: bool,
    parent: Option<usize>,
}
#[derive(Default)]
pub struct Index {
    pub tokens: Vec<Token>,
    pub symbols: Vec<Symbol>,
    pub declarations: Vec<Symbol>,
    pub nests: Vec<Nest>,
}

impl Index {
    pub fn parse(src: &[u8]) -> Self {
        let tokens = Lexer::new(src).collect::<Vec<_>>();
        let mut symbols = vec![];
        let mut nests = Vec::new();
        let mut enclosing = None;
        let mut pending = vec![];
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
                    BraceOp | ParenOp | BrackOp => {
                        let i = nests.len();
                        nests.push(Nest {
                            open: t.at,
                            close: None,
                            brace: t.kind == BraceOp,
                            parent: enclosing,
                        });
                        enclosing = Some(i);
                        pending.push(t.kind)
                    }
                    BraceCl | ParenCl | BrackCl
                        if matches!(
                            (pending.last(), t.kind),
                            (Some(BraceOp), BraceCl)
                                | (Some(ParenOp), ParenCl)
                                | (Some(BrackOp), BrackCl)
                        ) =>
                    {
                        let current = &mut nests[enclosing.unwrap()];
                        current.close = Some(t.at);
                        enclosing = current.parent;
                        pending.pop();
                    }
                    _ => (),
                }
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
            nests,
        }
    }
    pub fn enclosing(&self, pos: usize) -> impl Iterator<Item = &Nest> {
        let mut i = self.nests.partition_point(|n| n.open <= pos).checked_sub(1);
        std::iter::from_fn(move || {
            while let Some(id) = i {
                let nest = &self.nests[id];
                i = nest.parent;
                if nest.close.is_some_and(|end| end >= pos) {
                    return Some(nest);
                }
            }
            None
        })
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
    /// Settings (regular indent, tab width) for the indentation columns that
    /// the worker computes beside the index, if any.
    pub indents: Option<(usize, usize)>,
}

/// Indentation columns of every line from its text, tokens and settings.
pub type Indenter = fn(&[u8], &[Token], usize, usize) -> Vec<usize>;

/// One worker with bounded in-flight snapshots. The event loop never waits
/// for the lexer, even when an entire project opens in one frame.
pub struct Worker {
    queue: SyncSender<(Snapshot, Vec<u8>)>,
    finished: Receiver<(Snapshot, Index, Option<Vec<usize>>)>,
    spare: Receiver<Vec<u8>>,
}
impl Worker {
    pub fn spawn(indenter: Indenter) -> Self {
        let (queue, rx) = mpsc::sync_channel::<(Snapshot, Vec<u8>)>(2);
        let (tx, finished) = mpsc::sync_channel(2);
        let (recycle, spare) = mpsc::channel();
        std::thread::spawn(move || {
            for (id, bytes) in rx {
                let index = Index::parse(&bytes);
                let indents = id
                    .indents
                    .map(|(regular, tab)| indenter(&bytes, &index.tokens, regular, tab));
                // Reusing the allocation avoids faulting in megabytes per edit.
                let _ = recycle.send(bytes);
                if tx.send((id, index, indents)).is_err() {
                    break;
                }
            }
        });
        Self {
            queue,
            finished,
            spare,
        }
    }
    /// Free a large index off the event thread. Millions of tokens and names
    /// otherwise stall a frame for several milliseconds.
    pub fn retire(&self, index: Index) {
        if index.tokens.len() > 4096 {
            std::thread::spawn(move || drop(index));
        }
    }
    /// An empty buffer for the next snapshot, reusing a finished one if any.
    pub fn spare(&self) -> Vec<u8> {
        let mut bytes = self.spare.try_iter().last().unwrap_or_default();
        bytes.clear();
        bytes
    }
    pub fn submit(&self, id: Snapshot, bytes: Vec<u8>) -> bool {
        self.queue.try_send((id, bytes)).is_ok()
    }
    pub fn ready(&self) -> impl Iterator<Item = (Snapshot, Index, Option<Vec<usize>>)> + '_ {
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

#[test]
fn nested_pairs_exclude_literals_macros_and_comments() {
    let src = b"#define OPEN {\nvoid g(){ outer(inner(\"(\"), /* ] */ 2); }";
    let index = Index::parse(src);
    let pos = src.iter().position(|c| *c == b'"').unwrap();
    let kinds = index
        .enclosing(pos)
        .map(|n| src[n.open])
        .collect::<Vec<_>>();
    assert_eq!(kinds, b"(({");
    assert_eq!(index.enclosing(src.len()).count(), 0);
}

#[test]
fn worker_computes_requested_columns_beside_the_index() {
    fn columns(bytes: &[u8], tokens: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        vec![bytes.len(), tokens.len(), regular, tab]
    }
    let worker = Worker::spawn(columns);
    let src = b"int a;\nint b;".to_vec();
    let id = |ticket, indents| Snapshot {
        ticket,
        revision: 7,
        indents,
    };
    assert!(worker.submit(id(1, Some((4, 8))), src.clone()));
    let mut done = vec![];
    for _ in 0..1000 {
        done.extend(worker.ready());
        if done.len() == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (snapshot, index, columns) = done.pop().unwrap();
    assert_eq!(snapshot.ticket, 1);
    assert_eq!(columns, Some(vec![src.len(), index.tokens.len(), 4, 8]));
    assert!(worker.submit(id(2, None), src));
    loop {
        if let Some((_, _, columns)) = worker.ready().next() {
            assert_eq!(columns, None);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}
