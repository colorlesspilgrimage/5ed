//! Merge, rebase, cherry-pick and revert in progress (continue, abort, skip),
//! conflicts, discarding and ignoring files.
use super::{Repository, Snapshot};
use std::io;

#[derive(Clone, Debug)]
pub enum OpAction {}

/// Extra state read with each refresh.
#[derive(Clone, Debug, Default)]
pub struct Info {}

/// Called at the end of each refresh to add rows and fill `Info`.
pub(crate) fn read(_repo: &Repository, _state: &mut Snapshot) -> io::Result<()> {
    Ok(())
}

impl OpAction {
    pub(crate) fn run(self, _repo: &Repository, _state: &Snapshot) -> io::Result<String> {
        match self {}
    }
}
