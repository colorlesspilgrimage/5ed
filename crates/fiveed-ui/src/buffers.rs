use super::*;
use std::os::unix::ffi::OsStrExt;

fn remap(slot: usize, removed: usize) -> Option<usize> {
    (slot != removed).then(|| slot - usize::from(slot > removed))
}

impl Editor {
    pub(super) fn buffer_choices(&self, q: &Prompt) -> Vec<(usize, String)> {
        let needle = q.input.to_lowercase();
        let pane = self.panes[self.active];
        let mut items = self
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let path = f
                    .doc
                    .path()
                    .and_then(Path::parent)
                    .map_or(String::new(), |p| p.display().to_string());
                let label = format!(
                    "{}{}   {}",
                    f.label,
                    if f.doc.buffer.is_dirty() { " *" } else { "" },
                    path
                );
                if !label.to_lowercase().contains(&needle) {
                    return None;
                }
                Some((i, label))
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|(i, _)| {
            let preferred = if q.cmd == InteractiveKillBuffer {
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
        items
    }
    pub(super) fn quick_swap(&mut self) {
        let p = self.active;
        let pane = self.panes[p];
        let other = pane.previous.unwrap_or_else(|| {
            if pane.file == 0 {
                self.files.len() - 1
            } else {
                0
            }
        });
        self.show(p, other)
    }
    pub(super) fn kill(&mut self, id: usize, confirmed: bool) -> io::Result<()> {
        if id < 2 {
            return Err(io::Error::other("This is a built-in buffer"));
        }
        if self.build.output == Some(id) && self.building() {
            return Err(io::Error::other("Build still running"));
        }
        if !confirmed && self.files[id].doc.buffer.is_dirty() {
            self.ask(KillBuffer);
            self.prompt.as_mut().unwrap().target = id;
            return Ok(());
        }
        self.replay = None;
        self.files.remove(id);
        self.jump_list = self.jump_list.and_then(|slot| remap(slot, id));
        for f in &mut self.files {
            for hit in &mut f.list.hits {
                if hit.target == Some(id) {
                    hit.anchor = None
                }
                hit.target = hit.target.and_then(|slot| remap(slot, id));
            }
        }
        for pane in &mut self.panes {
            pane.previous = pane.previous.and_then(|i| remap(i, id));
            if let Some(file) = remap(pane.file, id) {
                pane.file = file
            } else {
                *pane = Pane {
                    file: pane.previous.unwrap_or(0),
                    show_scrollbar: pane.show_scrollbar,
                    hide_bar: pane.hide_bar,
                    ..Pane::default()
                }
            }
        }
        self.jumps.retain_mut(|(i, _)| {
            if let Some(new) = remap(*i, id) {
                *i = new;
                true
            } else {
                false
            }
        });
        self.build.output = self.build.output.and_then(|i| remap(i, id));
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
