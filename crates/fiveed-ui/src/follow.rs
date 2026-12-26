//! Replay a reload on a disposable buffer. The file's real contents and undo
//! history are already final, including when the user interrupts playback.
use super::FileId;
use fiveed_core::{Buffer, Edit};
use std::time::Instant;

pub(super) struct Replay {
    pub file: FileId,
    pub revision: u64,
    pub image: Buffer,
    pub cursor: usize,
    start: usize,
    removed: Vec<usize>,
    added: Vec<usize>,
    replacement: Vec<u8>,
    began: Instant,
    pub name: String,
}
fn steps(bytes: &[u8]) -> Option<Vec<usize>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut offsets = vec![0];
    for (pos, ch) in text.char_indices() {
        if ch == '\r' && bytes.get(pos + 1) == Some(&b'\n') {
            continue;
        }
        offsets.push(pos + ch.len_utf8());
    }
    Some(offsets)
}
impl Replay {
    pub fn new(file: FileId, buffer: &Buffer, name: String) -> Option<Self> {
        let (start, old, new) = buffer.replacement()?;
        if buffer.len() > 1024 * 1024 || old.len() + new.len() > 65536 {
            return None;
        }
        let mut bytes = buffer.bytes().into_owned();
        bytes.splice(start..start + new.len(), old.iter().copied());
        Some(Self {
            file,
            revision: buffer.revision(),
            image: Buffer::new(bytes),
            cursor: start + old.len(),
            start,
            removed: steps(old)?,
            added: steps(new)?,
            replacement: new.to_vec(),
            began: Instant::now(),
            name,
        })
    }
    pub fn advance(&mut self) -> bool {
        self.seek(self.began.elapsed().as_secs_f64())
    }
    fn seek(&mut self, elapsed: f64) -> bool {
        let erased = self.removed.len().saturating_sub(1);
        let inserted = self.added.len().saturating_sub(1);
        let erase_time = (erased as f64 / 120.).min(2.);
        let type_time = (inserted as f64 / 80.).min(3.);
        if elapsed >= erase_time + type_time {
            return false;
        }
        let (end, text) = if elapsed < erase_time {
            let step = (elapsed / erase_time * erased as f64) as usize;
            let left = erased.saturating_sub(step).min(erased);
            let at = self.removed.get(left).copied().unwrap_or_default();
            (self.start + at, &[][..])
        } else {
            let done =
                (((elapsed - erase_time) / type_time * inserted as f64) as usize).min(inserted);
            let len = self
                .added
                .get(done)
                .copied()
                .unwrap_or(self.replacement.len())
                .min(self.replacement.len());
            (self.start, &self.replacement[..len])
        };
        if self.cursor != end + text.len() {
            if self
                .image
                .edit(
                    &[Edit {
                        range: end..self.cursor,
                        text,
                    }],
                    &mut [],
                )
                .is_err()
            {
                debug_assert!(false, "replay cursor is within the replay image");
                return false;
            }
            self.cursor = end + text.len()
        }
        true
    }
    pub fn deleting(&self, pos: usize) -> bool {
        self.began.elapsed().as_secs_f64()
            < ((self.removed.len().saturating_sub(1)) as f64 / 120.).min(2.)
            && (self.start..self.cursor).contains(&pos)
    }
}
#[test]
fn preview_is_separate_from_disk_and_history() {
    let mut b = Buffer::new(b"prefix abc suffix".to_vec());
    b.reload(b"prefix XYZ suffix", false, &mut []);
    let mut preview = Replay::new(FileId(0), &b, "tool".into()).unwrap();
    assert!(preview.seek(0.009));
    assert_eq!(&*preview.image.bytes(), b"prefix ab suffix");
    assert!(preview.seek(0.04));
    assert_eq!(&*preview.image.bytes(), b"prefix X suffix");
    assert!(!preview.seek(0.1));
    assert_eq!(&*b.bytes(), b"prefix XYZ suffix");
    assert!(!b.is_dirty());
    b.undo(&mut []);
    assert_eq!(&*b.bytes(), b"prefix abc suffix")
}

#[test]
fn replay_seek_clamps_out_of_range_elapsed_times() {
    let mut b = Buffer::new(b"abc".to_vec());
    b.reload(b"aXYZc", false, &mut []);
    let mut preview = Replay::new(FileId(0), &b, "tool".into()).unwrap();
    for elapsed in [-1.0, 0.0, f64::NAN, f64::INFINITY, 1e9] {
        let _ = preview.seek(elapsed);
        assert!(preview.cursor <= preview.image.len());
    }
}
