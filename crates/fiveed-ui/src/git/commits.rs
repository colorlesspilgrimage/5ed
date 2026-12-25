//! Keys of the Commits list, the files of a commit (Enter) and the history
//! state that outlives a refresh (marked commits, the reword message load).
use super::{Choice, Key, List, Panel, Prompt, Question, shift_only};
use crate::clean_limited;
use fiveed_config::{CONTROL, SHIFT};
use fiveed_git::{
    Action, Item, ListKind, Row, Task,
    history::{Commit, Edit, Reset, Step, Undo, undo_plan},
};

/// The files of one commit, shown in the Commits box instead of the commits.
pub(super) struct Drill {
    hash: String,
    pub(super) rows: Vec<Row>,
    pub(super) list: List,
}
enum Loading {
    Files(String, Task<Vec<Row>>),
    Message(String, Task<String>),
}
#[derive(Default)]
pub(super) struct History {
    pub(super) graph: bool,
    /// Commits marked with C, in marking order.
    pub(super) marked: Vec<String>,
    pub(super) drill: Option<Drill>,
    loading: Option<Loading>,
}
impl History {
    pub(super) fn new(graph: bool) -> Self {
        Self {
            graph,
            ..Default::default()
        }
    }
    pub(super) fn busy(&self) -> bool {
        self.loading.is_some()
    }
}

