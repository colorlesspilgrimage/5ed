use super::{Category, Kind::*, Lexer, MAX_TOKENS, Token};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{
    Arc, Condvar, Mutex, MutexGuard,
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, Receiver},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Type,
    Macro,
    Function,
    Declaration,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Symbol {
    pub kind: SymbolKind,
    pub name: Vec<u8>,
    pub offset: usize,
}
/// Closing offset of a [`Nest`], stored as a 32-bit offset with a sentinel
/// so a nest stays compact even for delimiter-heavy input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NestClose(u32);
impl NestClose {
    const NONE: Self = Self(u32::MAX);
    fn at(offset: usize) -> Self {
        debug_assert!(offset < u32::MAX as usize);
        Self(offset as u32)
    }
    pub fn unwrap(self) -> usize {
        debug_assert!(self.is_some(), "nest has no closing delimiter");
        if self.is_some() { self.0 as usize } else { 0 }
    }
    pub fn is_some(self) -> bool {
        self.0 != u32::MAX
    }
    pub fn is_some_and(self, f: impl FnOnce(usize) -> bool) -> bool {
        self.is_some() && f(self.0 as usize)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Nest {
    pub open: usize,
    pub close: NestClose,
    pub brace: bool,
    parent: u32,
}
const NO_PARENT: u32 = u32::MAX;
/// Hard limits on index structures for hostile or pathological sources. Normal
/// source files stay far below these; a capped parse returns a valid prefix.
const MAX_NESTS: usize = 500_000;
const MAX_SYMBOLS: usize = 500_000;
const MAX_SYMBOL_BYTES: usize = 8 << 20;
/// Token preallocation ceiling: 256K tokens (3 MB at 12 bytes each). Larger
/// sources grow fallibly through `push_bounded` instead of reserving up to
/// `MAX_TOKENS` up front.
const MAX_PREALLOC_TOKENS: usize = 256 << 10;
/// Smallest capacity kept when shrinking a retired index, so tiny files do
/// not reallocate on every parse.
const RETAIN_FLOOR: usize = 256;
/// Bound on the scope nesting chain returned by [`Index::enclosing`]. A
/// hostile file can nest hundreds of thousands of delimiters; the UI must not
/// walk or draw them all on one frame.
pub const MAX_ENCLOSING_DEPTH: usize = 256;
#[derive(Default)]
pub struct Index {
    pub tokens: Vec<Token>,
    pub symbols: Vec<Symbol>,
    pub declarations: Vec<Symbol>,
    pub nests: Vec<Nest>,
}

/// Push under a fixed limit and with fallible growth. Returns false when the
/// limit or the allocator is exhausted, so the caller can stop cleanly.
fn push_bounded<T>(v: &mut Vec<T>, item: T, limit: usize) -> bool {
    if v.len() >= limit {
        return false;
    }
    if v.len() == v.capacity() && v.try_reserve(1).is_err() {
        return false;
    }
    v.push(item);
    true
}
/// Shrink a retired vector when it retains more than four times the capacity
/// its live elements need, keeping a small floor to avoid churn.
fn shrink_retained<T>(v: &mut Vec<T>) {
    let keep = v.len().saturating_mul(4).max(RETAIN_FLOOR);
    if v.capacity() > keep {
        v.shrink_to(keep);
    }
}
fn make_symbol(src: &[u8], name: Token, kind: SymbolKind, remaining: &mut usize) -> Option<Symbol> {
    let bytes = &src[name.at()..name.end()];
    if bytes.len() > *remaining {
        return None;
    }
    let mut owned = Vec::new();
    owned.try_reserve_exact(bytes.len()).ok()?;
    owned.extend_from_slice(bytes);
    *remaining -= bytes.len();
    Some(Symbol {
        kind,
        name: owned,
        offset: name.at(),
    })
}

impl Index {
    pub fn parse(src: &[u8]) -> Self {
        let mut index = Self::default();
        Self::parse_into(src, &mut index);
        index
    }
    /// Rebuild `out` in place, reusing its allocations. Structures are bounded
    /// and grow fallibly; pathological input yields a valid prefix instead of
    /// exhausting memory.
    pub fn parse_into(src: &[u8], out: &mut Index) {
        let mut tokens = std::mem::take(&mut out.tokens);
        tokens.clear();
        let want = (src.len() / 3).clamp(16, MAX_PREALLOC_TOKENS);
        if tokens.capacity() < want {
            let _ = tokens.try_reserve(want - tokens.len());
        }
        let mut symbols = std::mem::take(&mut out.symbols);
        symbols.clear();
        let mut declarations = std::mem::take(&mut out.declarations);
        declarations.clear();
        let mut nests = std::mem::take(&mut out.nests);
        nests.clear();
        let mut enclosing: Option<usize> = None;
        let mut pending: Vec<super::Kind> = vec![];
        let mut typedef = None;
        let mut braces = 0usize;
        let mut prev = Eof;
        let mut potential = None;
        let mut function = None;
        let mut depth = 0usize;
        let mut symbol_bytes = MAX_SYMBOL_BYTES;
        let lexer = Lexer::new(src);
        'tokens: for t in lexer {
            if !push_bounded(&mut tokens, t, MAX_TOKENS) {
                break;
            }
            if matches!(t.kind.category(), Category::Whitespace | Category::Comment) {
                continue;
            }
            if t.kind() == Identifier && matches!(prev, Struct | Class | Union | Enum | PPDefine) {
                let kind = if prev == PPDefine {
                    SymbolKind::Macro
                } else {
                    SymbolKind::Type
                };
                let Some(sym) = make_symbol(src, t, kind, &mut symbol_bytes) else {
                    break 'tokens;
                };
                if !push_bounded(&mut symbols, sym, MAX_SYMBOLS) {
                    break 'tokens;
                }
            }
            if !t.preprocessor() {
                match t.kind() {
                    BraceOp | ParenOp | BrackOp => {
                        let parent = enclosing.map(|i| i as u32).unwrap_or(NO_PARENT);
                        let i = nests.len();
                        let nest = Nest {
                            open: t.at(),
                            close: NestClose::NONE,
                            brace: t.kind() == BraceOp,
                            parent,
                        };
                        if !push_bounded(&mut nests, nest, MAX_NESTS) {
                            break 'tokens;
                        }
                        enclosing = Some(i);
                        if !push_bounded(&mut pending, t.kind(), MAX_NESTS) {
                            break 'tokens;
                        }
                    }
                    BraceCl | ParenCl | BrackCl
                        if matches!(
                            (pending.last(), t.kind()),
                            (Some(BraceOp), BraceCl)
                                | (Some(ParenOp), ParenCl)
                                | (Some(BrackOp), BrackCl)
                        ) =>
                    {
                        if let Some(index) = enclosing
                            && let Some(current) = nests.get_mut(index)
                        {
                            current.close = NestClose::at(t.at());
                            enclosing = match current.parent {
                                NO_PARENT => None,
                                p => Some(p as usize),
                            };
                        }
                        pending.pop();
                    }
                    _ => (),
                }
                match t.kind() {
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
                            let Some(sym) =
                                make_symbol(src, name, SymbolKind::Function, &mut symbol_bytes)
                            else {
                                break 'tokens;
                            };
                            if !push_bounded(&mut symbols, sym, MAX_SYMBOLS) {
                                break 'tokens;
                            }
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
                                let Some(sym) =
                                    make_symbol(src, name, SymbolKind::Type, &mut symbol_bytes)
                                else {
                                    break 'tokens;
                                };
                                if !push_bounded(&mut symbols, sym, MAX_SYMBOLS) {
                                    break 'tokens;
                                }
                            }
                            typedef = None;
                        } else if let Some(name) = function
                            && braces == 0
                        {
                            let Some(sym) =
                                make_symbol(src, name, SymbolKind::Declaration, &mut symbol_bytes)
                            else {
                                break 'tokens;
                            };
                            let limit = MAX_SYMBOLS.saturating_sub(symbols.len());
                            if !push_bounded(&mut declarations, sym, limit) {
                                break 'tokens;
                            }
                        }
                        function = None;
                    }
                    Eq if depth == 0 => function = None,
                    _ => (),
                }
                potential = (t.kind() == Identifier).then_some(t);
            }
            prev = t.kind();
        }
        out.tokens = tokens;
        out.symbols = symbols;
        out.declarations = declarations;
        out.nests = nests;
    }
    pub fn enclosing(&self, pos: usize) -> impl Iterator<Item = &Nest> {
        let mut i = self.nests.partition_point(|n| n.open <= pos).checked_sub(1);
        let mut steps = 0usize;
        let mut returned = 0usize;
        std::iter::from_fn(move || {
            while let Some(id) = i {
                if steps >= MAX_ENCLOSING_DEPTH || returned >= MAX_ENCLOSING_DEPTH {
                    return None;
                }
                steps += 1;
                let nest = self.nests.get(id)?;
                i = match nest.parent {
                    NO_PARENT => None,
                    p => Some(p as usize),
                };
                if nest.close.is_some_and(|end| end >= pos) {
                    returned += 1;
                    return Some(nest);
                }
            }
            None
        })
    }
    pub fn at(&self, pos: usize) -> Option<Token> {
        let i = self.tokens.partition_point(|t| t.end() <= pos);
        self.tokens.get(i).copied().filter(|t| t.at() <= pos)
    }
}

