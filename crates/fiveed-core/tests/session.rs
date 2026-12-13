//! Long editing sessions against a flat model: edits, cross-buffer groups,
//! undo, redo, reloads, views and anchors must stay consistent for thousands
//! of steps.
use fiveed_core::*;

/// Replacements against one snapshot, and the bytes after applying them.
type Batch = (Vec<(std::ops::Range<usize>, Vec<u8>)>, Vec<u8>);

struct Rng(u64);
impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit.max(1)
    }
    fn text(&mut self, max: usize) -> Vec<u8> {
        (0..self.below(max + 1))
            .map(|_| b"\n\r\0abc \xff\xe2\x82\xac"[self.below(11)])
            .collect()
    }
}

/// One buffer with its expected history: every reachable state and where
/// the saved state sits in that list.
struct Model {
    buffer: Buffer,
    states: Vec<Vec<u8>>,
    at: usize,
    saved: Option<usize>,
    views: Vec<View>,
    anchors: Vec<Anchor>,
}
impl Model {
    fn new(bytes: &[u8]) -> Self {
        Self {
            buffer: Buffer::new(bytes.to_vec()),
            states: vec![bytes.to_vec()],
            at: 0,
            saved: Some(0),
            views: vec![View::default(), View::default()],
            anchors: vec![],
        }
    }
    fn current(&self) -> &[u8] {
        &self.states[self.at]
    }
    fn push(&mut self, bytes: Vec<u8>) {
        if bytes == self.current() {
            return;
        }
        self.states.truncate(self.at + 1);
        if self.saved.is_some_and(|s| s > self.at) {
            self.saved = None;
        }
        self.states.push(bytes);
        self.at += 1;
    }
    fn random_edits(&mut self, rng: &mut Rng) -> Batch {
        let len = self.current().len();
        let mut cuts: Vec<usize> = (0..rng.below(4) * 2).map(|_| rng.below(len + 1)).collect();
        cuts.sort_unstable();
        let mut edits = vec![];
        for pair in cuts.chunks(2) {
            edits.push((pair[0]..pair[1], rng.text(12)));
        }
        if edits.is_empty() {
            let at = rng.below(len + 1);
            edits.push((at..at, rng.text(12)));
        }
        let mut next = self.current().to_vec();
        for (range, text) in edits.iter().rev() {
            next.splice(range.clone(), text.iter().copied());
        }
        (edits, next)
    }
    fn check(&self) {
        let bytes = self.buffer.bytes();
        assert_eq!(bytes.as_ref(), self.current());
        assert_eq!(
            self.buffer.is_dirty(),
            self.saved != Some(self.at),
            "dirty flag at state {}",
            self.at
        );
        let len = bytes.len();
        let starts: Vec<usize> = std::iter::once(0)
            .chain(
                bytes
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| **b == b'\n')
                    .map(|(i, _)| i + 1),
            )
            .collect();
        assert_eq!(self.buffer.line_count(), starts.len());
        for (row, &start) in starts.iter().enumerate().step_by(7) {
            assert_eq!(self.buffer.start(row), start);
            assert_eq!(self.buffer.row(start), row);
        }
        for v in &self.views {
            assert!(v.cursor <= len, "cursor {} beyond {len}", v.cursor);
            assert!(v.mark.is_none_or(|m| m <= len));
        }
        for a in &self.anchors {
            assert!(a.offset() <= len);
        }
    }
}

