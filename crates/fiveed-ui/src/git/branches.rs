//! Keys of the Branches, Remotes, Tags and Worktrees lists.
use super::{Key, Panel, Question};
use fiveed_config::SHIFT;
use fiveed_git::{Action, Item};

pub(super) const HELP: &str = "BRANCHES   [ ] Remotes, Tags, Worktrees
Space  Switch          n  New
R      Rename          d  Delete";

impl Panel {
    pub(super) fn branches_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if mods & !SHIFT != 0 {
            return Key::Unhandled;
        }
        let shift = mods & SHIFT != 0;
        match (key, item) {
            ("R", Some(Item::Branch(b))) if shift => self.ask(Question::Rename(b)),
            ("Space" | " ", Some(Item::Branch(b))) => self.apply(Action::Switch(b)),
            ("N", Some(Item::Branch(b))) if !shift => self.ask(Question::Branch(b)),
            ("D", Some(Item::Branch(b))) if !shift => {
                self.confirm("Delete branch", Action::Delete(b))
            }
            _ => return Key::Unhandled,
        }
        Key::Done
    }
}