/// Apply one replacement with a single tail move (and fallible growth),
/// instead of `Vec::splice`'s overlapping drain and insert shifts.
fn replace_range(bytes: &mut Vec<u8>, at: usize, old_len: usize, new: &[u8]) -> bool {
    let end = at + old_len;
    let delta = new.len() as isize - old_len as isize;
    if delta > 0 {
        let extra = delta as usize;
        if bytes.try_reserve(extra).is_err() {
            return false;
        }
        let old_total = bytes.len();
        bytes.resize(old_total + extra, 0);
        bytes.copy_within(end..old_total, at + new.len());
        bytes[at..at + new.len()].copy_from_slice(new);
    } else if delta < 0 {
        let total = bytes.len();
        bytes.copy_within(end..total, at + new.len());
        bytes[at..at + new.len()].copy_from_slice(new);
        bytes.truncate(total - (-delta) as usize);
    } else {
        bytes[at..end].copy_from_slice(new);
    }
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub ticket: usize,
    pub revision: u64,
    /// Settings (regular indent, tab width) for the indentation columns that
    /// the worker computes beside the index, if any.
    pub indents: Option<(usize, usize)>,
    /// Stable identity of the buffer whose text the worker keeps mirrored.
    pub key: u64,
}

/// The text the worker should parse for a snapshot.
pub enum Job {
    /// Replace the mirrored text with a full copy.
    Full(Vec<u8>),
    /// Apply these changes (offset, old bytes, new bytes) to the mirror.
    Changes(Vec<(usize, Vec<u8>, Vec<u8>)>),
}

