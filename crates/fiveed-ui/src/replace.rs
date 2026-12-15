use super::*;
use fiveed_core::EditGroup;

pub(super) struct Replace {
    file: FileId,
    revision: u64,
    range: Range<usize>,
    pub query: Vec<u8>,
    pub replacement: Option<String>,
}

impl File {
    pub(super) fn identifier(&self, p: usize) -> Range<usize> {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let is_word = |i| {
            b.byte(i)
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c >= 128)
        };
        let mut range = pos..pos;
        while range.start > 0 && is_word(range.start - 1) {
            range.start = b.prev(range.start)
        }
        while is_word(range.end) {
            range.end = b.next(range.end)
        }
        range
    }
    fn replace_all(
        &mut self,
        range: Range<usize>,
        needle: &[u8],
        replacement: &[u8],
        group: EditGroup,
    ) -> usize {
        if self.readonly || needle.is_empty() {
            return 0;
        }
        let mut edits = vec![];
        let data = self.doc.buffer.slice(range.clone());
        let mut offset = 0;
        while let Some(found) = data[offset..]
            .windows(needle.len())
            .position(|s| s == needle)
        {
            let start = range.start + offset + found;
            edits.push(Edit {
                range: start..start + needle.len(),
                text: replacement,
            });
            offset += found + needle.len()
        }
        let count = edits.len();
        self.doc
            .buffer
            .edit_in_group(&edits, &mut self.views, group)
            .expect("disjoint matches");
        count
    }
}
impl Editor {
    pub(super) fn start_replace(&mut self, cmd: Command) -> io::Result<()> {
        let Some(kind) = command::replace_kind(cmd) else {
            return Err(io::Error::other("Not a replace command"));
        };
        let p = self.active;
        let f = self.file();
        if f.readonly && kind != command::ReplaceKind::AllBuffers {
            return Err(io::Error::other("Read-only buffer"));
        }
        let b = &f.doc.buffer;
        let v = f.views[p];
        let selected = || {
            v.selection()
                .filter(|r| !r.is_empty())
                .ok_or_else(|| io::Error::other("Select some text first"))
        };
        let range = match kind {
            command::ReplaceKind::Selection | command::ReplaceKind::Range => selected()?,
            command::ReplaceKind::Identifier => f.identifier(p),
            command::ReplaceKind::ToEnd => v.cursor..b.len(),
            command::ReplaceKind::Buffer | command::ReplaceKind::AllBuffers => 0..b.len(),
        };
        let query = match kind {
            command::ReplaceKind::Selection | command::ReplaceKind::Identifier => {
                if range.is_empty() {
                    return Err(io::Error::other("No identifier here"));
                }
                b.slice(range.clone()).into_owned()
            }
            command::ReplaceKind::ToEnd
            | command::ReplaceKind::Range
            | command::ReplaceKind::Buffer
            | command::ReplaceKind::AllBuffers => vec![],
        };
        self.replace = Some(Replace {
            file: self.panes[p].file,
            revision: b.revision(),
            range,
            query,
            replacement: None,
        });
        self.ask(cmd);
        Ok(())
    }
    pub(super) fn replace_input(&mut self, mut q: Prompt, key: &str, mods: u8, text: Option<&str>) {
        let mut state = self.replace.take().unwrap();
        let p = self.active;
        if self.panes[p].file != state.file || self.buffer().revision() != state.revision {
            self.message = "File changed. Replacement cancelled".into();
            return;
        }
        if key == "Escape" {
            return;
        }
        let mut from = state.range.start;
        let kind = command::replace_kind(q.cmd);
        if let Some(replacement) = &state.replacement {
            if mods != 0 {
                return;
            }
            let f = &mut self.files[state.file];
            if matches!(key, "Y" | "Return" | "Tab") {
                f.change(p, state.range.clone(), replacement.as_bytes());
                state.revision = f.doc.buffer.revision();
                from += replacement.len();
            } else {
                from = state.range.end
            }
            f.views[p] = View {
                cursor: from,
                mark: None,
            }
        } else {
            match key {
                "Return" if state.query.is_empty() => {
                    if q.input.is_empty() {
                        return;
                    }
                    state.query = std::mem::take(&mut q.input).into_bytes();
                }
                "Return" => {
                    if matches!(
                        kind,
                        Some(
                            command::ReplaceKind::AllBuffers
                                | command::ReplaceKind::Buffer
                                | command::ReplaceKind::Range
                        )
                    ) {
                        let group = EditGroup::next_group();
                        let mut count = 0;
                        for f in self.files.iter_mut() {
                            let range = if kind == Some(command::ReplaceKind::AllBuffers) {
                                0..f.doc.buffer.len()
                            } else if f.id == state.file {
                                state.range.clone()
                            } else {
                                continue;
                            };
                            count += f.replace_all(range, &state.query, q.input.as_bytes(), group)
                        }
                        self.message = format!("{count} replacements");
                        return;
                    }
                    state.replacement = Some(std::mem::take(&mut q.input));
                }
                "Backspace" => {
                    q.input.pop();
                }
                "V" if mods == fiveed_config::CONTROL => q
                    .input
                    .push_str(&String::from_utf8_lossy(self.clipboard.top())),
                _ if mods & !SHIFT == 0 => q.input.push_str(text.unwrap_or("")),
                _ => (),
            }
        }
        if state.replacement.is_some() {
            let Some(at) = self.buffer().find(&state.query, from, false) else {
                self.message = "No more matches".into();
                return;
            };
            state.range = at..at + state.query.len();
            self.files[state.file].views[p] = View {
                cursor: at,
                mark: Some(state.range.end),
            };
        }
        self.prompt = Some(q);
        self.replace = Some(state)
    }
}
