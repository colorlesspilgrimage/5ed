//! Git panel prompts, questions and the bounded text helpers shared by the
//! panel's list key handlers.
use fiveed_git::Action;
use std::ffi::OsString;

/// Byte cap on each prompt field (summary/description/filter/path).
pub(crate) const MAX_PROMPT_FIELD: usize = 8192;

/// Append `text` to a prompt field, dropping anything past `MAX_PROMPT_FIELD`
/// bytes and never splitting a UTF-8 character.
pub(crate) fn append_prompt_field(field: &mut String, text: &str) {
    if text.is_empty() || field.len() >= MAX_PROMPT_FIELD {
        return;
    }
    let room = MAX_PROMPT_FIELD - field.len();
    if text.len() <= room {
        field.push_str(text);
        return;
    }
    let mut end = room;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    field.push_str(&text[..end]);
}

/// One answer of a `Question::Choice`: the key to press, its label and the
/// action it runs.
pub(crate) struct Choice {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) action: Action,
}

pub(crate) enum Question {
    Filter,
    Commit,
    Stash,
    Branch(OsString),
    Rename(OsString),
    Confirm(String, Action),
    /// Pick one action by its key; Escape cancels.
    Choice(String, Vec<Choice>),
    /// One line of text, turned into an action on Return.
    Text(String, Box<dyn Fn(String) -> Action>),
    /// A summary and description (Tab switches), like a commit message.
    Message(String, Box<dyn Fn(String) -> Action>),
    /// The commands of the list (x): pressing an item's key runs the key.
    Menu(Vec<(&'static str, &'static str)>),
}

pub(crate) struct Prompt {
    pub(super) kind: Question,
    pub(super) text: String,
    pub(super) description: String,
    pub(super) multiline: bool,
}

impl Prompt {
    pub(super) fn new(kind: Question) -> Self {
        Self {
            kind,
            text: String::new(),
            description: String::new(),
            multiline: false,
        }
    }
    /// The title line the panel draws above the prompt.
    pub(super) fn title(&self) -> &str {
        match &self.kind {
            Question::Commit => "Commit   /   Tab description    Ctrl+Enter commit",
            Question::Branch(_) => "New branch",
            Question::Rename(_) => "Rename branch",
            Question::Filter => "Filter",
            Question::Stash => "Stash message",
            Question::Confirm(msg, _)
            | Question::Choice(msg, _)
            | Question::Text(msg, _)
            | Question::Message(msg, _) => msg.as_str(),
            Question::Menu(_) => "Commands   /   press a key    Esc close",
        }
    }
    pub(super) fn message(&self) -> String {
        if self.description.is_empty() {
            self.text.clone()
        } else {
            format!("{}\n\n{}", self.text, self.description)
        }
    }
    pub(super) fn submit(&self) -> Option<Action> {
        Some(match &self.kind {
            Question::Filter => return None,
            Question::Commit => Action::Commit(self.message()),
            Question::Message(_, f) => f(self.message()),
            Question::Text(_, f) => f(self.text.clone()),
            Question::Choice(..) | Question::Menu(_) => return None,
            Question::Stash => Action::Stash(self.text.clone()),
            Question::Branch(base) => Action::CreateBranch(self.text.clone(), base.clone()),
            Question::Rename(old) => Action::Rename(old.clone(), self.text.clone()),
            Question::Confirm(_, a) => a.clone(),
        })
    }
}