/// Indentation columns of every line from its text, tokens and settings.
/// [`indent_columns`](crate::indent_columns) is the built-in implementation.
pub type Indenter = fn(&[u8], &[Token], usize, usize) -> Vec<usize>;

/// One worker with bounded in-flight snapshots. The event loop never waits
/// for the lexer, even when an entire project opens in one frame.
const WORK_QUEUE_CAPACITY: usize = 2;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct QueueState {
    jobs: VecDeque<(Snapshot, Job)>,
    forgets: VecDeque<u64>,
    /// Closed buffer keys. Kept until the worker processes the matching
    /// forget (which also purges any queued jobs for that key), then removed
    /// so the set cannot grow without bound over a session.
    dead: HashSet<u64>,
    closed: bool,
}

struct Queue {
    state: Mutex<QueueState>,
    ready: Condvar,
}

enum Next {
    Forget(u64),
    Job(Snapshot, Job),
    Exit,
}

type Finished = (Snapshot, Option<Index>, Option<Vec<usize>>);

pub struct Worker {
    queue: Arc<Queue>,
    finished: Option<Receiver<Finished>>,
    spare: Option<Receiver<Vec<u8>>>,
    recycle: Arc<Mutex<Option<Index>>>,
    live_mirrors: Arc<AtomicUsize>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn drop_mirror(
    mirrors: &mut HashMap<u64, Vec<u8>>,
    live: &AtomicUsize,
    key: u64,
    recycle: &impl Fn(Vec<u8>),
) {
    if let Some(bytes) = mirrors.remove(&key) {
        live.fetch_sub(1, Ordering::Relaxed);
        recycle(bytes);
    }
}

impl Worker {
    pub fn spawn(indenter: Indenter) -> Self {
        let queue = Arc::new(Queue {
            state: Mutex::new(QueueState {
                jobs: VecDeque::new(),
                forgets: VecDeque::new(),
                dead: HashSet::new(),
                closed: false,
            }),
            ready: Condvar::new(),
        });
        let (tx, finished) = mpsc::sync_channel(2);
        let (recycle_tx, spare) = mpsc::channel();
        let recycled = Arc::new(Mutex::new(None));
        let thread_recycled = Arc::clone(&recycled);
        let live_mirrors = Arc::new(AtomicUsize::new(0));
        let thread_live = Arc::clone(&live_mirrors);
        let worker_queue = Arc::clone(&queue);
        let spawned = std::thread::Builder::new()
            .name("5ed-syntax".into())
            .spawn(move || {
                let mut mirrors: HashMap<u64, Vec<u8>> = HashMap::new();
                let recycle = |bytes: Vec<u8>| {
                    let _ = recycle_tx.send(bytes);
                };
                'worker: loop {
                    let next = {
                        let mut state = lock(&worker_queue.state);
                        loop {
                            if let Some(key) = state.forgets.pop_front() {
                                // Drop queued work for the closed key before
                                // releasing the dead marker; keys are never
                                // reused, so nothing legitimate can recreate
                                // this mirror afterwards.
                                state.jobs.retain(|(id, _)| id.key != key);
                                state.dead.remove(&key);
                                break Next::Forget(key);
                            }
                            if let Some((id, job)) = state.jobs.pop_front() {
                                break Next::Job(id, job);
                            }
                            if state.closed {
                                break Next::Exit;
                            }
                            state = worker_queue
                                .ready
                                .wait(state)
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                        }
                    };
                    let (id, job) = match next {
                        Next::Exit => break 'worker,
                        Next::Forget(key) => {
                            drop_mirror(&mut mirrors, &thread_live, key, &recycle);
                            continue;
                        }
                        Next::Job(id, job) => (id, job),
                    };
                    if lock(&worker_queue.state).dead.contains(&id.key) {
                        drop_mirror(&mut mirrors, &thread_live, id.key, &recycle);
                        continue;
                    }
                    let mut ok = true;
                    match job {
                        Job::Full(bytes) => {
                            if let Some(old) = mirrors.insert(id.key, bytes) {
                                // Reusing the allocation avoids faulting in megabytes per edit.
                                recycle(old);
                            } else {
                                thread_live.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        Job::Changes(changes) => match mirrors.get_mut(&id.key) {
                            Some(bytes) => {
                                for (at, old, new) in changes {
                                    let end = match at.checked_add(old.len()) {
                                        Some(end) => end,
                                        None => {
                                            ok = false;
                                            break;
                                        }
                                    };
                                    if end > bytes.len()
                                        || bytes.get(at..end) != Some(old.as_slice())
                                    {
                                        ok = false;
                                        break;
                                    }
                                    ok = replace_range(bytes, at, old.len(), &new);
                                    if !ok {
                                        break;
                                    }
                                }
                            }
                            None => ok = false,
                        },
                    }
                    let Some(bytes) = mirrors.get(&id.key) else {
                        if tx.send((id, None, None)).is_err() {
                            break 'worker;
                        }
                        continue;
                    };
                    if !ok {
                        drop_mirror(&mut mirrors, &thread_live, id.key, &recycle);
                        // Tell the editor the mirror is gone so it sends a full copy.
                        if tx.send((id, None, None)).is_err() {
                            break 'worker;
                        }
                        continue;
                    }
                    let mut index = lock(&thread_recycled).take().unwrap_or_default();
                    Index::parse_into(bytes, &mut index);
                    let indents = id
                        .indents
                        .map(|(regular, tab)| indenter(bytes, &index.tokens, regular, tab));
                    if tx.send((id, Some(index), indents)).is_err() {
                        break 'worker;
                    }
                }
                thread_live.store(0, Ordering::Relaxed);
            });
        Self {
            queue,
            finished: Some(finished),
            spare: Some(spare),
            recycle: recycled,
            live_mirrors,
            thread: spawned.ok(),
        }
    }
    /// Drop the mirror kept for a closed buffer. Reliable even while the job
    /// queue is full: forgets have their own pending list and wake the worker.
    pub fn forget(&self, key: u64) {
        let mut state = lock(&self.queue.state);
        if state.closed {
            return;
        }
        state.dead.insert(key);
        state.forgets.push_back(key);
        self.queue.ready.notify_one();
    }
    /// Take a replaced index back for the next parse, reusing its token,
    /// symbol and scope buffers instead of allocating and faulting them in
    /// again. Keeps at most one spare index alive and releases capacity that
    /// is far beyond what the last parse actually used, so opening one large
    /// file does not pin its peak capacity for the session.
    pub fn retire(&self, mut index: Index) {
        let mut slot = lock(&self.recycle);
        if slot.is_none() {
            shrink_retained(&mut index.tokens);
            shrink_retained(&mut index.symbols);
            shrink_retained(&mut index.declarations);
            shrink_retained(&mut index.nests);
            *slot = Some(index);
        } else {
            drop(slot);
            drop(index);
        }
    }
    /// An empty buffer for the next snapshot, reusing a finished one if any.
    pub fn spare(&self) -> Vec<u8> {
        let mut bytes = self
            .spare
            .as_ref()
            .and_then(|receiver| receiver.try_iter().last())
            .unwrap_or_default();
        bytes.clear();
        bytes
    }
    pub fn submit(&self, id: Snapshot, job: Job) -> bool {
        let mut state = lock(&self.queue.state);
        if state.closed || state.jobs.len() >= WORK_QUEUE_CAPACITY {
            return false;
        }
        state.jobs.push_back((id, job));
        self.queue.ready.notify_one();
        true
    }
    pub fn ready(&self) -> impl Iterator<Item = Finished> + '_ {
        self.finished
            .as_ref()
            .into_iter()
            .flat_map(|receiver| receiver.try_iter())
    }
    #[cfg(test)]
    fn mirror_count(&self) -> usize {
        self.live_mirrors.load(Ordering::SeqCst)
    }
    #[cfg(test)]
    fn dead_len(&self) -> usize {
        lock(&self.queue.state).dead.len()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Close the result channels first so a worker blocked sending a
        // finished snapshot wakes up and exits instead of deadlocking join.
        self.finished.take();
        self.spare.take();
        {
            let mut state = lock(&self.queue.state);
            state.closed = true;
            state.jobs.clear();
            state.forgets.clear();
            state.dead.clear();
        }
        self.queue.ready.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.live_mirrors.store(0, Ordering::Relaxed);
    }
}

#[test]
fn declarations_are_not_definitions() {
    let src = b"#define A 5\nstruct Point {}; void f(); /* void g(){} */ int h(int a){return a;}";
    let index = Index::parse(src);
    let names: Vec<&[u8]> = index.symbols.iter().map(|s| s.name.as_slice()).collect();
    assert_eq!(names, [&b"A"[..], b"Point", b"h"]);
    assert_eq!(index.at(8).unwrap().kind(), Identifier);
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
        key: 1,
    };
    assert!(worker.submit(id(1, Some((4, 8))), Job::Full(src.clone())));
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
    assert_eq!(
        columns,
        Some(vec![src.len(), index.unwrap().tokens.len(), 4, 8])
    );
    assert!(worker.submit(id(2, None), Job::Full(src)));
    loop {
        if let Some((_, index, columns)) = worker.ready().next() {
            assert!(index.is_some());
            assert_eq!(columns, None);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn worker_applies_mirrored_changes_and_requests_a_full_copy_when_lost() {
    fn columns(bytes: &[u8], _: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        vec![bytes.len(), regular, tab]
    }
    let worker = Worker::spawn(columns);
    let src = b"int a;\nint b;".to_vec();
    let id = |ticket, revision| Snapshot {
        ticket,
        revision,
        indents: Some((4, 4)),
        key: 9,
    };
    let wait = |worker: &Worker| {
        for _ in 0..1000 {
            if let Some(result) = worker.ready().next() {
                return result;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("worker result missing");
    };
    assert!(worker.submit(id(1, 1), Job::Full(src.clone())));
    let (_, index, _) = wait(&worker);
    let first = index.unwrap();
    assert_eq!(first.tokens.len(), Index::parse(&src).tokens.len());
    let at = src.len();
    let mut changed = src.clone();
    changed.extend_from_slice(b"\nint c;");
    let insert = b"\nint c;".to_vec();
    assert!(worker.submit(id(2, 2), Job::Changes(vec![(at, Vec::new(), insert)]),));
    let (_, index, _) = wait(&worker);
    let second = index.unwrap();
    let expected = Index::parse(&changed);
    assert_eq!(second.tokens.len(), expected.tokens.len());
    for (got, want) in second.tokens.iter().zip(&expected.tokens) {
        assert_eq!((got.at(), got.end()), (want.at(), want.end()));
    }
    // A change whose old bytes do not match drops the mirror and reports it.
    assert!(worker.submit(
        id(3, 3),
        Job::Changes(vec![(0, b"xx".to_vec(), b"yy".to_vec())]),
    ));
    let (_, index, _) = wait(&worker);
    assert!(index.is_none());
    assert!(worker.submit(id(4, 4), Job::Full(b"int d;".to_vec())));
    let (_, index, _) = wait(&worker);
    assert!(index.is_some());
}

#[test]
fn tokens_stay_small_enough_for_huge_files() {
    assert_eq!(std::mem::size_of::<Token>(), 12);
}

#[test]
fn parse_into_reuses_the_index_buffers() {
    let first = b"int a; void f(int x){ return; }";
    let second = b"struct P { int x; }; void g(){ f(1); }";
    let mut reused = Index::default();
    Index::parse_into(first, &mut reused);
    assert_eq!(reused.tokens, Index::parse(first).tokens);
    let tokens_cap = reused.tokens.capacity();
    let symbols_cap = reused.symbols.capacity();
    let nests_cap = reused.nests.capacity();
    Index::parse_into(first, &mut reused);
    assert_eq!(reused.tokens.capacity(), tokens_cap);
    assert_eq!(reused.symbols.capacity(), symbols_cap);
    assert_eq!(reused.nests.capacity(), nests_cap);
    Index::parse_into(second, &mut reused);
    let fresh = Index::parse(second);
    assert_eq!(reused.tokens, fresh.tokens);
    assert_eq!(reused.symbols, fresh.symbols);
    assert_eq!(reused.nests, fresh.nests);
    assert_eq!(reused.declarations, fresh.declarations);
    // Buffers are reused without shrinking on every parse, while retained
    // capacity stays bounded by the preallocation cap (excess is released by
    // `Worker::retire`, not by churning on every parse).
    assert!(reused.tokens.capacity() >= reused.tokens.len());
    assert!(reused.tokens.capacity() <= MAX_PREALLOC_TOKENS.max(tokens_cap));
}

#[test]
fn parse_into_caps_token_preallocation_for_large_sources() {
    // One identifier token plus Eof: the old preallocation reserved up to
    // MAX_TOKENS for a source this large; the cap keeps it at 256K.
    let src = vec![b'a'; 12 << 20];
    let index = Index::parse(&src);
    assert_eq!(index.tokens.len(), 2);
    assert!(
        index.tokens.capacity() <= MAX_PREALLOC_TOKENS * 2,
        "capacity {} exceeds the preallocation cap",
        index.tokens.capacity()
    );
}

#[test]
fn retiring_an_oversized_index_releases_retained_capacity() {
    let mut big = Index::parse(&b"a ".repeat(300_000));
    let huge_cap = big.tokens.capacity();
    assert!(huge_cap > 100_000);
    Index::parse_into(b"int a;", &mut big);
    let small_len = big.tokens.len();
    assert!(big.tokens.capacity() > small_len * 4);
    let worker = Worker::spawn(|_, _, _, _| vec![]);
    worker.retire(big);
    let slot = lock(&worker.recycle);
    let retained = slot.as_ref().expect("retired index kept as spare");
    assert_eq!(retained.tokens.len(), small_len);
    assert!(retained.tokens.capacity() < huge_cap);
    assert!(retained.tokens.capacity() <= small_len.saturating_mul(4).max(RETAIN_FLOOR));
}

#[test]
fn a_retired_index_comes_back_through_the_worker() {
    fn columns(_: &[u8], _: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        vec![regular, tab]
    }
    let worker = Worker::spawn(columns);
    let src = b"int a;\nint f(int x) { return x; }\n".to_vec();
    let id = |ticket| Snapshot {
        ticket,
        revision: 5,
        indents: None,
        key: 1,
    };
    let wait = |worker: &Worker| {
        for _ in 0..1000 {
            if let Some(result) = worker.ready().next() {
                return result;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("worker result missing");
    };
    assert!(worker.submit(id(1), Job::Full(src.clone())));
    let (_, index, _) = wait(&worker);
    let first = index.unwrap();
    let expected = Index::parse(&src);
    assert_eq!(first.tokens, expected.tokens);
    worker.retire(first);
    assert!(worker.submit(id(2), Job::Full(src)));
    let (_, index, _) = wait(&worker);
    assert_eq!(index.unwrap().tokens, expected.tokens);
}

#[test]
fn delimiter_heavy_sources_are_bounded_and_compact() {
    let normal = b"int main(void) { struct P { int x; }; return f(g(1)); }";
    let fresh = Index::parse(normal);
    let mut reused = Index::default();
    Index::parse_into(normal, &mut reused);
    assert_eq!(reused.tokens, fresh.tokens);
    assert_eq!(reused.symbols, fresh.symbols);
    assert_eq!(reused.declarations, fresh.declarations);
    assert_eq!(reused.nests, fresh.nests);
    assert!(std::mem::size_of::<Nest>() <= 24);
    let src = vec![b'('; MAX_NESTS + 50_000];
    let start = std::time::Instant::now();
    let index = Index::parse(&src);
    assert!(index.tokens.len() <= MAX_TOKENS);
    assert!(index.nests.len() <= MAX_NESTS);
    assert_eq!(index.nests.len(), MAX_NESTS);
    assert!(index.tokens.len() < src.len());
    for pos in [0, src.len() / 2, src.len()] {
        assert!(index.at(pos).is_none_or(|t| t.end() <= src.len()));
        assert!(index.enclosing(pos).take(16).count() <= 16);
    }
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn worker_keeps_a_bounded_index_for_pathological_input() {
    fn columns(_: &[u8], _: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        vec![regular, tab]
    }
    let worker = Worker::spawn(columns);
    let src = vec![b'('; MAX_NESTS + 50_000];
    let id = Snapshot {
        ticket: 1,
        revision: 1,
        indents: None,
        key: 1,
    };
    assert!(worker.submit(id, Job::Full(src)));
    for _ in 0..2000 {
        if let Some((_, index, _)) = worker.ready().next() {
            let index = index.expect("bounded index");
            assert_eq!(index.nests.len(), MAX_NESTS);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("worker result missing");
}

#[test]
fn worker_changes_of_every_shape_match_a_fresh_parse() {
    fn columns(_: &[u8], _: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        vec![regular, tab]
    }
    let worker = Worker::spawn(columns);
    let id = |ticket| Snapshot {
        ticket,
        revision: ticket as u64,
        indents: None,
        key: 7,
    };
    let wait = |worker: &Worker| {
        for _ in 0..1000 {
            if let Some((_, index, _)) = worker.ready().next() {
                return index.expect("index");
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("worker result missing");
    };
    let mut text = b"int a; void f(int x){ return x; }\n".to_vec();
    assert!(worker.submit(id(1), Job::Full(text.clone())));
    let _ = wait(&worker);
    let jobs: &[(usize, usize, &[u8])] = &[
        (0, 0, b"// head\n"),
        (4, 2, b"long_name;\nstruct S { int y; };"),
        (usize::MAX, 0, b"\nend"),
        (7, 9, b""),
        (3, 1, b" int m;\n"),
    ];
    let mut ticket = 2;
    for &(pos, len, new) in jobs {
        let at = if pos == usize::MAX {
            text.len()
        } else {
            pos.min(text.len())
        };
        let old_len = len.min(text.len() - at);
        let end = at + old_len;
        let old = text[at..end].to_vec();
        let mut next = text.clone();
        next.splice(at..end, new.iter().copied());
        assert!(worker.submit(id(ticket), Job::Changes(vec![(at, old, new.to_vec())])));
        let got = wait(&worker);
        let want = Index::parse(&next);
        assert_eq!(got.tokens, want.tokens, "at {at}");
        assert_eq!(got.symbols, want.symbols, "at {at}");
        assert_eq!(got.declarations, want.declarations, "at {at}");
        assert_eq!(got.nests, want.nests, "at {at}");
        text = next;
        ticket += 1;
    }
}

#[test]
fn enclosing_walk_is_capped_and_malformed_delimiters_do_not_panic() {
    let src = format!("{}x{}", "{".repeat(2000), "}".repeat(2000));
    let index = Index::parse(src.as_bytes());
    let pos = 2000;
    let count = index.enclosing(pos).count();
    assert!(count > 0);
    assert!(count <= MAX_ENCLOSING_DEPTH, "{count}");
    // Unclosed deep nesting is bounded in work even though it yields no scope.
    let unclosed = vec![b'('; MAX_NESTS + 10];
    let index = Index::parse(&unclosed);
    let start = std::time::Instant::now();
    assert_eq!(index.enclosing(unclosed.len()).count(), 0);
    assert!(start.elapsed().as_secs() < 2);
    // Stray closers and an empty source parse without panicking.
    let index = Index::parse(b"}}))]");
    assert_eq!(index.enclosing(0).count(), 0);
    assert_eq!(Index::parse(b"").enclosing(usize::MAX).count(), 0);
}

#[test]
fn lexer_honors_an_explicit_token_budget() {
    let src = b"a;".repeat(100);
    let tokens: Vec<_> = Lexer::with_limit(&src, 10).collect();
    assert_eq!(tokens.len(), 10);
    let all: Vec<_> = Lexer::new(&src).collect();
    assert!(all.len() > 10);
}

#[test]
fn worker_releases_forgotten_mirrors_and_shrinks_the_dead_set() {
    fn columns(bytes: &[u8], _: &[Token], regular: usize, tab: usize) -> Vec<usize> {
        std::thread::sleep(std::time::Duration::from_millis(20));
        vec![bytes.len(), regular, tab]
    }
    let worker = Worker::spawn(columns);
    let snapshot = |key: u64| Snapshot {
        ticket: key as usize,
        revision: key,
        indents: Some((4, 4)),
        key,
    };
    let wait_mirror = |worker: &Worker, want: usize| {
        for _ in 0..1000 {
            if worker.mirror_count() == want {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("mirror count did not reach {want}");
    };
    assert!(worker.submit(snapshot(1), Job::Full(b"int a;".to_vec())));
    wait_mirror(&worker, 1);
    for _ in 0..1000 {
        if worker.ready().next().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // Fill the bounded job queue while the worker is busy on a slow parse.
    let mut keys = vec![];
    let mut key = 2u64;
    while key < 100 {
        if !worker.submit(snapshot(key), Job::Full(b"int b;".to_vec())) {
            break;
        }
        keys.push(key);
        key += 1;
    }
    assert!(!keys.is_empty());
    // Forget every key, including key 1 whose mirror already exists; these
    // must be reliable even though the job queue is full.
    worker.forget(1);
    for &key in &keys {
        worker.forget(key);
    }
    for _ in 0..1000 {
        while worker.ready().next().is_some() {}
        if worker.mirror_count() == 0 && worker.dead_len() == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!(
        "forgotten mirrors/dead entries left: {} / {}",
        worker.mirror_count(),
        worker.dead_len()
    );
}
