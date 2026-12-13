//! Keys of the Commits list.
use super::{Key, Panel, Question};
use fiveed_config::SHIFT;
use fiveed_git::{Action, Item};

pub(super) const HELP: &str = "COMMITS
n      Branch here     t  Revert";

impl Panel {
    pub(super) fn commits_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if mods & !SHIFT != 0 {
            return Key::Unhandled;
        }
        let shift = mods & SHIFT != 0;
        match (key, item) {
            ("N", Some(Item::Commit(c))) if !shift => self.ask(Question::Branch(c.into())),
            ("T", Some(Item::Commit(c))) if !shift => self.confirm("Revert", Action::Revert(c)),
            _ => return Key::Unhandled,
        }
        Key::Done
    }
}
