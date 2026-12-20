//! The closed set of prompts an editor pane can run. Each `Query` variant owns
//! its own state, key handling, Enter activation and choice provider, so the
//! rest of the editor never has to re-derive what the open prompt means from a
//! command tag plus out-of-band satellite fields.

use super::*;
use fiveed_config::CONTROL;

/// One selectable row of a query. The Down/Up clamp, the lister rows and Enter
/// resolution all read this same list.
#[derive(Default)]
pub(super) struct Choice {
    pub text: String,
    pub status: String,
    pub key: String,
    pub swatches: Vec<u32>,
    pub current: bool,
    pub action: ChoiceAction,
}

/// What selecting a choice does, interpreted by the query variant that made it.
#[derive(Default)]
pub(super) enum ChoiceAction {
    #[default]
    None,
    Command(Command),
    Project,
    Agent(usize),
    Buffer(FileId),
    Snippet(usize),
    Complete(usize),
    Jump(usize),
    Theme,
    OpenEntry(usize),
}

/// A generic command lister or text query bar.
pub(super) struct CommandQuery {
    pub target: FileId,
    pub cmd: Command,
    pub input: String,
    pub selected: usize,
}

impl CommandQuery {
    pub(super) fn new(target: FileId, cmd: Command) -> Self {
        Self {
            target,
            cmd,
            input: String::new(),
            selected: 0,
        }
    }
    /// The single choice provider for every command lister.
    pub(super) fn choices(&self, editor: &Editor) -> Vec<Choice> {
        let Some(kind) = command::lister(self.cmd) else {
            return vec![];
        };
        match kind {
            command::Lister::Command => editor.command_choices(&self.input),
            command::Lister::ProjectCommand => editor.project_choices(&self.input),
            command::Lister::Agent => editor.agent_choices(&self.input),
            command::Lister::Buffers(kind) => editor.buffer_choices(&self.input, kind),
            command::Lister::Choices(kind) => editor.choice_list(kind, &self.input),
            command::Lister::Themes => editor.theme_choices(&self.input),
            command::Lister::Open(_) => vec![],
        }
    }
    pub(super) fn choices_len(&self, editor: &Editor) -> usize {
        match command::lister(self.cmd) {
            Some(command::Lister::Command) => COMMANDS
                .iter()
                .filter(|c| c.name.contains(&self.input))
                .count(),
            Some(command::Lister::ProjectCommand) => editor
                .project_commands()
                .filter(|name| name.contains(&self.input))
                .count(),
            Some(command::Lister::Agent) => editor
                .agents
                .definitions
                .iter()
                .filter(|a| a.name.contains(&self.input))
                .count(),
            Some(command::Lister::Buffers(kind)) => editor.buffer_choices_len(&self.input, kind),
            Some(command::Lister::Choices(kind)) => editor.choice_list_len(kind, &self.input),
            Some(command::Lister::Themes) => editor.theme_choices_len(&self.input),
            Some(command::Lister::Open(_)) | None => 0,
        }
    }
}

pub(super) enum Query {
    /// Generic command lister or text query bar.
    Command(CommandQuery),
    /// Incremental replace; owns the replace state.
    Replace(replace::Replace),
    /// File lister; owns the directory, entries and create-folder question.
    Open(open::Open),
    /// Y/N close confirmation (discard edits or delete a file).
    Confirm {
        target: FileId,
        action: command::CloseConfirm,
    },
    /// Interactive multi-paste; owns the pasted range and count.
    MultiPaste(clipboard::Multi),
    /// Clipboard collection mode.
    CollectClips,
    /// Project shell-command approval; owns the pending command name.
    ProjectApproval { name: String },
}

impl Query {
    /// Whether the query is drawn as a lister rather than a query bar.
    pub(super) fn is_lister(&self) -> bool {
        match self {
            Query::Command(q) => matches!(
                command::lister(q.cmd),
                Some(kind) if !matches!(kind, command::Lister::Open(_))
            ),
            Query::Open(o) => o.is_lister(),
            _ => false,
        }
    }

