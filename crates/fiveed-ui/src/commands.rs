//! Command execution and query answers, grouped by owning subsystem.
use super::*;

impl Editor {
    pub(super) fn ask(&mut self, cmd: Command) {
        let target = self.panes[self.active].file;
        let query = if command::open_mode(cmd).is_some() {
            Query::Open(open::Open::start(cmd, &self.build.directory))
        } else if let Some(action) = command::close_confirm(cmd) {
            Query::Confirm { target, action }
        } else if command::clipboard_prompt(cmd) == Some(command::ClipboardPrompt::Collect) {
            Query::CollectClips
        } else {
            Query::Command(CommandQuery::new(target, cmd))
        };
        self.set_query(Some(query));
    }
    pub(super) fn answer(&mut self, q: &mut CommandQuery) -> io::Result<Option<Query>> {
        let p = self.active;
        let id = self.panes[p].file;
        match q.cmd {
            SnippetLister | WordCompleteDropDown => {
                self.expand(q)?;
                Ok(None)
            }
            ViewJumpListWithLister => {
                self.pick_jump(q)?;
                Ok(None)
            }
            cmd if command::location(cmd).is_some_and(|spec| spec.prompt) => {
                self.collect_locations(cmd, Some(&q.input))?;
                Ok(None)
            }
            ThemeLister => {
                self.choose_theme(q)?;
                Ok(None)
            }
            AgentOpen => {
                let choice = q
                    .choices(self)
                    .into_iter()
                    .nth(q.selected)
                    .ok_or_else(|| io::Error::other("No matching agent"))?;
                let idx = match choice.action {
                    ChoiceAction::Agent(idx) => idx,
                    _ => return Err(io::Error::other("No matching agent")),
                };
                self.open_agent(idx)?;
                Ok(None)
            }
            ExecuteAnyCli => {
                if let Some(out) = self.build.shell_out.take() {
                    if !q.input.is_empty() {
                        let spec =
                            fiveed_project::Build::shell(&self.build.directory, &q.input, &out);
                        self.start(spec.clone())?;
                        self.build.previous_shell = Some(spec);
                    }
                    Ok(None)
                } else {
                    self.build.shell_out = Some(if q.input.is_empty() {
                        "*dump*".into()
                    } else {
                        q.input.clone()
                    });
                    Ok(Some(Query::Command(CommandQuery::new(
                        self.panes[self.active].file,
                        ExecuteAnyCli,
                    ))))
                }
            }
            ProjectCommandLister => {
                let choice = q
                    .choices(self)
                    .into_iter()
                    .nth(q.selected)
                    .ok_or_else(|| io::Error::other("No matching command"))?;
                self.project_command(choice.text)?;
                Ok(None)
            }
            Exit5ed => {
                self.quit = q.input.eq_ignore_ascii_case("yes");
                Ok(None)
            }
            MultiPasteInteractiveQuick => Ok(self.answer_multi_paste_count(&q.input)),
            CommandLister => {
                if let Some(cmd) = q
                    .choices(self)
                    .into_iter()
                    .nth(q.selected)
                    .and_then(|choice| match choice.action {
                        ChoiceAction::Command(cmd) => Some(cmd),
                        _ => None,
                    })
                {
                    self.run(cmd)?;
                } else {
                    self.session.message = "No matching command".into();
                }
                Ok(None)
            }
            SetFaceSize | SetFaceSizeThisBuffer => {
                let size = q
                    .input
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (6..=128).contains(n))
                    .ok_or_else(|| io::Error::other("Enter a font size from 6 to 128"))?;
                self.resize_face(q.target, size, q.cmd == SetFaceSizeThisBuffer);
                Ok(None)
            }
            SaveToQuery if self.files[q.target].readonly => {
                Err(io::Error::other("Read-only buffer"))
            }
            RenameFileQuery | SaveToQuery => {
                self.save_as(q.target, &q.input, q.cmd == RenameFileQuery)?;
                Ok(None)
            }
            MakeDirectoryQuery => {
                if !q.input.is_empty() {
                    std::fs::create_dir(self.build.directory.join(&q.input))?;
                }
                Ok(None)
            }
            InteractiveSwitchBuffer | InteractiveKillBuffer => {
                let choice = q
                    .choices(self)
                    .into_iter()
                    .nth(q.selected)
                    .ok_or_else(|| io::Error::other("No matching buffer"))?;
                let id = match choice.action {
                    ChoiceAction::Buffer(id) => id,
                    _ => return Err(io::Error::other("No matching buffer")),
                };
                if q.cmd == InteractiveKillBuffer {
                    self.kill(id, false)?;
                } else {
                    self.show(p, id);
                }
                Ok(None)
            }
            GotoLine => {
                if q.input.len() > MAX_QUERY_INPUT {
                    return Err(io::Error::other("Line number is too long"));
                }
                let n = q.input.parse::<usize>().map_err(io::Error::other)?;
                let f = &mut self.files[id];
                f.views[p].cursor = f.doc.buffer.start(n.saturating_sub(1));
                Ok(None)
            }
            Search | ReverseSearch => {
                if q.input.len() > MAX_QUERY_INPUT {
                    return Err(io::Error::other(format!(
                        "Search text is too long (max {MAX_QUERY_INPUT} bytes)"
                    )));
                }
                let f = &mut self.files[id];
                let b = &f.doc.buffer;
                let reverse = q.cmd == ReverseSearch;
                let found = b
                    .find(q.input.as_bytes(), f.views[p].cursor, reverse)
                    .or_else(|| {
                        b.find(
                            q.input.as_bytes(),
                            if reverse { b.len() } else { 0 },
                            reverse,
                        )
                    });
                if let Some(i) = found {
                    f.views[p].cursor = i;
                } else {
                    self.session.message = "No match".into();
                }
                Ok(None)
            }
            _ => Err(io::Error::other(
                "That command does not accept a prompt answer",
            )),
        }
    }
    pub fn run(&mut self, cmd: Command) -> io::Result<()> {
        let result = self.execute(cmd);
        if self.session.notepad && self.query.is_none() && !command::notepad_keeps_mark(cmd) {
            self.snap_mark()
        }
        result
    }
    pub(super) fn snap_mark(&mut self) {
        self.files[self.panes[self.active].file].views[self.active].mark = None
    }
    fn execute(&mut self, cmd: Command) -> io::Result<()> {
        match cmd {
            _ if command::theme_action(cmd).is_some() => return self.theme_action(cmd),
            KeyboardMacroStartRecording | KeyboardMacroFinishRecording | KeyboardMacroReplay => {
                self.macro_command(cmd);
                return Ok(());
            }
            SetModeToNotepadLike
            | SetModeToOriginal
            | ToggleFullscreen
            | AllowMouse
            | SuppressMouse
            | ToggleMouse
            | ToggleLineNumbers
            | ToggleShowWhitespace
            | ToggleHighlightLineAtCursor
            | ToggleHighlightEnclosingScopes
            | ToggleParenMatchingHelper
            | ToggleVirtualWhitespace
            | ToggleFpsMeter => {
                self.state_command(cmd);
                return Ok(());
            }
            GitOpen => {
                self.open_git();
                return Ok(());
            }
            AgentOpen1 => return self.open_agent(0),
            AgentOpen2 => return self.open_agent(1),
            AgentOpen3 => return self.open_agent(2),
            AgentOpen4 => return self.open_agent(3),
            AgentOpen => {
                self.ask(cmd);
                return Ok(());
            }
            AgentClose | AgentScrollPageUp | AgentScrollPageDown | AgentFollowToggle
            | AgentCopyScreen | AgentPaste => return self.agent_command(cmd),
            KillBuffer if self.agent_focused() => return self.agent_command(cmd),
            _ if self.agent_focused() && !command::agent_focus_allowed(cmd) => {
                return Err(io::Error::other("Switch to an editor pane first"));
            }
            _ if command::clipboard_role(cmd).is_some() => return self.clipboard_command(cmd),
            Exit5ed => {
                self.close();
                return Ok(());
            }
            _ => (),
        }
        let p = self.active;
        self.panes[p].scrolled = false;
        if self.navigation_command(cmd)? {
            return Ok(());
        }
        if self.layout_command(cmd)? {
            return Ok(());
        }
        if self.files_command(cmd)? {
            return Ok(());
        }
        if self.build_command(cmd)? {
            return Ok(());
        }
        if self.code_select_command(cmd) {
            return Ok(());
        }
        if self.motion_command(cmd) {
            return Ok(());
        }
        if self.files[self.panes[self.active].file].readonly {
            self.session.message = "Read-only buffer".into();
            return Ok(());
        }
        if self.editing_command(cmd)? {
            return Ok(());
        }
        if self.code_command(cmd)? {
            return Ok(());
        }
        self.session.message = format!("{cmd:?} is not available in the Rust build yet");
        Ok(())
    }
}
