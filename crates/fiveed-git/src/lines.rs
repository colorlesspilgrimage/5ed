use super::{Action, Preview};
use std::ops::RangeInclusive;

impl Preview {
    /// Construct a partial patch without decoding paths or file contents.
    /// Git recounts each included hunk after unselected edits are projected
    /// back to the source side (the index for either direction).
    pub fn lines(&self, staged: bool, range: RangeInclusive<usize>) -> Option<Action> {
        let mut patch = Vec::new();
        let mut hunk = Vec::new();
        let mut changed = false;
        let mut include_marker = false;
        for (i, line) in self
            .patch(staged)
            .split_inclusive(|&c| c == b'\n')
            .enumerate()
        {
            if line.starts_with(b"@@ ") {
                if changed {
                    patch.extend_from_slice(&hunk);
                }
                hunk.clear();
                changed = false;
                hunk.extend_from_slice(line);
            } else if hunk.is_empty() {
                // A partial deletion or creation would have different file
                // metadata. Leave these and mode changes to whole-file staging.
                if [
                    b"deleted file ".as_slice(),
                    b"new file ",
                    b"old mode ",
                    b"new mode ",
                ]
                .iter()
                .any(|tag| line.starts_with(tag))
                {
                    return None;
                }
                patch.extend_from_slice(line);
            } else if line[0] == b'\\' {
                if include_marker {
                    hunk.extend_from_slice(line);
                }
            } else {
                include_marker = true;
                if matches!(line[0], b'+' | b'-') {
                    if range.contains(&i) {
                        changed = true;
                    } else if (line[0] == b'-') != staged {
                        hunk.push(b' ');
                        hunk.extend_from_slice(&line[1..]);
                        continue;
                    } else {
                        include_marker = false;
                        continue;
                    }
                }
                hunk.extend_from_slice(line);
            }
        }
        if changed {
            patch.extend_from_slice(&hunk);
        }
        patch
            .split(|&c| c == b'\n')
            .any(|s| s.starts_with(b"@@ "))
            .then_some(Action::Patch(patch, staged))
    }
}
