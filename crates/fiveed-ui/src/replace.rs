use super::*;
use crate::ident::is_word;
use fiveed_core::EditGroup;

/// Largest number of replacements one command may apply across all buffers.
pub(super) const MAX_REPLACEMENTS: usize = 100_000;
/// Cap on an identifier scan used as a replacement/search query.
const MAX_IDENT_SCAN: usize = 64 << 10;

struct ReplaceOutcome {
    applied: usize,
    limited: bool,
}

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
        let pos = self.views[p].cursor.min(b.len());
        let mut range = pos..pos;
        let mut scanned = 0usize;
        while range.start > 0 && scanned < MAX_IDENT_SCAN {
            if !b.byte(range.start - 1).is_some_and(is_word) {
                break;
            }
            let prev = b.prev(range.start);
            if prev >= range.start {
                break;
            }
            range.start = prev;
            scanned += 1;
        }
        scanned = 0;
        while scanned < MAX_IDENT_SCAN && b.byte(range.end).is_some_and(is_word) {
            let next = b.next(range.end);
            if next <= range.end {
                break;
            }
            range.end = next;
            scanned += 1;
        }
        range
    }
    fn replace_all(
        &mut self,
        range: Range<usize>,
        needle: &[u8],
        replacement: &[u8],
        group: EditGroup,
        budget: usize,
    ) -> io::Result<ReplaceOutcome> {
        let qlen = needle.len();
        if self.readonly
            || qlen == 0
            || range.start > range.end
            || range.end > self.doc.buffer.len()
        {
            return Ok(ReplaceOutcome {
                applied: 0,
                limited: false,
            });
        }
        if range.start == range.end || qlen > range.end - range.start {
            return Ok(ReplaceOutcome {
                applied: 0,
                limited: false,
            });
        }
        let mut pi = Vec::new();
        if pi.try_reserve_exact(qlen).is_err() {
            return Err(io::Error::other("Not enough memory to search"));
        }
        pi.resize(qlen, 0);
        let mut k = 0usize;
        for i in 1..qlen {
            while k > 0 && needle[i] != needle[k] {
                k = pi[k - 1];
            }
            if needle[i] == needle[k] {
                k += 1;
            }
            pi[i] = k;
        }
        let mut edits: Vec<Edit<'_>> = Vec::new();
        if budget > 0 && edits.try_reserve(budget).is_err() {
            return Err(io::Error::other("Not enough memory for replacements"));
        }
        const CHUNK: usize = 64 << 10;
        let mut limited = false;
        let mut j = 0usize;
        let mut pos = range.start;
        let mut base = range.start;
        'outer: while base < range.end && !limited {
            let end = (base + CHUNK).min(range.end);
            let cow = self.doc.buffer.slice(base..end);
            for &c in cow.as_ref() {
                pos += 1;
                while j > 0 && c != needle[j] {
                    j = pi[j - 1];
                }
                if c == needle[j] {
                    j += 1;
                }
                if j == qlen {
                    if edits.len() >= budget {
                        limited = true;
                        break 'outer;
                    }
                    let start = pos - qlen;
                    edits.push(Edit {
                        range: start..pos,
                        text: replacement,
                    });
                    // Matches are non-overlapping, like the historical
                    // `windows().position` scan advanced past each match.
                    j = 0;
                }
            }
            base = end;
        }
        let applied = edits.len();
        if applied > 0
            && let Err(e) = self
                .doc
                .buffer
                .edit_in_group(&edits, &mut self.views, group)
        {
            debug_assert!(false, "replacement ranges are disjoint: {e}");
            return Err(io::Error::other("Could not apply replacements"));
        }
        Ok(ReplaceOutcome { applied, limited })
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
                if range.end - range.start > MAX_QUERY_INPUT {
                    return Err(io::Error::other(format!(
                        "Search text is too long (max {MAX_QUERY_INPUT} bytes)"
                    )));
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
            let mut count = 0usize;
            let mut limited = false;
            for f in self.files.iter_mut() {
                let range = if kind == Some(command::ReplaceKind::AllBuffers) {
                    0..f.doc.buffer.len()
                } else if f.id == r.file {
                    r.range.clone()
                } else {
                    continue;
                };
                let budget = MAX_REPLACEMENTS.saturating_sub(count);
                let outcome = f.replace_all(range, &r.query, r.input.as_bytes(), group, budget)?;
                count += outcome.applied;
                if outcome.limited {
                    limited = true;
                    break;
                }
            }
            self.session.message = if limited {
                "Replacement limit reached".into()
            } else {
                format!("{count} replacements")
            };
            return Ok(false);
        }
        r.replacement = Some(std::mem::take(&mut r.input));
        Ok(self.replace_seek(r, r.range.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fiveed_config::{Bindings, Config};

    fn editor_with(bytes: Vec<u8>) -> Editor {
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let id = e.panes[0].file;
        e.files[id].doc.buffer = Buffer::new(bytes);
        e
    }

    #[test]
    fn replace_all_stops_at_the_replacement_cap() {
        let len = 1 << 20;
        let mut e = editor_with(vec![b'a'; len]);
        let id = e.panes[0].file;
        let started = std::time::Instant::now();
        let outcome = e.files[id]
            .replace_all(0..len, b"a", b"", EditGroup::next_group(), MAX_REPLACEMENTS)
            .unwrap();
        assert_eq!(outcome.applied, MAX_REPLACEMENTS);
        assert!(outcome.limited);
        assert_eq!(e.files[id].doc.buffer.len(), len - MAX_REPLACEMENTS);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));

        // The same call through the command reports the limit cleanly.
        let mut e = editor_with(vec![b'a'; len]);
        e.run(ReplaceInBuffer).unwrap();
        e.input("", 0, Some("a"));
        e.input("Return", 0, None);
        e.input("", 0, Some(""));
        e.input("Return", 0, None);
        assert_eq!(e.session.message, "Replacement limit reached");
        assert_eq!(e.buffer().len(), len - MAX_REPLACEMENTS);
    }

    #[test]
    fn replace_all_long_needle_is_linear() {
        let len = 1 << 20;
        let mut e = editor_with(vec![b'a'; len]);
        let id = e.panes[0].file;
        let mut needle = vec![b'a'; 8192];
        *needle.last_mut().unwrap() = b'b';
        let started = std::time::Instant::now();
        let outcome = e.files[id]
            .replace_all(
                0..len,
                &needle,
                b"x",
                EditGroup::next_group(),
                MAX_REPLACEMENTS,
            )
            .unwrap();
        assert_eq!(outcome.applied, 0);
        assert!(!outcome.limited);
        assert_eq!(e.files[id].doc.buffer.len(), len);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn identifier_scan_is_capped_on_a_giant_word() {
        let len = 4 << 20;
        let mut e = editor_with(vec![b'a'; len]);
        let id = e.panes[0].file;
        e.files[id].views[0].cursor = len / 2;
        let started = std::time::Instant::now();
        let range = e.files[id].identifier(0);
        assert!(!range.is_empty());
        assert!(range.end - range.start <= MAX_IDENT_SCAN * 2);
        assert!(range.end <= len);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn oversized_selection_replace_query_is_rejected() {
        let len = MAX_QUERY_INPUT + 100;
        let mut e = editor_with(vec![b'a'; len]);
        let id = e.panes[0].file;
        e.files[id].views[0] = View {
            cursor: 0,
            mark: Some(len),
        };
        let err = e.start_replace(QueryReplaceSelection).unwrap_err();
        assert!(err.to_string().contains("too long"));
        assert!(e.query.is_none());
    }
}
