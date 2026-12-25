use super::*;
use std::os::unix::ffi::OsStrExt;

/// The sanitized search/display label of one buffer row.
fn buffer_label(f: &File) -> String {
    let path = f
        .doc
        .path()
        .and_then(Path::parent)
        .map_or(String::new(), |p| p.display().to_string());
    format!(
        "{}{}   {}",
        clean_limited(&f.label, 1024),
        if f.doc.buffer.is_dirty() { " *" } else { "" },
        clean_limited(&path, 2048)
    )
}

/// `(lowered label, label)` when the buffer label matches `needle`.
fn buffer_match(f: &File, needle: &str) -> Option<(String, String)> {
    let label = buffer_label(f);
    let lowered = label.to_lowercase();
    lowered.contains(needle).then_some((lowered, label))
}

impl Editor {
    /// The buffer lister choices, filtered by `filter` and ranked by the
    /// lister kind. Wired through `Query::choices`; never consulted on its own.
    pub(super) fn buffer_choices(&self, filter: &str, kind: command::BufferLister) -> Vec<Choice> {
        let needle = filter.to_lowercase();
        let pane = self.panes[self.active];
        let preferred = if kind == command::BufferLister::Kill {
            Some(pane.file)
        } else {
            pane.previous
        };
        let mut items = self
            .files
            .iter()
            .filter_map(|f| {
                let (lowered, label) = buffer_match(f, &needle)?;
                let exact = lowered == needle;
                let (text, status) = label.split_once("   ").unwrap_or((&label, ""));
                Some((
                    (!exact, Some(f.id) != preferred, f.id == pane.file),
                    Choice {
                        text: text.trim_end().into(),
                        status: status.trim().into(),
                        action: ChoiceAction::Buffer(f.id),
                        ..Choice::default()
                    },
                ))
            })
            .collect::<Vec<_>>();
        items.sort_by_cached_key(|(key, _)| *key);
        items.into_iter().map(|(_, choice)| choice).collect()
    }

    /// Number of rows [`Editor::buffer_choices`] would return, without
    /// building and sorting the row choices.
    pub(super) fn buffer_choices_len(&self, filter: &str, _kind: command::BufferLister) -> usize {
        let needle = filter.to_lowercase();
        if needle.is_empty() {
            return self.files.len();
        }
        self.files
            .iter()
            .filter(|f| buffer_match(f, &needle).is_some())
            .count()
    }
    pub(super) fn quick_swap(&mut self) {
        let p = self.active;
        let pane = self.panes[p];
        let other = pane.previous.unwrap_or_else(|| {
            if pane.file == self.scratch {
                self.files.iter().last().map_or(self.scratch, |f| f.id)
            } else {
                self.scratch
            }
        });
        self.show(p, other)
    }
    pub(super) fn kill(&mut self, id: FileId, confirmed: bool) -> io::Result<()> {
        if id == self.scratch || id == self.messages {
            return Err(io::Error::other("This is a built-in buffer"));
        }
        if self.files.get(id).is_none() {
            return Err(io::Error::other("No such buffer"));
        }
        if self.build.output == Some(id) && self.building() {
            return Err(io::Error::other("Build still running"));
        }
        if !confirmed && self.files[id].doc.buffer.is_dirty() {
            self.set_query(Some(Query::Confirm {
                target: id,
                action: command::CloseConfirm::Discard,
            }));
            return Ok(());
        }
        self.replay = None;
        self.worker.forget(id.0);
        if self.files.remove(id).is_none() {
            return Err(io::Error::other("No such buffer"));
        }
        self.untrack_reload_file(id);
        if self.session.jump_list == Some(id) {
            self.session.jump_list = None
        }
        for f in self.files.iter_mut() {
            let mut changed = false;
            for hit in &mut f.list.hits {
                if hit.target == Some(id) {
                    hit.anchor = None;
                    hit.target = None;
                    changed = true;
                }
            }
            if changed {
                f.list.bump();
            }
        }
        for pane in &mut self.panes {
            if pane.previous == Some(id) {
                pane.previous = None;
            }
            if pane.file == id {
                let file = pane.previous.unwrap_or(self.scratch);
                *pane = Pane {
                    file,
                    show_scrollbar: pane.show_scrollbar,
                    hide_bar: pane.hide_bar,
                    ..Pane::default()
                };
            }
        }
        self.session.jumps.retain(|(file, _)| *file != id);
        if self.build.output == Some(id) {
            self.build.output = None
        }
        if self.build.output.is_none() {
            self.build.visible = false
        }
        Ok(())
    }
    pub(super) fn related_file(&mut self, cmd: Command) -> io::Result<()> {
        let p = self.active;
        let f = self.file();
        let pos = f.views[p].cursor;
        let parent = f
            .doc
            .path()
            .and_then(Path::parent)
            .unwrap_or(&self.build.directory);
        let path = if cmd == OpenFileInQuotes {
            let b = &f.doc.buffer;
            let line = b.line(b.row(pos));
            let s = b.slice(line.clone());
            let mut quotes = s
                .iter()
                .enumerate()
                .filter_map(|(i, &ch)| (ch == b'"').then_some(i));
            let (a, z) = loop {
                let Some((a, z)) = quotes.next().zip(quotes.next()) else {
                    return Err(io::Error::other(
                        "Place the cursor inside a quoted filename",
                    ));
                };
                if (a..=z).contains(&(pos - line.start)) {
                    break (a, z);
                }
            };
            parent.join(std::ffi::OsStr::from_bytes(&s[a + 1..z]))
        } else {
            let path = f
                .doc
                .path()
                .ok_or_else(|| io::Error::other("No file path"))?;
            let extensions: &[&str] = match path.extension().and_then(|s| s.to_str()) {
                Some("c" | "cpp" | "cc" | "cxx") => &["h", "hpp", "hh", "hxx"],
                _ => &["cpp", "c", "cc", "cxx"],
            };
            extensions
                .iter()
                .map(|ext| path.with_extension(ext))
                .find(|path| path.is_file())
                .ok_or_else(|| io::Error::other("No matching source or header"))?
        };
        if !path.is_file() {
            return Err(io::Error::other("File not found"));
        }
        let other = self.other()?;
        self.open(&path, Some(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with_labels() -> Editor {
        let mut e = Editor::new(
            &Config::default(),
            Bindings::default(),
            Config::default(),
            "",
        );
        let mut evil = File::new(Document::scratch(), "evil\x1b[31m.rs", false);
        evil.doc.buffer = Buffer::new(b"dirty\n".to_vec());
        e.files.push(evil);
        e
    }

    #[test]
    fn buffer_lister_rows_and_counts_share_filtering() {
        let e = editor_with_labels();
        for filter in ["", "scratch", "SCRATCH", "evil", "EVIL", "missing", "x"] {
            for kind in [command::BufferLister::Switch, command::BufferLister::Kill] {
                let rows = e.buffer_choices(filter, kind);
                assert_eq!(
                    rows.len(),
                    e.buffer_choices_len(filter, kind),
                    "buffer count for {filter:?}"
                );
                for row in rows {
                    assert!(!row.text.chars().any(char::is_control));
                    assert!(!row.status.chars().any(char::is_control));
                }
            }
        }
        let rows = e.buffer_choices("evil", command::BufferLister::Switch);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].text.contains('\u{fffd}'));
    }
}