impl Panel {
    /// The selected commit, its index in the unfiltered list, and its details.
    fn commit(&self) -> Option<(usize, &Commit)> {
        let list = &self.lists[ListKind::Commits];
        let index = *list.rows.get(list.cursor)?;
        Some((index, self.state.as_ref()?.history.commits.get(index)?))
    }
    fn shown(c: &Commit) -> String {
        format!("{} {}", c.short, c.subject)
    }
    /// Refuse a history edit that a rebase cannot do; the worker checks again.
    fn guard(&mut self) -> Option<String> {
        let (index, c) = self.commit()?;
        let hash = c.hash.clone();
        let commits = &self.state.as_ref()?.history.commits;
        let prefix = commits.get(..=index)?;
        if prefix.iter().any(|c| c.parents > 1) {
            self.log = "There is a merge commit in the way: a rebase would flatten it. Use the shell for this".into();
            return None;
        }
        Some(hash)
    }
    fn ask_edit(&mut self, text: &str, step: Step) {
        if let Some(hash) = self.guard() {
            let shown = self
                .commit()
                .map(|(_, c)| Self::shown(c))
                .unwrap_or_default();
            self.ask_confirm(
                format!("{text}  {shown}"),
                Action::History(Edit::Rebase(hash, step)),
            )
        }
    }
    fn move_commit(&mut self, newer: bool) {
        if !self.lists[ListKind::Commits].filter.is_empty() {
            self.log = "The filter hides commits. Clear it first (Escape)".into();
            return;
        }
        let Some((index, _)) = self.commit() else {
            return;
        };
        let count = self.lists[ListKind::Commits].rows.len();
        if newer && index == 0 {
            self.log = "That is the newest commit".into();
            return;
        }
        if !newer && index + 1 >= count {
            self.log = "That is the oldest commit that is shown".into();
            return;
        }
        if let Some(hash) = self.guard() {
            let step = if newer { Step::Newer } else { Step::Older };
            // The moved commit gets a new hash; follow it by position.
            let list = &mut self.lists[ListKind::Commits];
            list.cursor = if newer { index - 1 } else { index + 1 };
            self.apply(Action::History(Edit::Rebase(hash, step)))
        }
    }
    fn toggle_mark(&mut self, hash: String) {
        if let Some(i) = self.history.marked.iter().position(|h| *h == hash) {
            self.history.marked.remove(i);
        } else {
            self.history.marked.push(hash)
        }
        let n = self.history.marked.len();
        self.log = format!(
            "{n} commit{} marked. V picks them onto the current branch",
            if n == 1 { "" } else { "s" }
        );
    }
    fn paste(&mut self) {
        if !self.lists[ListKind::Commits].filter.is_empty() {
            self.log = "The filter hides commits. Clear it first (Escape)".into();
            return;
        }
        if self.history.marked.is_empty() {
            self.log = "No commit is marked. Mark commits with C".into();
            return;
        }
        let Some(state) = &self.state else { return };
        let info = &state.history;
        // Commits from elsewhere in marking order, then the listed ones
        // oldest first.
        let mut order: Vec<String> = self
            .history
            .marked
            .iter()
            .filter(|h| info.find(h).is_none())
            .cloned()
            .collect();
        order.extend(
            info.commits
                .iter()
                .rev()
                .filter(|c| self.history.marked.contains(&c.hash))
                .map(|c| c.hash.clone()),
        );
        self.history.marked.clear();
        self.apply(Action::History(Edit::CherryPick(order)))
    }
    pub(super) fn ask_undo(&mut self) {
        let Some(what) = self.state.as_ref().and_then(|s| s.history.reflog.clone()) else {
            self.log = "Nothing to undo: the reflog is empty".into();
            return;
        };
        let how = match undo_plan(&what) {
            Undo::Checkout(_) => "back to the branch it left",
            Undo::Soft => "the changes stay staged",
            Undo::Keep => "git reset --keep",
        };
        let shown = clean_limited(&what, 1024);
        self.ask_confirm(
            format!("Undo the last move of the branch ({how})?  {shown}"),
            Action::History(Edit::Undo(what)),
        )
    }
    /// A choice that needs one more question before it runs. True if asked.
    pub(super) fn follow_up(&mut self, action: &Action) -> bool {
        if let Action::History(Edit::Reset(hash, Reset::Hard)) = action {
            let shown = self
                .state
                .as_ref()
                .and_then(|s| s.history.commits.get(s.history.find(hash)?))
                .map(Self::shown)
                .unwrap_or_default();
            self.ask_confirm(
                format!("HARD reset. Uncommitted changes are lost. Reset to:  {shown}"),
                action.clone(),
            );
            return true;
        }
        false
    }
    /// Finish the loads this module started. True if anything changed.
    pub(super) fn poll_history(&mut self) -> bool {
        let done = match &self.history.loading {
            Some(Loading::Files(_, t)) => t.poll().map(Ok),
            Some(Loading::Message(_, t)) => t.poll().map(Err),
            None => None,
        };
        let Some(result) = done else { return false };
        let Some(loading) = self.history.loading.take() else {
            return false;
        };
        match (loading, result) {
            (Loading::Files(hash, _), Ok(Ok(rows))) => {
                if rows.is_empty() {
                    self.log = "That commit has no files to list".into()
                } else if self.list() == ListKind::Commits {
                    let list = List {
                        rows: (0..rows.len()).collect(),
                        ..Default::default()
                    };
                    self.history.drill = Some(Drill { hash, rows, list });
                    self.drill_select()
                }
            }
            (Loading::Message(hash, _), Err(Ok(message))) => {
                let (summary, description) = match message.split_once('\n') {
                    Some((s, d)) => (s.to_owned(), d.trim_start_matches(['\n', '\r']).to_owned()),
                    None => (message, String::new()),
                };
                let mut prompt = Prompt::new(Question::Message(
                    "Reword   /   Tab description    Ctrl+Enter save".into(),
                    Box::new(move |m| Action::History(Edit::Rebase(hash.clone(), Step::Reword(m)))),
                ));
                super::append_prompt_field(&mut prompt.text, &summary);
                super::append_prompt_field(&mut prompt.description, &description);
                self.prompt = Some(prompt)
            }
            (_, Ok(Err(e)) | Err(Err(e))) => self.log = e.to_string(),
            _ => (),
        }
        true
    }
    fn drill_select(&mut self) {
        let (hash, path) = {
            let Some(d) = &self.history.drill else { return };
            let Some(Item::File(f)) = d
                .list
                .rows
                .get(d.list.cursor)
                .and_then(|&i| d.rows.get(i))
                .map(|row| &row.item)
            else {
                return;
            };
            (d.hash.clone(), f.path.clone())
        };
        self.preview = Default::default();
        self.lines.clear();
        self.refresh_diff_cache();
        self.scroll = 0;
        self.loading = self.state.as_ref().map(|s| s.commit_file_diff(hash, path));
    }
    fn drill_key(&mut self, key: &str, mods: u8) -> Key {
        let Some(d) = self.history.drill.as_mut() else {
            return Key::Unhandled;
        };
        let last = d.list.rows.len().saturating_sub(1);
        let cursor = &mut d.list.cursor;
        match key {
            _ if mods & !SHIFT != 0 => return Key::Unhandled,
            "Escape" => {
                self.history.drill = None;
                self.select();
                return Key::Done;
            }
            "J" | "Down" => *cursor = (*cursor + 1).min(last),
            "K" | "Up" => *cursor = cursor.saturating_sub(1),
            "Home" | "<" => *cursor = 0,
            "End" | ">" => *cursor = last,
            "Return" => return Key::Done,
            "Space" | " " | "N" | "R" | "D" | "S" | "F" | "E" | "G" | "T" | "C" | "V" | "Z"
            | "ForwardSlash" => {
                self.log = "Leave the files of the commit first (Escape)".into();
                return Key::Done;
            }
            _ => return Key::Unhandled,
        }
        self.drill_select();
        Key::Done
    }

