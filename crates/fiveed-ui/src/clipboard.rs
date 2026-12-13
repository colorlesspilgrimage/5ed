use super::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Clipboard {
    history: VecDeque<Vec<u8>>,
    publish: bool,
    last: Option<PasteRange>,
}
struct PasteRange {
    file: usize,
    pane: usize,
    revision: u64,
    range: Range<usize>,
    index: usize,
}

impl Clipboard {
    pub(super) fn record(&mut self, data: Vec<u8>, publish: bool) {
        self.publish = publish;
        if self.history.front() == Some(&data) {
            return;
        }
        self.last = None;
        self.history.push_front(data);
        let mut bytes = 0;
        for (i, entry) in self.history.iter().enumerate() {
            bytes += entry.len();
            if i >= 64 || (i > 0 && bytes > 16 << 20) {
                self.history.truncate(i);
                break;
            }
        }
    }
    pub(super) fn top(&self) -> &[u8] {
        self.history.front().map_or(&[], Vec::as_slice)
    }
    pub(super) fn reset(&mut self) {
        self.last = None
    }
    pub(super) fn paste(
        &mut self,
        file: usize,
        f: &mut File,
        pane: usize,
        next: bool,
        notepad: bool,
    ) {
        if self.history.is_empty() {
            return;
        }
        let pos = f.views[pane].cursor;
        let (range, index) = if next
            && let Some(last) = &self.last
            && last.file == file
            && last.pane == pane
            && last.revision == f.doc.buffer.revision()
            && last.range.end == pos
        {
            (last.range.clone(), (last.index + 1) % self.history.len())
        } else {
            (
                f.views[pane]
                    .selection()
                    .filter(|_| notepad)
                    .unwrap_or(pos..pos),
                0,
            )
        };
        let text = &self.history[index];
        let start = range.start;
        f.change(pane, range, text);
        f.views[pane].mark = Some(start);
        self.last = Some(PasteRange {
            file,
            pane,
            revision: f.doc.buffer.revision(),
            range: start..start + text.len(),
            index,
        })
    }
}
impl Editor {
    /// Only request Wayland selection contents on a paste action.
    pub fn needs_selection(&self, key: &str, mods: u8) -> bool {
        let mut cmd = self.key_command(key, mods);
        if let Some(q) = &self.prompt {
            if key == "Return" && q.cmd == CommandLister {
                cmd = q.matches().nth(q.selected).map(|e| e.id)
            } else {
                return key == "V" && mods == fiveed_config::CONTROL;
            }
        } else if self.git.as_ref().is_some_and(|g| g.focus) {
            return key == "V" && mods == fiveed_config::CONTROL;
        }
        matches!(
            cmd,
            Some(
                Paste
                    | PasteAndIndent
                    | PasteNext
                    | PasteNextAndIndent
                    | AgentPaste
                    | ClipboardRecordClip
            )
        )
    }
    pub fn accept_selection(&mut self, text: String) {
        // Keep original bytes when a binary selection comes back from the
        // desktop as the UTF-8 representation we published.
        if self
            .clipboard
            .history
            .front()
            .is_some_and(|s| String::from_utf8_lossy(s) == text)
        {
            return;
        }
        self.clipboard.record(text.into_bytes(), false)
    }
    pub fn take_selection(&mut self) -> Option<String> {
        std::mem::take(&mut self.clipboard.publish)
            .then(|| String::from_utf8_lossy(self.clipboard.top()).into_owned())
    }
}
