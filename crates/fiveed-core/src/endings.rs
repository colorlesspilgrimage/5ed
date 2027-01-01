use super::{Buffer, EditGroup, Operation, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endings {
    Binary,
    Lf,
    Crlf,
}
impl Endings {
    pub fn detect(data: &[u8]) -> Self {
        let limit = data.len().min(8192);
        Self::detect_parts(&[&data[..limit]])
    }
    /// Detect from one or two contiguous segments without joining them.
    /// Only the first 8192 bytes across the segments are examined.
    pub(super) fn detect_parts(parts: &[&[u8]]) -> Self {
        const LIMIT: usize = 8192;
        let mut balance = 0;
        let mut seen = 0;
        let mut pending_cr = false;
        'parts: for part in parts {
            for &c in *part {
                if seen >= LIMIT {
                    break 'parts;
                }
                seen += 1;
                if pending_cr {
                    if c != b'\n' {
                        return Self::Binary;
                    }
                    balance += 2;
                    pending_cr = false;
                }
                match c {
                    0 => return Self::Binary,
                    b'\r' => pending_cr = true,
                    b'\n' => balance -= 1,
                    _ => (),
                }
            }
        }
        if pending_cr {
            return Self::Binary;
        }
        if balance > 0 { Self::Crlf } else { Self::Lf }
    }
    pub fn newline(self) -> &'static [u8] {
        if self == Self::Crlf { b"\r\n" } else { b"\n" }
    }
}

impl Buffer {
    pub fn detect_endings(&self) -> Endings {
        let limit = self.len().min(8192);
        let left = limit.min(self.gap.start);
        let right = limit - left;
        Endings::detect_parts(&[
            &self.storage[..left],
            &self.storage[self.gap.end..self.gap.end + right],
        ])
    }

    /// Record only the offsets of carriage returns. Applying one ordinary
    /// edit per line would repeatedly shift all subsequent line starts.
    /// Scans the two storage segments directly so the common no-op path never
    /// copies the buffer; the rewrite itself is `set_returns`, the shared
    /// whole-buffer fast path.
    pub fn normalize_endings(&mut self, mode: Endings, views: &mut [View]) {
        if mode == Endings::Binary {
            return;
        }
        if mode == Endings::Lf
            && !self.storage[..self.gap.start].contains(&b'\r')
            && !self.storage[self.gap.end..].contains(&b'\r')
        {
            return;
        }
        let mut old = vec![];
        let mut new = vec![];
        {
            let left = &self.storage[..self.gap.start];
            let right = &self.storage[self.gap.end..];
            let mut pos = 0usize;
            for part in [left, right] {
                for &c in part {
                    if c == b'\r' {
                        old.push(pos);
                    } else if c == b'\n' && mode == Endings::Crlf {
                        new.push(pos - old.len() + new.len());
                    }
                    pos += 1;
                }
            }
        }
        if old != new {
            self.set_returns(&old, &new, views);
            self.record(EditGroup::next_group(), Operation::Returns { old, new });
        }
    }

    pub(super) fn set_returns(&mut self, old: &[usize], new: &[usize], views: &mut [View]) {
        let mut data = Vec::with_capacity(self.len() - old.len() + new.len());
        let mut targets = new.iter().copied().peekable();
        for &c in self.storage[..self.gap.start]
            .iter()
            .chain(&self.storage[self.gap.end..])
        {
            if c == b'\r' {
                continue;
            }
            while targets.peek() == Some(&data.len()) {
                data.push(b'\r');
                targets.next();
            }
            data.push(c);
        }
        data.extend(targets.map(|_| b'\r'));
        let logical: Vec<_> = new.iter().enumerate().map(|(i, &p)| p - i).collect();
        let translate = |offset| {
            let plain = offset - old.partition_point(|&p| p < offset);
            plain + logical.partition_point(|&p| p < plain)
        };
        for view in views {
            view.remap(translate);
        }
        self.adjust_anchors(translate);
        self.starts = super::Starts::from_bytes(&data);
        self.gap = data.len()..data.len();
        self.storage = data;
    }
}
