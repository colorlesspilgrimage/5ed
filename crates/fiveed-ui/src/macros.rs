use super::*;

#[derive(Default)]
pub(super) struct Recording {
    events: Vec<(String, u8, Option<String>)>,
    recording: bool,
    playing: bool,
}

impl Prompt {
    fn requires_manual_input(&self) -> bool {
        matches!(
            self.cmd,
            ProjectFkeyCommand | Exit5ed | KillBuffer | DeleteFileQuery | RenameFileQuery
        )
    }
}

impl Editor {
    pub(super) fn macro_command(&mut self, cmd: Command) {
        if self.recording.playing {
            return;
        }
        match cmd {
            KeyboardMacroStartRecording if !self.recording.recording => {
                self.recording.events.clear();
                self.recording.recording = true;
                self.message = "Recording macro".into();
            }
            KeyboardMacroFinishRecording if self.recording.recording => {
                self.recording.recording = false;
                self.message = format!("Recorded {} events", self.recording.events.len());
            }
            KeyboardMacroReplay if !self.recording.recording => {
                self.recording.playing = true;
                let events = std::mem::take(&mut self.recording.events);
                for (key, mods, text) in &events {
                    // Never feed replayed input to an external program or a
                    // consent prompt that appeared during replay.
                    if self.quit
                        || self.agent_focused()
                        || self.git.is_some()
                        || self
                            .prompt
                            .as_ref()
                            .is_some_and(Prompt::requires_manual_input)
                    {
                        break;
                    }
                    self.dispatch(key, *mods, text.as_deref());
                }
                self.recording.events = events;
                self.recording.playing = false;
            }
            _ => (),
        }
    }

    pub(super) fn key_command(&self, key: &str, mods: u8) -> Option<Command> {
        let map = if self.agent_focused() {
            "keys_agent"
        } else if self.file().code {
            "keys_code"
        } else {
            "keys_file"
        };
        self.bindings.resolve(map, key, mods)
    }

    pub fn input(&mut self, key: &str, mods: u8, text: Option<&str>) {
        if self.recording.recording
            && !self.agent_focused()
            && self.git.is_none()
            && !self
                .prompt
                .as_ref()
                .is_some_and(Prompt::requires_manual_input)
            && (self.prompt.is_some()
                || !matches!(
                    self.key_command(key, mods),
                    Some(
                        KeyboardMacroStartRecording
                            | KeyboardMacroFinishRecording
                            | KeyboardMacroReplay
                    )
                ))
        {
            self.recording
                .events
                .push((key.into(), mods, text.map(str::to_owned)));
        }
        self.dispatch(key, mods, text)
    }
}
