//! Keys of the Branches, Remotes, Tags and Worktrees lists, the push
//! questions, and moving the panel between worktrees, submodules and the
//! superproject.
use super::{Key, Panel, Question, files_tab};
use fiveed_config::SHIFT;
use fiveed_git::{Action, Item, ListKind, refs::RefAction};
use std::{ffi::OsString, path::PathBuf};

pub(super) const HELP: &str = "BRANCHES   [ ] Remotes, Tags, Worktrees
Space  Check out       n  New branch from it
R      Rename          d  Delete (asks)
M      Merge into the current branch
r      Rebase the current branch onto it
Remotes: Space makes a local branch, d deletes on the remote
Tags: Space checks out (detached), d deletes
Worktrees: Space/Enter go into it, n add, d remove, D force
SUBMODULES   (Files box, [ ])
Space/Enter  Go into it    u  Init and update
-            Back up to the superproject";

fn refs(a: RefAction) -> Action {
    Action::Refs(a)
}

impl Panel {
    pub(super) fn branches_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if mods & !SHIFT != 0 {
            return Key::Unhandled;
        }
        let shift = mods & SHIFT != 0;
        let space = matches!(key, "Space" | " ");
        match (key, item) {
            // Branches
            ("R", Some(Item::Branch(b))) if shift => self.ask(Question::Rename(b)),
            (_, Some(Item::Branch(b))) if space => {
                if self.current().as_ref() == Some(&b) {
                    self.log = "That branch is checked out already".into()
                } else {
                    self.apply(Action::Switch(b))
                }
            }
            ("N", Some(Item::Branch(b))) if !shift => self.ask(Question::Branch(b)),
            ("D", Some(Item::Branch(b))) if !shift => {
                if self.current().as_ref() == Some(&b) {
                    self.log =
                        "The checked out branch cannot be deleted. Check out another branch first"
                            .into()
                } else {
                    self.confirm("Delete branch", Action::Delete(b))
                }
            }
            ("M", Some(Item::Branch(b) | Item::Remote(b))) if shift => self.merge(b, false),
            ("R", Some(Item::Branch(b) | Item::Remote(b))) if !shift => self.merge(b, true),

            // Remotes
            (_, Some(Item::Remote(b))) if space => self.apply(refs(RefAction::CheckoutRemote(b))),
            ("N", Some(Item::Remote(b) | Item::Tag(b))) if !shift => self.ask(Question::Branch(b)),
            ("D", Some(Item::Remote(b))) if !shift => self.ask(Question::Confirm(
                format!(
                    "Delete {} on the remote? It cannot be undone.",
                    b.to_string_lossy()
                ),
                refs(RefAction::DeleteRemote(b)),
            )),

            // Tags
            (_, Some(Item::Tag(t))) if space => self.apply(refs(RefAction::CheckoutTag(t))),
            ("D", Some(Item::Tag(t))) if !shift => {
                self.confirm("Delete tag", refs(RefAction::DeleteTag(t)))
            }
            ("M" | "R", Some(Item::Tag(_))) => self.log = "Merge or rebase onto a branch".into(),

            // Worktrees
            ("Return", Some(Item::Worktree(w))) => self.enter_worktree(w),
            (_, Some(Item::Worktree(w))) if space => self.enter_worktree(w),
            ("N", _) if self.list() == ListKind::Worktrees && !shift => {
                self.ask(Question::Text(
                    "New worktree: the folder (a new branch gets its name)".into(),
                    Box::new(|path| refs(RefAction::AddWorktree(path))),
                ));
                if let Some(p) = &mut self.prompt {
                    p.text = "../".into()
                }
            }
            ("D", Some(Item::Worktree(w))) => {
                if self.state.as_ref().is_some_and(|s| s.root == w) {
                    self.log = "The panel is in that worktree. Switch to another one first".into()
                } else if shift {
                    self.ask(Question::Confirm(
                        "Remove the worktree and its folder, with changes that are not committed?"
                            .into(),
                        refs(RefAction::RemoveWorktree(w, true)),
                    ))
                } else {
                    self.ask(Question::Confirm(
                        "Remove the worktree and its folder?".into(),
                        refs(RefAction::RemoveWorktree(w, false)),
                    ))
                }
            }
            ("M" | "R", Some(Item::Worktree(_))) => (),
            _ => return Key::Unhandled,
        }
        Key::Done
    }

    /// The checked out branch.
    fn current(&self) -> Option<OsString> {
        self.state.as_ref()?.refs.branch.clone()
    }

    /// Ask to merge `name` into the current branch, or rebase onto it.
    fn merge(&mut self, name: OsString, rebase: bool) {
        let Some(head) = self
            .current()
            .filter(|_| self.state.as_ref().is_some_and(|s| !s.unborn))
        else {
            self.log = "Check out a branch first".into();
            return;
        };
        if head == name {
            self.log = if rebase {
                "Select another branch to rebase onto"
            } else {
                "Select another branch to merge in"
            }
            .into();
            return;
        }
        let (head, other) = (head.to_string_lossy(), name.to_string_lossy());
        let (text, action) = if rebase {
            (
                format!("Rebase {head} onto {other}?"),
                RefAction::Rebase(name),
            )
        } else {
            (
                format!("Merge {other} into {head}?"),
                RefAction::Merge(name),
            )
        };
        self.ask(Question::Confirm(text, refs(action)))
    }

    /// Point the panel at another working tree and read it.
    pub(super) fn switch_dir(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.lists = Default::default();
        self.stage = None;
        self.help = false;
        self.reload()
    }

    fn enter_worktree(&mut self, path: PathBuf) {
        if self.state.as_ref().is_some_and(|s| s.root == path) {
            self.log = "The panel is in that worktree already".into();
            return;
        }
        self.switch_dir(path);
        self.log = "Switched to the worktree".into()
    }

    /// Go into a submodule of the Submodules list.
    pub(super) fn enter_submodule(&mut self, path: PathBuf) {
        let Some(state) = &self.state else { return };
        if state.refs.uninitialized.contains(&path) {
            self.log = "Not initialized. Press u to fetch and check it out".into();
            return;
        }
        let dir = state.root.join(path);
        self.sub[files_tab()] = 0;
        self.switch_dir(dir)
    }

    /// `-`: back up to the repository this one is a submodule of.
    pub(super) fn superproject(&mut self) {
        match self
            .state
            .as_ref()
            .and_then(|s| s.refs.superproject.clone())
        {
            Some(dir) => {
                self.switch_dir(dir);
                self.log = "Back in the repository above".into()
            }
            None => self.log = "This repository is not a submodule".into(),
        }
    }

    /// `P`: push, or offer to publish a branch that has no upstream.
    pub(super) fn push(&mut self) {
        let Some(state) = &self.state else { return };
        let Some(branch) = state.refs.branch.clone() else {
            self.log = "Check out a branch to push".into();
            return;
        };
        if state.refs.upstream.is_some() {
            self.ask(Question::Confirm(
                "Push to the configured remote?".into(),
                Action::Push,
            ));
            return;
        }
        let Some(remote) = state.refs.push_remote().map(ToOwned::to_owned) else {
            self.log = "There is no remote to push to".into();
            return;
        };
        self.ask(Question::Confirm(
            format!(
                "Push {} to {} and use it as the upstream?",
                branch.to_string_lossy(),
                remote.to_string_lossy()
            ),
            refs(RefAction::PushNew(remote, branch)),
        ))
    }

    /// A follow-up question after `action` failed with the message in the log.
    pub(super) fn failed(&mut self, action: Action) {
        let log = self.log.clone();
        match action {
            Action::Delete(b) if log.contains("not fully merged") => self.ask(Question::Confirm(
                "The branch has commits that are not merged. Delete it anyway?".into(),
                refs(RefAction::ForceDelete(b)),
            )),
            Action::Push | Action::Refs(RefAction::PushNew(..))
                if ["rejected", "non-fast-forward", "fetch first"]
                    .iter()
                    .any(|m| log.contains(m)) =>
            {
                self.ask(Question::Confirm(
                    "The remote has commits you do not have. Force push (with lease)?".into(),
                    refs(RefAction::ForcePush),
                ))
            }
            _ => (),
        }
    }
}
