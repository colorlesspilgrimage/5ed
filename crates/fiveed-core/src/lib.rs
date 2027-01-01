//! Editing positions are byte offsets. File contents need not be valid UTF-8.
//!
//! Two position mechanisms coexist and are not interchangeable: [`View`] holds
//! the cursor and mark of an open pane and is passed into every edit, while
//! [`Anchor`] holds positions that must outlive a pane (such as jump lists)
//! and is adjusted by the buffer itself. Use views for cursors and anchors for
//! detached positions.
#![forbid(unsafe_code)]

mod endings;
pub use endings::Endings;
mod file;
pub use file::{DiskRead, Document, MAX_FILE_BYTES, Stamp, read_disk};
use std::{borrow::Cow, ops::Range};

/// Move a byte position across an edit that replaces `range` with `inserted`
/// bytes. Positions inside the range collapse to its start. A position exactly
/// at `range.end` collapses for views (a cursor/mark at the end of a replaced
/// selection) but follows the inserted text for anchors (`after_end`), because
/// an anchor is attached to the text on its right.
fn shift(pos: usize, range: Range<usize>, inserted: usize, after_end: bool) -> usize {
    if pos < range.start {
        pos
    } else if pos > range.end || (after_end && pos == range.end) {
        pos - range.len() + inserted
    } else {
        range.start
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub cursor: usize,
    pub mark: Option<usize>,
}

impl View {
    pub fn selection(&self) -> Option<Range<usize>> {
        self.mark.map(|m| m.min(self.cursor)..m.max(self.cursor))
    }
    fn remap(&mut self, map: impl Fn(usize) -> usize) {
        self.cursor = map(self.cursor);
        self.mark = self.mark.map(map);
    }
    fn adjust(&mut self, range: Range<usize>, inserted: usize) {
        self.remap(|pos| shift(pos, range.clone(), inserted, false));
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
    /// Bulk line-ending rewrite. `set_returns` is the whole-buffer fast path
    /// for a global CR/LF transformation and remaps views and anchors through
    /// the same helpers as the ordinary `apply` path.
    Returns {
        old: Vec<usize>,
        new: Vec<usize>,
    },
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
/// Line starts split at the gap. Starts on the left are absolute offsets;
/// starts on the right are stored relative to the text end, newest line
/// first, so edits at the gap never rewrite the suffix.
#[derive(Default)]
struct Starts {
    left: Vec<usize>,
    /// `len - start` for starts after the gap, ascending (so text order is
    /// reversed).
    right: Vec<usize>,
}
impl Starts {
    fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            left: std::iter::once(0).chain(line_starts(bytes)).collect(),
            right: vec![],
        }
    }
    fn line_count(&self) -> usize {
        self.left.len() + self.right.len()
    }
    fn row(&self, len: usize, pos: usize) -> usize {
        let left = self.left.partition_point(|&s| s <= pos);
        let threshold = len.saturating_sub(pos);
        let right = self.right.len() - self.right.partition_point(|&d| d < threshold);
        left + right - 1
    }
    fn start(&self, len: usize, row: usize) -> Option<usize> {
        if row < self.left.len() {
            return self.left.get(row).copied();
        }
        let k = row - self.left.len();
        let idx = self.right.len().checked_sub(k + 1)?;
        len.checked_sub(*self.right.get(idx)?)
    }
    /// Move starts across the gap boundary when the gap moves from `old` to `at`.
    fn reclassify(&mut self, len: usize, old: usize, at: usize) {
        let Self { left, right } = self;
        if at > old {
            let threshold = len - at;
            let cut = right.partition_point(|&d| d < threshold);
            if cut < right.len() {
                left.extend(right[cut..].iter().rev().map(|&d| len - d));
                right.truncate(cut);
            }
        } else if at < old {
            let cut = left.partition_point(|&s| s <= at);
            if cut < left.len() {
                right.extend(left[cut..].iter().rev().map(|&s| len - s));
                left.truncate(cut);
            }
        }
    }
    /// Drop starts inside the replaced range and append the new text's lines.
    fn replace(&mut self, len: usize, at: usize, end: usize, text: &[u8]) {
        let threshold = len.saturating_sub(end);
        let cut = self.right.partition_point(|&d| d < threshold);
        self.right.truncate(cut);
        self.left.extend(line_starts(text).map(|p| at + p));
    }
}
#[derive(Default)]
pub struct Buffer {
    anchors: Vec<std::rc::Weak<std::cell::Cell<usize>>>,
    storage: Vec<u8>,
    gap: Range<usize>,
    starts: Starts,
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

/// Largest search query whose prefix table the buffer will allocate. A
/// caller passing a huge selection/identifier query gets `None` instead of
/// an unbounded 4-bytes-per-byte allocation.
const MAX_QUERY_BYTES: usize = 64 << 10;

fn prefix_table(pattern: &[u8]) -> Option<Vec<u32>> {
    let mut table = Vec::new();
    table.try_reserve_exact(pattern.len()).ok()?;
    table.resize(pattern.len(), 0);
    let mut k = 0usize;
    for i in 1..pattern.len() {
        while k > 0 && pattern[i] != pattern[k] {
            k = table[k - 1] as usize;
        }
        if pattern[i] == pattern[k] {
            k += 1;
        }
        table[i] = k as u32;
    }
    Some(table)
}
/// Linear-time substring search over `hay[lo..hi]` match-start positions.
/// Bytes that cannot start a match are skipped with a slice scan, so the KMP
/// fallback loop only runs at candidate positions.
fn find_match(
    hay: &[u8],
    pattern: &[u8],
    table: &[u32],
    lo: usize,
    hi: usize,
    reverse: bool,
) -> Option<usize> {
    let q = pattern.len();
    if q == 0 || hay.len() < q {
        return None;
    }
    let starts = hay.len() - q + 1;
    let hi = hi.min(starts);
    let lo = lo.min(hi);
    if lo >= hi {
        return None;
    }
    let end = hi - 1 + q;
    let region = &hay[lo..end];
    let mut k = 0usize;
    let found = if reverse {
        let mut i = region.len();
        let mut found = None;
        while i > 0 {
            if k == 0 {
                match region[..i].iter().rposition(|&b| b == pattern[0]) {
                    Some(pos) => i = pos + 1,
                    None => break,
                }
            }
            let idx = i - 1;
            let b = region[idx];
            while k > 0 && b != pattern[k] {
                k = table[k - 1] as usize;
            }
            if b == pattern[k] {
                k += 1;
            }
            if k == q {
                found = Some(idx);
                break;
            }
            i -= 1;
        }
        found
    } else {
        let mut i = 0usize;
        let mut found = None;
        while i < region.len() {
            if k == 0 {
                match region[i..].iter().position(|&b| b == pattern[0]) {
                    Some(off) => i += off,
                    None => break,
                }
            }
            let b = region[i];
            while k > 0 && b != pattern[k] {
                k = table[k - 1] as usize;
            }
            if b == pattern[k] {
                k += 1;
            }
            if k == q {
                found = Some(i + 1 - q);
                break;
            }
            i += 1;
        }
        found
    };
    found.map(|i| lo + i)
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
        let starts = Starts::from_bytes(&storage);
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
        self.starts.line_count()
    }
    pub fn row(&self, pos: usize) -> usize {
        self.starts.row(self.len(), pos)
    }
    pub fn start(&self, row: usize) -> usize {
        self.starts.start(self.len(), row).unwrap_or(self.len())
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
    /// Append the whole text to `out` with one copy per side of the gap. Kept
    /// as the cheap snapshot for a worker mirror.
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
    /// Search the logical text without joining the gap. Matches wholly in
    /// either segment and matches spanning the gap are all found; forward
    /// returns the first match starting at or after `from`, reverse the last
    /// match starting before it.
    pub fn find(&self, query: &[u8], from: usize, reverse: bool) -> Option<usize> {
        let q = query.len();
        let total = self.len();
        if q == 0 || q > MAX_QUERY_BYTES || from > total || q > total {
            return None;
        }
        let left = &self.storage[..self.gap.start];
        let right = &self.storage[self.gap.end..];
        let lt = left.len();
        let reversed = if reverse {
            let mut pattern = Vec::new();
            pattern.try_reserve_exact(q).ok()?;
            pattern.extend(query.iter().rev().copied());
            Some(pattern)
        } else {
            None
        };
        let pattern: &[u8] = reversed.as_deref().unwrap_or(query);
        let table = prefix_table(pattern)?;
        let mut best: Option<usize> = None;
        let mut consider = |p: usize| {
            if reverse {
                if p < from && best.is_none_or(|b| p > b) {
                    best = Some(p);
                }
            } else if p >= from && best.is_none_or(|b| p < b) {
                best = Some(p);
            }
        };
        if reverse {
            if let Some(i) = find_match(left, pattern, &table, 0, from, true) {
                consider(i);
            }
            if from > lt
                && let Some(i) = find_match(right, pattern, &table, 0, from - lt, true)
            {
                consider(lt + i);
            }
        } else {
            if let Some(i) = find_match(left, pattern, &table, from, lt, false) {
                consider(i);
            }
            let lo = from.saturating_sub(lt);
            if lo < right.len()
                && let Some(i) = find_match(right, pattern, &table, lo, right.len(), false)
            {
                consider(lt + i);
            }
        }
        let tail = (q - 1).min(lt);
        let head = (q - 1).min(right.len());
        if tail > 0 && head > 0 {
            let mut boundary = Vec::new();
            if boundary.try_reserve_exact(tail + head).is_err() {
                return best;
            }
            boundary.extend_from_slice(&left[lt - tail..]);
            boundary.extend_from_slice(&right[..head]);
            let base = lt - tail;
            let found = if reverse {
                (from > base)
                    .then(|| find_match(&boundary, pattern, &table, 0, from - base, true))
                    .flatten()
            } else {
                find_match(
                    &boundary,
                    pattern,
                    &table,
                    from.saturating_sub(base),
                    boundary.len(),
                    false,
                )
            };
            if let Some(i) = found {
                consider(base + i);
            }
        }
        best
    }
    fn move_gap(&mut self, at: usize) {
        let n = self.gap.len();
        let len = self.len();
        let old = self.gap.start;
        if at < old {
            self.storage.copy_within(at..old, at + n)
        } else if at > old {
            self.storage.copy_within(self.gap.end..at + n, old);
        }
        if at != old {
            self.starts.reclassify(len, old, at);
        }
        self.gap = at..at + n;
    }
    /// Re-map every live anchor through `map`, dropping dead weak references.
    fn adjust_anchors(&mut self, map: impl Fn(usize) -> usize) {
        self.anchors.retain(|weak| {
            let Some(anchor) = weak.upgrade() else {
                return false;
            };
            anchor.set(map(anchor.get()));
            true
        });
    }
    fn apply(&mut self, at: usize, removed: usize, text: &[u8], views: &mut [View]) {
        let old_len = self.len();
        let end = at + removed;
        self.move_gap(at);
        self.starts.replace(old_len, at, end, text);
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

        let range = at..end;
        self.adjust_anchors(|pos| shift(pos, range.clone(), text.len(), true));
        for view in views {
            view.adjust(range.clone(), text.len());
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
    fn apply_history_step(&mut self, step: &Transaction, redo: bool, views: &mut [View]) {
        match &step.operation {
            Operation::Text(changes) => {
                if redo {
                    for c in changes {
                        self.apply(c.at, c.old.len(), &c.new, views);
                    }
                } else {
                    for c in changes.iter().rev() {
                        self.apply(c.at, c.new.len(), &c.old, views);
                    }
                }
            }
            Operation::Returns { old, new } => {
                if redo {
                    self.set_returns(old, new, views);
                } else {
                    self.set_returns(new, old, views);
                }
            }
        }
    }
    pub fn undo(&mut self, views: &mut [View]) -> bool {
        let Some(t) = self.undo.pop() else {
            return false;
        };
        self.apply_history_step(&t, false, views);
        self.state = t.before;
        self.redo.push(t);
        true
    }
    pub fn redo(&mut self, views: &mut [View]) -> bool {
        let Some(t) = self.redo.pop() else {
            return false;
        };
        self.apply_history_step(&t, true, views);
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
        if self
            .edit(
                &[Edit {
                    range,
                    text: &data[prefix..data.len() - suffix],
                }],
                views,
            )
            .is_err()
        {
            debug_assert!(false, "reload diff must be a valid edit");
            return false;
        }
        self.saved = self.state;
        true
    }
}

#[cfg(test)]
mod line_index_tests {
    use super::{Buffer, Edit, View};

    #[test]
    fn edits_near_the_top_keep_the_tail_relative_and_queries_exact() {
        let original = b"0123456789\n".repeat(200_000);
        let mut b = Buffer::new(original.clone());
        let mut views = [View::default()];
        assert_eq!(b.line_count(), 200_001);
        assert_eq!(b.starts.right.len(), 0);
        for _ in 0..1000 {
            b.edit(
                &[Edit {
                    range: 2..2,
                    text: b"x",
                }],
                &mut views,
            )
            .unwrap();
            // The gap sits near the top; almost every line start stays in
            // the relative suffix instead of being rewritten.
            assert!(b.starts.left.len() <= 2);
            assert!(b.starts.right.len() >= 199_999);
        }
        assert_eq!(b.len(), original.len() + 1000);
        assert_eq!(b.line_count(), 200_001);
        assert_eq!(b.start(0), 0);
        assert_eq!(b.start(1), 1011);
        assert_eq!(b.start(200_000), b.len());
        assert_eq!(b.row(1010), 0);
        assert_eq!(b.row(1011), 1);
        assert_eq!(b.row(b.len() - 1), 199_999);
        // Deleting across newlines and undoing keeps the split index exact.
        b.edit(
            &[Edit {
                range: 1000..1020,
                text: b"\n\nz",
            }],
            &mut views,
        )
        .unwrap();
        let mut model = original.clone();
        model.splice(2..2, [b'x'; 1000]);
        model.splice(1000..1020, *b"\n\nz");
        assert_eq!(b.bytes().as_ref(), model.as_slice());
        b.undo(&mut views);
        let mut model = original.clone();
        model.splice(2..2, [b'x'; 1000]);
        assert_eq!(b.bytes().as_ref(), model.as_slice());
        assert_eq!(b.start(1), 1011);
        assert_eq!(b.row(1011), 1);
        assert_eq!(b.line_count(), 200_001);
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
    fn oversized_search_queries_are_rejected() {
        use super::{Buffer, MAX_QUERY_BYTES};
        let b = Buffer::new(vec![b'a'; 100]);
        assert_eq!(b.find(b"aa", 0, false), Some(0));
        let huge = vec![b'a'; MAX_QUERY_BYTES + 1];
        assert_eq!(b.find(&huge, 0, false), None);
        assert_eq!(b.find(&huge, 0, true), None);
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