    pub(super) fn commits_key(&mut self, key: &str, mods: u8, item: Option<Item>) -> Key {
        if self.history.drill.is_some() {
            return self.drill_key(key, mods);
        }
        if mods == CONTROL && matches!(key, "K" | "J") {
            self.move_commit(key == "K");
            return Key::Done;
        }
        let Some(shift) = shift_only(mods) else {
            return Key::Unhandled;
        };
        let Some(Item::Commit(c)) = item else {
            return Key::Unhandled;
        };
        let shown = self
            .commit()
            .map(|(_, c)| Self::shown(c))
            .unwrap_or_default();
        match key {
            "Space" | " " => self.ask_confirm(
                format!("Check out the commit? The head is detached.  {shown}"),
                Action::History(Edit::Checkout(c)),
            ),
            "N" if !shift => self.ask(Question::Branch(c.into())),
            "R" if !shift => {
                if let Some(hash) = self.guard()
                    && let Some(state) = &self.state
                {
                    let task = state.commit_message(hash.clone());
                    self.history.loading = Some(Loading::Message(hash, task))
                }
            }
            "D" if !shift => self.ask_edit(
                "Drop the commit? Its changes are lost from the branch.",
                Step::Drop,
            ),
            "S" if !shift => self.ask_edit("Squash into the commit before it?", Step::Squash),
            "F" if !shift => self.ask_edit(
                "Fix up into the commit before it (its message stays)?",
                Step::Fixup,
            ),
            "F" => {
                let staged = self.state.as_ref().is_some_and(|s| {
                    s.lists[ListKind::Files]
                        .iter()
                        .any(|r| matches!(&r.item, Item::File(f) if f.staged()))
                });
                if staged {
                    self.apply(Action::History(Edit::FixupStaged(c)))
                } else {
                    self.log = "Nothing is staged. Stage the changes first, then press F".into()
                }
            }
            "E" if !shift => {
                if let Some(hash) = self.guard() {
                    self.apply(Action::History(Edit::Rebase(hash, Step::Edit)))
                }
            }
            "G" if !shift => self.choose(
                format!("Reset the current branch to:  {shown}"),
                [
                    ("s", "soft", Reset::Soft),
                    ("m", "mixed", Reset::Mixed),
                    ("h", "hard", Reset::Hard),
                ]
                .into_iter()
                .map(|(key, label, mode)| Choice {
                    key,
                    label,
                    action: Action::History(Edit::Reset(c.clone(), mode)),
                })
                .collect(),
            ),
            "T" if !shift => self.ask_confirm(
                format!("Revert the commit (a new commit that undoes it)?  {shown}"),
                Action::History(Edit::Revert(c)),
            ),
            "C" if shift => self.toggle_mark(c),
            "V" if shift => self.paste(),
            "Return" => {
                if let Some(state) = &self.state {
                    let task = state.commit_files(c.clone());
                    self.history.loading = Some(Loading::Files(c, task))
                }
            }
            _ => return Key::Unhandled,
        }
        Key::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_drill_and_selection_state_are_graceful() {
        let mut panel = Panel::default();
        assert!(matches!(panel.drill_key("J", 0), Key::Unhandled));
        panel.drill_select();
        assert!(panel.guard().is_none());
    }
}
