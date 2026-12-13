use super::{Buffer, EditGroup, Operation, View, line_starts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endings {
    Binary,
    Lf,
    Crlf,
}
impl Endings {
    pub fn detect(data: &[u8]) -> Self {
        let data = &data[..data.len().min(8192)];
        let mut balance = 0;
        for (i, &c) in data.iter().enumerate() {
            match c {
                0 => return Self::Binary,
                b'\r' if data.get(i + 1) != Some(&b'\n') => return Self::Binary,
                b'\r' => balance += 2,
                b'\n' => balance -= 1,
                _ => (),
            }
        }
        if balance > 0 { Self::Crlf } else { Self::Lf }
    }
    pub fn newline(self) -> &'static [u8] {
        if self == Self::Crlf { b"\r\n" } else { b"\n" }
    }
}

impl Buffer {
    pub fn detect_endings(&self) -> Endings {
        Endings::detect(&self.slice(0..self.len().min(8192)))
    }

    /// Record only the offsets of carriage returns. Applying one ordinary
    /// edit per line would repeatedly shift all subsequent line starts.
    pub fn normalize_endings(&mut self, mode: Endings, views: &mut [View]) {
        if mode == Endings::Binary {
            return;
        }
        let data = self.bytes();
        let mut old = vec![];
        let mut new = vec![];
        for (i, &c) in data.iter().enumerate() {
            if c == b'\r' {
                old.push(i);
            } else if c == b'\n' && mode == Endings::Crlf {
                new.push(i - old.len() + new.len());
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
            view.cursor = translate(view.cursor);
            view.mark = view.mark.map(translate);
        }
        self.anchors.retain(|weak| {
            let Some(anchor) = weak.upgrade() else {
                return false;
            };
            anchor.set(translate(anchor.get()));
            true
        });
        self.starts.truncate(1);
        self.starts.extend(line_starts(&data));
        self.gap = data.len()..data.len();
        self.storage = data;
    }
}
