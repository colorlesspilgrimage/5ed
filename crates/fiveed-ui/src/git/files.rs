//! Keys of the Files and Submodules lists.
use super::{Key, Panel, Question, Stage};
use fiveed_config::SHIFT;
use fiveed_git::{Action, Item};

pub(super) const HELP: &str = "FILES
Space  Stage or unstage    a  All
Enter  Choose lines    v  Range
[ ]    Next or previous hunk
a      Hunk mode       Tab  Switch side
c      Commit          A  Amend
s      Stash           e  Edit";

impl Panel {
    pub(super) fn files_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if mods & !SHIFT != 0 {
            return Key::Unhandled;
        }
        let shift = mods & SHIFT != 0;
        let files = self.list() == fiveed_git::FILES;
        match (key, item) {
            ("Space" | " " | "Return", Some(Item::Submodule(p))) => self.enter_submodule(p),
            ("U", Some(Item::Submodule(p))) if !shift => self.apply(Action::Refs(
                fiveed_git::refs::RefAction::UpdateSubmodule(p),
            )),
            ("Space" | " ", Some(Item::File(f))) => self.apply(Action::Toggle(f)),
            ("E", Some(Item::File(f))) if !shift => return Key::Open(self.dir.join(f.path)),
            ("Return", Some(Item::File(f))) => {
                if f.status == *b"??"
                    || f.status.contains(&b'U')
                    || matches!(&f.status, b"AA" | b"DD")
                {
                    self.log = "Resolve conflicts or stage new files from the file list".into()
                } else {
                    self.stage = Stage::new(&self.preview, false)
                        .or_else(|| Stage::new(&self.preview, true));
                    self.update_lines()
                }
            }
            ("C", _) if files && !shift => self.ask(Question::Commit),
            ("S", _) if files && !shift => self.ask(Question::Stash),
            ("A", _) if files && shift => self.ask(Question::Confirm(
                "Amend the last commit?".into(),
                Action::Amend,
            )),
            ("A", _) if files && !self.lists[fiveed_git::FILES].filter.is_empty() => {
                self.log = "Clear the filter first".into()
            }
            ("A", _) if files => self.apply(Action::All),
            _ => return Key::Unhandled,
        }
        Key::Done
    }
}