fn session(seed: u64, steps: usize) {
    let mut rng = Rng(seed);
    let mut models = vec![
        Model::new(b"int main()\r\n{\n}\n"),
        Model::new(b""),
        Model::new(b"\xff\xfe\0binary\r"),
    ];
    for step in 0..steps {
        let which = rng.below(models.len());
        match rng.below(20) {
            0..=8 => {
                let m = &mut models[which];
                let (edits, next) = m.random_edits(&mut rng);
                let edits: Vec<Edit> = edits
                    .iter()
                    .map(|(range, text)| Edit {
                        range: range.clone(),
                        text,
                    })
                    .collect();
                m.buffer.edit(&edits, &mut m.views).unwrap();
                m.push(next);
            }
            9 => {
                // One group across every buffer, as a replace in all buffers does.
                let group = EditGroup::next_group();
                for m in &mut models {
                    let (edits, next) = m.random_edits(&mut rng);
                    let edits: Vec<Edit> = edits
                        .iter()
                        .map(|(range, text)| Edit {
                            range: range.clone(),
                            text,
                        })
                        .collect();
                    m.buffer.edit_in_group(&edits, &mut m.views, group).unwrap();
                    m.push(next);
                }
            }
            10..=12 => {
                let m = &mut models[which];
                assert_eq!(m.buffer.undo(&mut m.views), m.at > 0);
                m.at = m.at.saturating_sub(1);
            }
            13..=14 => {
                let m = &mut models[which];
                let can = m.at + 1 < m.states.len();
                assert_eq!(m.buffer.redo(&mut m.views), can);
                m.at += usize::from(can);
            }
            15 => {
                // An external rewrite; automatic reload must keep unsaved edits.
                let m = &mut models[which];
                let (_, data) = m.random_edits(&mut rng);
                let force = rng.below(4) == 0;
                let dirty = m.buffer.is_dirty();
                let reloaded = m.buffer.reload(&data, force, &mut m.views);
                assert_eq!(reloaded, force || !dirty);
                if reloaded {
                    m.push(data);
                    m.saved = Some(m.at);
                }
            }
            16 => {
                let m = &mut models[which];
                let len = m.current().len();
                let v = rng.below(m.views.len());
                m.views[v] = View {
                    cursor: rng.below(len + 1),
                    mark: (rng.below(2) == 0).then(|| rng.below(len + 1)),
                };
            }
            17 => {
                let m = &mut models[which];
                let at = rng.below(m.current().len() + 1);
                let anchor = m.buffer.anchor(at);
                m.anchors.push(anchor);
                if m.anchors.len() > 32 {
                    m.anchors.remove(rng.below(32));
                }
            }
            18 => {
                // Mark the buffer as saved by reloading identical bytes.
                let m = &mut models[which];
                if !m.buffer.is_dirty() {
                    let data = m.current().to_vec();
                    assert!(m.buffer.reload(&data, false, &mut m.views));
                    m.saved = Some(m.at);
                }
            }
            _ => {
                let m = &mut models[which];
                let at = rng.below(m.current().len() + 1);
                let mut prev = at;
                for _ in 0..4 {
                    prev = m.buffer.prev(prev);
                }
                assert!(prev <= at);
                assert!(m.buffer.next(at) <= m.current().len());
            }
        }
        // Keep runs bounded so the model's history stays cheap to compare.
        for m in &mut models {
            if m.current().len() > 4096 {
                let m2 = Model::new(&m.current()[..1024]);
                *m = m2;
            }
        }
        if step % 16 == 0 {
            models.iter().for_each(Model::check);
        }
    }
    models.iter().for_each(Model::check);
    // Walking the whole history back and forth must reproduce every state.
    for m in &mut models {
        while m.buffer.undo(&mut m.views) {
            m.at -= 1;
            assert_eq!(m.buffer.bytes().as_ref(), m.current());
        }
        assert_eq!(m.at, 0);
        while m.buffer.redo(&mut m.views) {
            m.at += 1;
        }
        m.check();
    }
}

#[test]
fn long_mixed_session_matches_model() {
    for seed in 1..=4 {
        session(seed, 10_000);
    }
}

#[test]
#[ignore = "heavy: run with --ignored"]
fn very_long_mixed_session_matches_model() {
    for seed in 10..40 {
        session(seed, 50_000);
    }
}

#[test]
fn many_dropped_anchors_do_not_accumulate() {
    let mut b = Buffer::new(b"abc".to_vec());
    let keep = b.anchor(2);
    for i in 0..200_000 {
        drop(b.anchor(i % 4));
    }
    b.edit(
        &[Edit {
            range: 0..0,
            text: b"xy",
        }],
        &mut [],
    )
    .unwrap();
    assert_eq!(keep.offset(), 4);
}
