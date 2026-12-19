//! Editing positions are byte offsets. File contents need not be valid UTF-8.
#![forbid(unsafe_code)]

mod endings;
pub use endings::Endings;
mod file;
pub use file::{DiskRead, Document, read_disk};
use std::{borrow::Cow, ops::Range};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub cursor: usize,
    pub mark: Option<usize>,
}

impl View {
    pub fn selection(&self) -> Option<Range<usize>> {
        self.mark.map(|m| m.min(self.cursor)..m.max(self.cursor))
    }
    fn adjust(&mut self, range: Range<usize>, inserted: usize) {
        let shift = |pos: usize| {
            if pos < range.start {
                pos
            } else if pos <= range.end {
                range.start
            } else {
                pos - range.len() + inserted
            }
        };
        self.mark = self.mark.map(shift);
        self.cursor = shift(self.cursor);
    }
}

/// One transaction may span multiple disjoint original ranges.
pub struct Edit<'a> {
    pub range: Range<usize>,
    pub text: &'a [u8],
}

/// One applied change, in the order a mirror of an earlier revision applies it.
pub struct AppliedChange {
    pub at: usize,
    pub old: Vec<u8>,
    pub new: Vec<u8>,
}

struct Change {
    at: usize,
    old: Vec<u8>,
    new: Vec<u8>,
}

/// Share one ordered group across all buffers affected by a single command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EditGroup(u64);
impl EditGroup {
    pub fn next_group() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}
struct Transaction {
    group: EditGroup,
    before: u64,
    after: u64,
    operation: Operation,
}
enum Operation {
    Text(Vec<Change>),
    Returns { old: Vec<usize>, new: Vec<usize> },
}
impl Transaction {
    fn last_change(&self) -> Option<&Change> {
        match &self.operation {
            Operation::Text(changes) => changes.last(),
            Operation::Returns { .. } => None,
        }
    }
}

/// A byte position attached to the text on its right. The buffer only
/// holds weak references, so discarding a jump list releases its anchors.
#[derive(Clone, Debug)]
pub struct Anchor(std::rc::Rc<std::cell::Cell<usize>>);
impl Anchor {
    pub fn offset(&self) -> usize {
        self.0.get()
    }
}
#[derive(Default)]
pub struct Buffer {
    anchors: Vec<std::rc::Weak<std::cell::Cell<usize>>>,
    storage: Vec<u8>,
    gap: Range<usize>,
    starts: Vec<usize>,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    next: u64,
    state: u64,
    saved: u64,
}

fn line_starts(bytes: &[u8]) -> impl Iterator<Item = usize> + '_ {
    bytes
        .iter()
        .enumerate()
        .filter_map(|(i, b)| (*b == b'\n').then_some(i + 1))
}

/// Compare in 4 KiB blocks, which the compiler turns into memcmp, before
/// finishing byte by byte. A 7 MB reload otherwise stalls a frame.
const BLOCK: usize = 4096;
fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let mut i = 0;
    while i + BLOCK <= n && a[i..i + BLOCK] == b[i..i + BLOCK] {
        i += BLOCK
    }
    i + a[i..n]
        .iter()
        .zip(&b[i..n])
        .take_while(|(x, y)| x == y)
        .count()
}
fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let (a, b) = (&a[a.len() - n..], &b[b.len() - n..]);
    let mut i = 0;
    while i + BLOCK <= n && a[n - i - BLOCK..n - i] == b[n - i - BLOCK..n - i] {
        i += BLOCK
    }
    i + a[..n - i]
        .iter()
        .rev()
        .zip(b[..n - i].iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}
/// Common prefix and suffix of `left + right` and `data`, without
/// overlapping, comparing both sides of a gap in place.
fn common_ends(left: &[u8], right: &[u8], data: &[u8]) -> (usize, usize) {
    let mut prefix = common_prefix(left, data);
    if prefix == left.len() {
        prefix += common_prefix(right, &data[prefix..]);
    }
    let limit = (left.len() + right.len()).min(data.len()) - prefix;
    let mut suffix = common_suffix(right, data).min(limit);
    if suffix == right.len() && suffix < limit {
        suffix += common_suffix(left, &data[..data.len() - suffix]).min(limit - suffix);
    }
    (prefix, suffix)
}

