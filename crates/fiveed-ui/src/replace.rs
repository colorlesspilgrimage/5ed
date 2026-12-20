use super::*;
use crate::ident::is_word;
use fiveed_core::EditGroup;

pub(super) struct Replace {
    pub cmd: Command,
    pub input: String,
    file: FileId,
    revision: u64,
    range: Range<usize>,
    pub query: Vec<u8>,
    pub replacement: Option<String>,
}

/// What one replace key did with the query.
pub(super) enum Step {
    Keep,
    Close,
    Activate,
}

impl File {
    pub(super) fn identifier(&self, p: usize) -> Range<usize> {
        let b = &self.doc.buffer;
        let pos = self.views[p].cursor;
        let mut range = pos..pos;
        while range.start > 0 && b.byte(range.start - 1).is_some_and(is_word) {
            range.start = b.prev(range.start)
        }
        while b.byte(range.end).is_some_and(is_word) {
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
        let state = Replace {
            cmd,
            input: String::new(),
            file: self.panes[p].file,
            revision: b.revision(),
            range,
            query,
            replacement: None,
        };
        self.set_query(Some(Query::Replace(state)));
        Ok(())
    }

    fn replace_valid(&mut self, r: &Replace) -> bool {
        let p = self.active;
        if self.panes[p].file != r.file || self.buffer().revision() != r.revision {
            self.session.message = "File changed. Replacement cancelled".into();
            false
        } else {
            true
        }
    }

    /// The next replacement match at or after `from`, selecting it. Returns
    /// false when the query must close.
    fn replace_seek(&mut self, r: &mut Replace, from: usize) -> bool {
        let Some(at) = self.buffer().find(&r.query, from, false) else {
            self.session.message = "No more matches".into();
            return false;
        };
        r.range = at..at + r.query.len();
        let p = self.active;
        self.files[r.file].views[p] = View {
            cursor: at,
            mark: Some(r.range.end),
        };
        true
    }

    /// A non-activation key for a replace query.
    pub(super) fn replace_key(
        &mut self,
        r: &mut Replace,
        key: &str,
        mods: u8,
        text: Option<&str>,
    ) -> io::Result<Step> {
        if !self.replace_valid(r) {
            return Ok(Step::Close);
        }
        if key == "Escape" {
            return Ok(Step::Close);
        }
        if r.replacement.is_some() {
            if mods != 0 {
                return Ok(Step::Close);
            }
            if matches!(key, "Y" | "Return" | "Tab") {
                return Ok(Step::Activate);
            }
            let p = self.active;
            let from = r.range.end;
            self.files[r.file].views[p] = View {
                cursor: from,
                mark: None,
            };
            return Ok(if self.replace_seek(r, from) {
                Step::Keep
            } else {
                Step::Close
            });
        }
        match key {
            "Return" => return Ok(Step::Activate),
            "Backspace" => {
                r.input.pop();
            }
            "V" if mods == fiveed_config::CONTROL => {
                let pasted = String::from_utf8_lossy(self.clipboard.top());
                append_query_input(&mut r.input, &pasted);
            }
            _ if mods & !SHIFT == 0 => append_query_input(&mut r.input, text.unwrap_or("")),
            _ => (),
        }
        Ok(Step::Keep)
    }

    /// Resolve Return/confirmation for a replace query. Returns whether it stays open.
    pub(super) fn replace_activate(&mut self, r: &mut Replace) -> io::Result<bool> {
        if !self.replace_valid(r) {
            return Ok(false);
        }
        let p = self.active;
        if let Some(replacement) = r.replacement.as_deref() {
            let len = replacement.len();
            let f = &mut self.files[r.file];
            f.change(p, r.range.clone(), replacement.as_bytes());
            r.revision = f.doc.buffer.revision();
            let from = r.range.start + len;
            f.views[p] = View {
                cursor: from,
                mark: None,
            };
            return Ok(self.replace_seek(r, from));
        }
        if r.query.is_empty() {
            if r.input.is_empty() {
                return Ok(false);
            }
            r.query = std::mem::take(&mut r.input).into_bytes();
            return Ok(true);
        }
        let kind = command::replace_kind(r.cmd);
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
                } else if f.id == r.file {
                    r.range.clone()
                } else {
                    continue;
                };
                count += f.replace_all(range, &r.query, r.input.as_bytes(), group)
            }
            self.session.message = format!("{count} replacements");
            return Ok(false);
        }
        r.replacement = Some(std::mem::take(&mut r.input));
        Ok(self.replace_seek(r, r.range.start))
    }
}
