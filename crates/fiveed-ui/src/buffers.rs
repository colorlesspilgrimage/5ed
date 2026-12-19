use super::*;
use std::os::unix::ffi::OsStrExt;

impl Editor {
    /// The buffer lister choices, filtered by `filter` and ranked by the
    /// lister kind. Wired through `Query::choices`; never consulted on its own.
    pub(super) fn buffer_choices(&self, filter: &str, kind: command::BufferLister) -> Vec<Choice> {
        let needle = filter.to_lowercase();
        let pane = self.panes[self.active];
        let mut items = self
            .files
            .iter()
            .filter_map(|f| {
                let path = f
                    .doc
                    .path()
                    .and_then(Path::parent)
                    .map_or(String::new(), |p| p.display().to_string());
                let label = format!(
                    "{}{}   {}",
                    clean_limited(&f.label, 1024),
                    if f.doc.buffer.is_dirty() { " *" } else { "" },
                    clean_limited(&path, 2048)
                );
                if !label.to_lowercase().contains(&needle) {
                    return None;
                }
                let (text, status) = label.split_once("   ").unwrap_or((&label, ""));
                Some((
                    f.id,
                    Choice {
                        text: text.trim_end().into(),
                        status: status.trim().into(),
                        action: ChoiceAction::Buffer(f.id),
                        ..Choice::default()
                    },
                ))
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|(i, _)| {
            let preferred = if kind == command::BufferLister::Kill {
                Some(pane.file)
            } else {
                pane.previous
            };
            (
                self.files[*i].label.to_lowercase() != needle,
                Some(*i) != preferred,
                *i == pane.file,
            )
        });
        items.into_iter().map(|(_, choice)| choice).collect()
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
        self.files.remove(id);
        if self.session.jump_list == Some(id) {
            self.session.jump_list = None
        }
        for f in self.files.iter_mut() {
            for hit in &mut f.list.hits {
                if hit.target == Some(id) {
                    hit.anchor = None;
                    hit.target = None;
                }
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
