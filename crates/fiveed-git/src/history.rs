//! History editing: reword, drop, squash, fixup, edit, reorder, reset,
//! cherry-pick, checkout of a commit and reflog undo.
use super::{Repository, Snapshot};
use std::io;

#[derive(Clone, Debug)]
pub enum Edit {}

/// Extra state read with each refresh.
#[derive(Clone, Debug, Default)]
pub struct Info {}

/// Called at the end of each refresh to add rows and fill `Info`.
pub(crate) fn read(_repo: &Repository, _state: &mut Snapshot) -> io::Result<()> {
    Ok(())
}

impl Edit {
    pub(crate) fn run(self, _repo: &Repository, _state: &Snapshot) -> io::Result<String> {
        match self {}
    }
}
