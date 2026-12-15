use super::*;
use std::fs;

pub(super) fn is_code(path: &Path, extensions: &str) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            !ext.is_empty() && extensions.split('.').any(|candidate| candidate == ext)
        })
}

impl Editor {
    pub(super) fn global_history(&mut self, redo: bool) {
        let groups = self
            .files
            .iter()
            .filter(|f| !f.readonly)
            .filter_map(|f| f.doc.buffer.history_group(redo));
        let Some(group) = (if redo { groups.min() } else { groups.max() }) else {
            return;
        };
        let mut first = None;
        let mut visible = false;
        for f in self.files.iter_mut() {
            let id = f.id;
            if f.readonly {
                continue;
            }
            let b = &mut f.doc.buffer;
            while b.history_group(redo) == Some(group) {
                if redo {
                    b.redo(&mut f.views);
                } else {
                    b.undo(&mut f.views);
                }
                first.get_or_insert(id);
                visible |= self.panes.iter().any(|p| p.file == id);
            }
        }
        if !visible && let Some(id) = first {
            self.show(self.active, id);
        }
    }

    pub(super) fn open_code(&mut self, recursive: bool) -> io::Result<()> {
        let mut dirs = vec![self.build.directory.clone()];
        let mut paths = vec![];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let ty = entry.file_type()?;
                if recursive && ty.is_dir() {
                    dirs.push(entry.path());
                } else if ty.is_file() && is_code(&entry.path(), &self.extensions) {
                    paths.push(entry.path());
                }
            }
        }
        paths.sort_unstable();
        let before = self.files.len();
        for path in paths {
            self.open(&path, None)?;
        }
        self.message = format!("Opened {} files", self.files.len() - before);
        Ok(())
    }

    pub(super) fn close_code(&mut self) -> io::Result<()> {
        let mut kept = 0;
        let ids = self
            .files
            .iter()
            .rev()
            .filter(|f| f.id != self.scratch && f.id != self.messages)
            .map(|f| f.id)
            .collect::<Vec<_>>();
        for id in ids {
            let f = &self.files[id];
            if !f.readonly && f.doc.path().is_some_and(|p| is_code(p, &self.extensions)) {
                if f.doc.buffer.is_dirty() {
                    kept += 1;
                } else {
                    self.kill(id, false)?;
                }
            }
        }
        if kept > 0 {
            self.message = format!("Kept {kept} unsaved buffers open");
        }
        Ok(())
    }

    pub(super) fn file_query(&mut self, cmd: Command) -> io::Result<()> {
        let file = self.panes[self.active].file;
        if self.files[file].readonly || self.files[file].doc.path().is_none() {
            return Err(io::Error::other("Choose a saved file first"));
        }
        self.ask(cmd);
        Ok(())
    }

    pub(super) fn confirm_close(
        &mut self,
        target: FileId,
        action: command::CloseConfirm,
    ) -> io::Result<()> {
        if action == command::CloseConfirm::Delete {
            self.files[target].doc.delete()?;
        }
        self.kill(target, true)
    }

    pub(super) fn save_as(&mut self, id: FileId, name: &str, rename: bool) -> io::Result<()> {
        if name.is_empty() {
            return Ok(());
        }
        let f = &self.files[id];
        let dir = if rename {
            f.doc
                .path()
                .and_then(Path::parent)
                .ok_or_else(|| io::Error::other("Missing parent"))?
        } else {
            &self.build.directory
        };
        let path = std::path::absolute(dir.join(name))?;
        if self.files.iter().any(|f| f.doc.path() == Some(&path)) {
            return Err(io::Error::other("Destination is already open"));
        }
        let f = &mut self.files[id];
        if rename {
            f.doc.rename(&path)?;
        } else {
            f.prepare_save();
            f.doc.save_new(&path)?;
        }
        f.refresh_name(&self.extensions);
        // A freshly named scratch buffer takes over the old scratch handle;
        // a new empty scratch buffer goes back into the first slot. Other
        // holders keep their stable FileId, so no references need rewriting.
        if id == self.scratch {
            self.files.move_to_end(id);
            let fresh = self
                .files
                .insert(0, File::new(Document::scratch(), "*scratch*", false));
            self.scratch = fresh;
        }
        for file in self.files.iter_mut() {
            for hit in &mut file.list.hits {
                if hit.target == Some(id) {
                    hit.path = Some(path.clone());
                }
            }
        }
        if rename {
            self.indent_before_save(id);
            self.files[id].save()?;
        }
        Ok(())
    }
}