    /// Identity of the lister this query draws: its command and, for command
    /// listers, the target buffer. Typing, moving the selection and folder
    /// navigation keep it; the framed lister's fold state belongs to it.
    pub(super) fn lister_key(&self) -> Option<(Command, Option<FileId>)> {
        match self {
            Query::Command(q) if self.is_lister() => Some((q.cmd, Some(q.target))),
            Query::Open(o) if o.is_lister() => Some((o.cmd(), None)),
            _ => None,
        }
    }

    /// The text in the field, when the query has one.
    pub(super) fn text(&self) -> &str {
        match self {
            Query::Command(q) => &q.input,
            Query::Replace(r) => &r.input,
            Query::Open(o) => o.text(),
            _ => "",
        }
    }

    /// The selected row of the lister.
    pub(super) fn selected(&self) -> usize {
        match self {
            Query::Command(q) => q.selected,
            Query::Open(o) => o.selected(),
            _ => 0,
        }
    }

    /// The file whose reload must wait while a file-identity query is open.
    pub(super) fn file_identity_target(&self) -> Option<FileId> {
        match self {
            Query::Command(q) if command::file_identity_query(q.cmd) => Some(q.target),
            Query::Confirm {
                target,
                action: command::CloseConfirm::Delete,
            } => Some(*target),
            _ => None,
        }
    }

    /// Whether replay must stop before feeding keys to the open query.
    pub(super) fn requires_manual_input(&self) -> bool {
        match self {
            Query::Command(q) => command::requires_manual_input(q.cmd),
            Query::Confirm { .. } | Query::ProjectApproval { .. } => true,
            Query::Replace(_) | Query::Open(_) | Query::MultiPaste(_) | Query::CollectClips => {
                false
            }
        }
    }

    pub(super) fn is_command_lister(&self) -> bool {
        matches!(self, Query::Command(q) if q.cmd == CommandLister)
    }

    /// The command a Return on the command lister would run, resolved through
    /// the same choice provider the rows use.
    pub(super) fn selected_command(&self, editor: &Editor) -> Option<Command> {
        let _ = editor;
        match self {
            Query::Command(q) if q.cmd == CommandLister => COMMANDS
                .iter()
                .filter(|c| c.name.contains(&q.input))
                .nth(q.selected)
                .map(|e| e.id),
            _ => None,
        }
    }

    /// The single source of rows and of Up/Down counts for a query.
    pub(super) fn choices(&self, editor: &Editor) -> Vec<Choice> {
        match self {
            Query::Command(q) => q.choices(editor),
            Query::Open(o) => o.choices(editor),
            Query::Replace(_)
            | Query::Confirm { .. }
            | Query::MultiPaste(_)
            | Query::CollectClips
            | Query::ProjectApproval { .. } => vec![],
        }
    }

    /// The number of unfiltered items shown as "matches / total" by a lister.
    pub(super) fn total(&self, editor: &Editor) -> Option<usize> {
        match self {
            Query::Command(q) => match command::lister(q.cmd)? {
                command::Lister::Command => Some(COMMANDS.len()),
                command::Lister::ProjectCommand => Some(editor.project_commands().count()),
                command::Lister::Agent => Some(editor.agents.definitions.len()),
                command::Lister::Buffers(_) => Some(editor.files.len()),
                command::Lister::Choices(kind) => Some(editor.choice_total(kind)),
                command::Lister::Themes => Some(editor.themes.entries.len()),
                command::Lister::Open(_) => None,
            },
            Query::Open(o) => Some(o.total()),
            _ => None,
        }
    }

