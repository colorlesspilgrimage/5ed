//! Remote branches, tags, worktrees and submodules, plus merge, rebase and
//! the push variants.
use super::{Item, Preview, Repository, Snapshot};
use std::io;

#[derive(Clone, Debug)]
pub enum RefAction {}

/// Extra state read with each refresh.
#[derive(Clone, Debug, Default)]
pub struct Info {}

/// Called at the end of each refresh to add rows and fill `Info`.
pub(crate) fn read(_repo: &Repository, _state: &mut Snapshot) -> io::Result<()> {
    Ok(())
}

impl RefAction {
    pub(crate) fn run(self, _repo: &Repository, _state: &Snapshot) -> io::Result<String> {
        match self {}
    }
}

/// Text for the preview pane of a remote branch, tag, worktree or submodule.
pub(crate) fn preview(_repo: &Repository, _item: &Item) -> io::Result<Preview> {
    Ok(Preview::default())
}
