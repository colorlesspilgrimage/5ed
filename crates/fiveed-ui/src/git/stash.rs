//! Keys of the Stash list.
use super::{Key, Panel};
use fiveed_git::{Action, Item};

pub(super) const HELP: &str = "STASH
Space  Apply     g  Pop     d  Drop";

impl Panel {
    pub(super) fn stash_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if mods != 0 {
            return Key::Unhandled;
        }
        match (key, item) {
            ("Space" | " ", Some(Item::Stash(s))) => self.apply(Action::ApplyStash(s)),
            ("G", Some(Item::Stash(s))) => self.apply(Action::PopStash(s)),
            ("D", Some(Item::Stash(s))) => self.confirm("Drop", Action::DropStash(s)),
            _ => return Key::Unhandled,
        }
        Key::Done
    }
}