    /// Handle one key. Returns the query left open, if any.
    pub(super) fn key(
        self,
        editor: &mut Editor,
        key: &str,
        mods: u8,
        text: Option<&str>,
    ) -> io::Result<Option<Query>> {
        let plain = mods & !SHIFT == 0;
        match self {
            Query::Command(mut q) => {
                if key == "Return" {
                    return Query::Command(q).activate(editor);
                }
                match key {
                    "V" if mods == CONTROL => {
                        let pasted = String::from_utf8_lossy(editor.clipboard.top());
                        append_query_input(&mut q.input, &pasted);
                        q.selected = 0;
                    }
                    "Escape" => return Ok(None),
                    "Backspace" => {
                        q.input.pop();
                        q.selected = 0;
                    }
                    "Down" => {
                        let count = q.choices_len(editor);
                        q.selected = (q.selected + 1).min(count.saturating_sub(1));
                    }
                    "Up" => q.selected = q.selected.saturating_sub(1),
                    _ => {
                        if let Some(s) = text {
                            append_query_input(&mut q.input, s);
                            q.selected = 0;
                        }
                    }
                }
                Ok(Some(Query::Command(q)))
            }
            Query::Replace(mut r) => match editor.replace_key(&mut r, key, mods, text)? {
                replace::Step::Activate => Query::Replace(r).activate(editor),
                replace::Step::Keep => Ok(Some(Query::Replace(r))),
                replace::Step::Close => Ok(None),
            },
            Query::Open(mut o) => {
                if o.folder_query().is_none() && matches!(key, "Return" | "Tab") {
                    return Query::Open(o).activate(editor);
                }
                if editor.open_key(&mut o, key, mods, text)? {
                    Ok(Some(Query::Open(o)))
                } else {
                    Ok(None)
                }
            }
            Query::Confirm { target, action } => {
                if key == "Y" && plain {
                    Query::Confirm { target, action }.activate(editor)?;
                }
                Ok(None)
            }
            Query::MultiPaste(mut m) => {
                if key == "Return" && plain {
                    return Query::MultiPaste(m).activate(editor);
                }
                if key == "Escape" {
                    editor.multi_paste_abort(&m);
                    return Ok(None);
                }
                if editor.multi_paste_key(&mut m, key, mods) {
                    Ok(Some(Query::MultiPaste(m)))
                } else {
                    Ok(None)
                }
            }
            Query::CollectClips => {
                if editor.collect_clips_key(key) {
                    Ok(Some(Query::CollectClips))
                } else {
                    Ok(None)
                }
            }
            Query::ProjectApproval { name } => {
                if key == "Y" && plain {
                    Query::ProjectApproval { name }.activate(editor)?;
                }
                Ok(None)
            }
        }
    }

    /// Resolve the affirmative key of the query (Enter for fields, Y for
    /// confirmations) against its owned state.
    pub(super) fn activate(self, editor: &mut Editor) -> io::Result<Option<Query>> {
        match self {
            Query::Command(mut q) => {
                let reset = q.cmd != CommandLister;
                let next = match editor.answer(&mut q) {
                    Ok(next) => next,
                    Err(e) => {
                        editor.session.message = e.to_string();
                        None
                    }
                };
                if reset && editor.session.notepad && next.is_none() {
                    editor.snap_mark();
                }
                Ok(next)
            }
            Query::Replace(mut r) => {
                if editor.replace_activate(&mut r)? {
                    Ok(Some(Query::Replace(r)))
                } else {
                    Ok(None)
                }
            }
            Query::Open(mut o) => {
                if editor.open_enter(&mut o)? {
                    Ok(Some(Query::Open(o)))
                } else {
                    Ok(None)
                }
            }
            Query::Confirm { target, action } => {
                editor.confirm_close(target, action)?;
                Ok(None)
            }
            Query::MultiPaste(_) => Ok(None),
            Query::CollectClips => Ok(None),
            Query::ProjectApproval { name } => {
                editor.approve_project(&name)?;
                Ok(None)
            }
        }
    }
}

impl Editor {
    /// Command lister rows: name, description and keycap.
    pub(super) fn command_choices(&self, filter: &str) -> Vec<Choice> {
        COMMANDS
            .iter()
            .filter(|c| c.name.contains(filter))
            .map(|e| Choice {
                text: e.name.into(),
                status: e.description.into(),
                key: self.command_keycap(e.id),
                action: ChoiceAction::Command(e.id),
                ..Choice::default()
            })
            .collect()
    }
    pub(super) fn project_choices(&self, filter: &str) -> Vec<Choice> {
        self.project_commands()
            .filter(|name| name.contains(filter))
            .map(|name| Choice {
                text: name.into(),
                action: ChoiceAction::Project,
                ..Choice::default()
            })
            .collect()
    }
    pub(super) fn agent_choices(&self, filter: &str) -> Vec<Choice> {
        self.agents
            .definitions
            .iter()
            .enumerate()
            .filter(|(_, a)| a.name.contains(filter))
            .map(|(i, a)| Choice {
                text: a.name.clone(),
                action: ChoiceAction::Agent(i),
                ..Choice::default()
            })
            .collect()
    }
}
