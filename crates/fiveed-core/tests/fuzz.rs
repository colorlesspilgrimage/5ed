//! Deterministic seeded hostile-input tests for buffer operations.
use fiveed_core::{Buffer, Edit, View};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 16) as u32
    }
    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n.max(1)
    }
}

fn random_bytes(rng: &mut Rng, max: usize) -> Vec<u8> {
    let n = rng.below(max + 1);
    (0..n)
        .map(|_| {
            let alphabet = b"\n\r\t \0\xff\xc3\xa9abc{}()";
            if rng.below(3) == 0 {
                alphabet[rng.below(alphabet.len())]
            } else {
                (rng.next() & 0xff) as u8
            }
        })
        .collect()
}

#[test]
fn seeded_random_edits_undo_redo_and_reload_stay_consistent() {
    for seed in 1..=24u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut b = Buffer::new(random_bytes(&mut rng, 200));
        let mut views = [
            View {
                cursor: 0,
                mark: None,
            },
            View {
                cursor: b.len(),
                mark: Some(0),
            },
        ];
        for _ in 0..80 {
            match rng.below(6) {
                0 | 1 => {
                    let len = b.len();
                    let a = rng.below(len + 1);
                    let z = a + rng.below(len - a + 1);
                    let text = random_bytes(&mut rng, 20);
                    let _ = b.edit(
                        &[Edit {
                            range: a..z,
                            text: &text,
                        }],
                        &mut views,
                    );
                }
                2 => {
                    let _ = b.undo(&mut views);
                }
                3 => {
                    let _ = b.redo(&mut views);
                }
                4 => {
                    let data = random_bytes(&mut rng, 200);
                    let _ = b.reload(&data, true, &mut views);
                }
                _ => {
                    let query = random_bytes(&mut rng, 4);
                    let from = rng.below(b.len() + 1);
                    for reverse in [false, true] {
                        if let Some(at) = b.find(&query, from, reverse) {
                            assert!(at + query.len() <= b.len());
                        }
                    }
                }
            }
            assert!(
                views
                    .iter()
                    .all(|v| v.cursor <= b.len() && v.mark.is_none_or(|m| m <= b.len()))
            );
            let pos = rng.below(b.len() + 1);
            assert!(b.row(pos) < b.line_count());
            let line = b.line(b.row(pos));
            assert!(line.start <= line.end && line.end <= b.len());
            let next = b.next(pos);
            let prev = b.prev(next);
            assert!(next >= pos && next <= b.len(), "{pos} -> {next}");
            assert!(prev <= next);
        }
    }
}

#[test]
fn pathological_buffers_stay_addressable() {
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        vec![b'a'; 1 << 20],
        vec![b'\t'; 1 << 18],
        b"e\xcc\x81".repeat(50_000),
        vec![0; 100_000],
        b"\r\n".repeat(50_000),
        vec![0xff; 100_000],
    ];
    for data in cases {
        let mut b = Buffer::new(data.clone());
        let mut views = [View::default()];
        for pos in [0, data.len() / 2, data.len()] {
            assert!(b.row(pos) < b.line_count());
            let _ = b.next(pos);
            let _ = b.prev(pos);
            let _ = b.find(b"a", pos, false);
            let _ = b.find(b"a", pos, true);
        }
        // Replace the whole buffer, undo, and reload it.
        let _ = b.edit(
            &[Edit {
                range: 0..b.len(),
                text: b"x",
            }],
            &mut views,
        );
        assert_eq!(&*b.bytes(), b"x");
        assert!(b.undo(&mut views));
        assert_eq!(&*b.bytes(), data.as_slice());
        let _ = b.reload(b"", true, &mut views);
        assert!(b.is_empty());
    }
}