impl Buffer {
    /// Append to a read-only process buffer without storing a second copy in undo.
    pub fn append_output(&mut self, bytes: &[u8]) {
        assert!(self.undo.is_empty() && self.redo.is_empty());
        self.apply(self.len(), 0, bytes, &mut []);
        self.state = self.next;
        self.next += 1;
        self.saved = self.state;
    }
    pub fn new(storage: Vec<u8>) -> Self {
        let starts = std::iter::once(0).chain(line_starts(&storage)).collect();
        let end = storage.len();
        Self {
            storage,
            gap: end..end,
            starts,
            next: 1,
            ..Self::default()
        }
    }
    pub fn anchor(&mut self, at: usize) -> Anchor {
        if self.anchors.len() == self.anchors.capacity() {
            self.anchors.retain(|a| a.strong_count() != 0)
        }
        let anchor = Anchor(std::rc::Rc::new(std::cell::Cell::new(at.min(self.len()))));
        self.anchors.push(std::rc::Rc::downgrade(&anchor.0));
        anchor
    }
    pub fn len(&self) -> usize {
        self.storage.len() - self.gap.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn is_dirty(&self) -> bool {
        self.saved != self.state
    }
    /// End of the last replacement, used to focus an external edit after reload.
    pub fn replacement(&self) -> Option<(usize, &[u8], &[u8])> {
        let change = self.undo.last()?.last_change()?;
        Some((change.at, &change.old, &change.new))
    }
    pub fn last_change(&self) -> Option<usize> {
        let change = self.undo.last()?.last_change()?;
        Some(change.at + change.new.len())
    }
    pub fn revision(&self) -> u64 {
        self.state
    }
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }
    pub fn row(&self, pos: usize) -> usize {
        self.starts.partition_point(|&s| s <= pos) - 1
    }
    pub fn start(&self, row: usize) -> usize {
        self.starts.get(row).copied().unwrap_or(self.len())
    }
    pub fn line(&self, row: usize) -> Range<usize> {
        let start = self.start(row);
        let end = if row + 1 < self.line_count() {
            self.prev(self.start(row + 1))
        } else {
            self.len()
        };
        start..end
    }
    pub fn byte(&self, pos: usize) -> Option<u8> {
        if pos >= self.len() {
            return None;
        }
        Some(
            self.storage[if pos < self.gap.start {
                pos
            } else {
                pos + self.gap.len()
            }],
        )
    }
    pub fn slice(&self, r: Range<usize>) -> Cow<'_, [u8]> {
        let n = self.gap.len();
        if r.end <= self.gap.start {
            Cow::Borrowed(&self.storage[r])
        } else if r.start >= self.gap.start {
            Cow::Borrowed(&self.storage[r.start + n..r.end + n])
        } else {
            Cow::Owned(
                [
                    &self.storage[r.start..self.gap.start],
                    &self.storage[self.gap.end..r.end + n],
                ]
                .concat(),
            )
        }
    }
    /// Append the whole text to `out` with one copy per side of the gap.
    pub fn copy_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.storage[..self.gap.start]);
        out.extend_from_slice(&self.storage[self.gap.end..]);
    }
    pub fn bytes(&self) -> Cow<'_, [u8]> {
        self.slice(0..self.len())
    }
    /// Invalid bytes remain individually editable. CRLF moves as one unit.
    pub fn next(&self, pos: usize) -> usize {
        let Some(first) = self.byte(pos) else {
            return self.len();
        };
        if first == b'\r' && self.byte(pos + 1) == Some(b'\n') {
            return pos + 2;
        }
        let width = match first {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        if width > 1
            && pos + width <= self.len()
            && std::str::from_utf8(&self.slice(pos..pos + width)).is_ok()
        {
            pos + width
        } else {
            pos + 1
        }
    }
    pub fn prev(&self, pos: usize) -> usize {
        let end = pos.min(self.len());
        (end.saturating_sub(4)..end)
            .find(|&i| self.next(i) == end)
            .unwrap_or(end)
    }
    pub fn find(&self, query: &[u8], from: usize, reverse: bool) -> Option<usize> {
        if query.is_empty() || from > self.len() {
            return None;
        }
        let data = self.bytes();
        let windows = data.windows(query.len());
        if reverse {
            windows.take(from).rposition(|w| w == query)
        } else {
            windows
                .skip(from)
                .position(|w| w == query)
                .map(|i| i + from)
        }
    }
    fn move_gap(&mut self, at: usize) {
        let n = self.gap.len();
        if at < self.gap.start {
            self.storage.copy_within(at..self.gap.start, at + n)
        } else if at > self.gap.start {
            self.storage
                .copy_within(self.gap.end..at + n, self.gap.start);
        }
        self.gap = at..at + n;
    }
    fn apply(&mut self, at: usize, removed: usize, text: &[u8], views: &mut [View]) {
        let end = at + removed;
        self.move_gap(at);
        self.gap.end += removed;
        if self.gap.len() < text.len() {
            let extra = (text.len() - self.gap.len()).max(4096);
            let len = self.storage.len();
            self.storage.resize(len + extra, 0);
            self.storage
                .copy_within(self.gap.end..len, self.gap.end + extra);
            self.gap.end += extra;
        }
        self.storage[at..at + text.len()].copy_from_slice(text);
        self.gap.start += text.len();

        let first = self.row(at) + 1;
        let after = self.row(end) + 1;
        if text.len() != removed {
            for p in &mut self.starts[after..] {
                *p = *p - removed + text.len();
            }
        }
        self.starts
            .splice(first..after, line_starts(text).map(|p| p + at));
        self.anchors.retain(|weak| {
            let Some(anchor) = weak.upgrade() else {
                return false;
            };
            let pos = anchor.get();
            if pos >= end {
                anchor.set(pos - removed + text.len())
            } else if pos >= at {
                anchor.set(at)
            }
            true
        });
        for view in views {
            view.adjust(at..end, text.len());
        }
    }

    /// Validate the entire batch before changing any bytes. Apply from the end
    /// so all edit offsets refer to the same pre-edit snapshot.
    pub fn edit(&mut self, edits: &[Edit<'_>], views: &mut [View]) -> Result<(), &'static str> {
        self.edit_in_group(edits, views, EditGroup::next_group())
    }
    /// The changes that turn a copy of the buffer at revision `from` into the
    /// current text, or `None` when `from` is not on the current undo/redo
    /// chain or the chain holds a non-text change.
    pub fn changes_from(&self, from: u64) -> Option<Vec<AppliedChange>> {
        if from == self.state {
            return Some(vec![]);
        }
        let (path, redo) = match self.chain_from(&self.undo, from, true) {
            Ok(Some(p)) => (p, false),
            Err(()) => return None,
            Ok(None) => match self.chain_from(&self.redo, from, false) {
                Ok(Some(p)) => (p, true),
                _ => return None,
            },
        };
        let changes: Vec<&Change> = if redo {
            path.iter().rev().flat_map(|s| s.iter().rev()).collect()
        } else {
            path.iter().rev().flat_map(|s| s.iter()).collect()
        };
        Some(
            changes
                .into_iter()
                .map(|c| {
                    let (old, new) = if redo {
                        (c.new.clone(), c.old.clone())
                    } else {
                        (c.old.clone(), c.new.clone())
                    };
                    AppliedChange { at: c.at, old, new }
                })
                .collect(),
        )
    }
    /// Walk `entries` from the current state back to `from`, collecting only
    /// text changes. `Err` is a broken link or non-text step, `Ok(None)` the
    /// end of the chain without reaching `from`.
    fn chain_from<'a>(
        &'a self,
        entries: &'a [Transaction],
        from: u64,
        undo: bool,
    ) -> Result<Option<Vec<&'a [Change]>>, ()> {
        let mut state = self.state;
        let mut path: Vec<&[Change]> = vec![];
        for t in entries.iter().rev() {
            let (near, far) = if undo {
                (t.after, t.before)
            } else {
                (t.before, t.after)
            };
            if near != state {
                return Err(());
            }
            let Operation::Text(changes) = &t.operation else {
                return Err(());
            };
            path.push(changes.as_slice());
            state = far;
            if state == from {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }
    pub fn history_group(&self, redo: bool) -> Option<EditGroup> {
        Some(
            if redo {
                self.redo.last()?
            } else {
                self.undo.last()?
            }
            .group,
        )
    }
    pub fn edit_in_group(
        &mut self,
        edits: &[Edit<'_>],
        views: &mut [View],
        group: EditGroup,
    ) -> Result<(), &'static str> {
        let mut end = 0;
        for e in edits {
            if e.range.start < end || e.range.start > e.range.end || e.range.end > self.len() {
                return Err("overlapping or invalid edit");
            }
            end = e.range.end;
        }
        let mut changes = vec![];
        for e in edits.iter().rev() {
            let at = e.range.start;
            let old = self.slice(e.range.clone());
            if old.as_ref() == e.text {
                continue;
            }
            let old = old.into_owned();
            self.apply(at, old.len(), e.text, views);
            changes.push(Change {
                at,
                old,
                new: e.text.to_vec(),
            });
        }
        if !changes.is_empty() {
            self.record(group, Operation::Text(changes));
        }
        Ok(())
    }
    fn record(&mut self, group: EditGroup, operation: Operation) {
        self.undo.push(Transaction {
            group,
            before: self.state,
            after: self.next,
            operation,
        });
        self.redo.clear();
        self.state = self.next;
        self.next += 1;
    }
    pub fn undo(&mut self, views: &mut [View]) -> bool {
        let Some(t) = self.undo.pop() else {
            return false;
        };
        match &t.operation {
            Operation::Text(changes) => {
                for c in changes.iter().rev() {
                    self.apply(c.at, c.new.len(), &c.old, views);
                }
            }
            Operation::Returns { old, new } => self.set_returns(new, old, views),
        }
        self.state = t.before;
        self.redo.push(t);
        true
    }
    pub fn redo(&mut self, views: &mut [View]) -> bool {
        let Some(t) = self.redo.pop() else {
            return false;
        };
        match &t.operation {
            Operation::Text(changes) => {
                for c in changes {
                    self.apply(c.at, c.old.len(), &c.new, views);
                }
            }
            Operation::Returns { old, new } => self.set_returns(old, new, views),
        }
        self.state = t.after;
        self.undo.push(t);
        true
    }
    /// External changes form a single undoable edit, preserving anchors in the
    /// common prefix and suffix. Automatic reload must never discard edits.
    pub fn reload(&mut self, data: &[u8], force: bool, views: &mut [View]) -> bool {
        if self.is_dirty() && !force {
            return false;
        }
        let (prefix, suffix) = common_ends(
            &self.storage[..self.gap.start],
            &self.storage[self.gap.end..],
            data,
        );
        let range = prefix..self.len() - suffix;
        self.edit(
            &[Edit {
                range,
                text: &data[prefix..data.len() - suffix],
            }],
            views,
        )
        .expect("valid diff");
        self.saved = self.state;
        true
    }
}

#[cfg(test)]
mod diff_tests {
    use super::{common_ends, common_prefix, common_suffix};
    #[test]
    fn block_comparison_matches_bytewise() {
        let base: Vec<u8> = (0..20000u32).map(|i| (i * 7 % 251) as u8).collect();
        for at in [0, 1, 255, 256, 4095, 4096, 4097, 8192, 12000, 19999] {
            let mut other = base.clone();
            other[at] ^= 1;
            let p = common_prefix(&base, &other);
            assert_eq!(p, at);
            let s = common_suffix(&base, &other);
            assert_eq!(s, base.len() - at - 1);
        }
        assert_eq!(common_prefix(&base, &base[..5000]), 5000);
        assert_eq!(common_suffix(&base, &base[15000..]), 5000);
        assert_eq!(common_prefix(&base, &base), base.len());
        assert_eq!(common_suffix(b"", b"abc"), 0);
    }
    #[test]
    fn changes_from_replay_matches_the_buffer() {
        use super::{Buffer, Edit, View};
        let mut b = Buffer::new(b"one\ntwo\nthree\n".to_vec());
        let mut snapshots = vec![b.bytes().into_owned()];
        let mut views = [View::default()];
        b.edit(
            &[Edit {
                range: 0..0,
                text: b"zero\n",
            }],
            &mut views,
        )
        .unwrap();
        snapshots.push(b.bytes().into_owned());
        b.edit(
            &[Edit {
                range: 9..12,
                text: b"2",
            }],
            &mut views,
        )
        .unwrap();
        snapshots.push(b.bytes().into_owned());
        b.edit(
            &[Edit {
                range: 13..13,
                text: b"!",
            }],
            &mut views,
        )
        .unwrap();
        snapshots.push(b.bytes().into_owned());
        b.undo(&mut views);
        snapshots.push(b.bytes().into_owned());
        b.undo(&mut views);
        snapshots.push(b.bytes().into_owned());
        b.redo(&mut views);
        snapshots.push(b.bytes().into_owned());
        b.edit(
            &[Edit {
                range: 0..4,
                text: b"ONE",
            }],
            &mut views,
        )
        .unwrap();
        snapshots.push(b.bytes().into_owned());
        b.undo(&mut views);
        snapshots.push(b.bytes().into_owned());
        // State ids after each snapshot above.
        let states = [0u64, 1, 2, 3, 2, 1, 2, 4, 2];
        for (i, &from) in states.iter().enumerate() {
            let mirror = &snapshots[i];
            if let Some(changes) = b.changes_from(from) {
                let mut copy = mirror.clone();
                for c in changes {
                    assert_eq!(&copy[c.at..c.at + c.old.len()], &c.old[..], "from {from}");
                    copy.splice(c.at..c.at + c.old.len(), c.new);
                }
                assert_eq!(copy, *b.bytes(), "from {from}");
            }
        }
        // Undoing then editing leaves the old pre-undo state off the chain.
        assert!(b.changes_from(6).is_none());
        let _ = &mut snapshots;
    }
    #[test]
    fn ends_across_a_gap_match_the_joined_text() {
        let base: Vec<u8> = (0..9000u32).map(|i| (i * 13 % 7) as u8).collect();
        let edits: [(usize, usize); 5] =
            [(0, 0), (10, 10), (4096, 5000), (8000, 8300), (8999, 9000)];
        for gap in [0, 1, 4096, 4500, 8999, 9000] {
            let (left, right) = base.split_at(gap);
            for (from, to) in edits {
                for insert in [&b""[..], b"x", &[9u8; 5000]] {
                    let data = [&base[..from], insert, &base[to..]].concat();
                    let naive_prefix = common_prefix(&base, &data);
                    let naive_suffix = common_suffix(&base[naive_prefix..], &data[naive_prefix..]);
                    assert_eq!(
                        common_ends(left, right, &data),
                        (naive_prefix, naive_suffix),
                        "gap {gap} edit {from}..{to} insert {}",
                        insert.len()
                    );
                }
            }
        }
        assert_eq!(common_ends(b"ab", b"cd", b"abcd"), (4, 0));
        assert_eq!(common_ends(b"ab", b"cd", b""), (0, 0));
        assert_eq!(common_ends(b"", b"", b"abc"), (0, 0));
    }
}
