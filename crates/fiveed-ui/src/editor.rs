//! The editor state and its construction: buffers, panes and the root struct.
use super::*;

/// Display and editing options, resolved from config and toggled by commands.
#[derive(Default)]
pub(super) struct ViewOptions {
    pub(super) numbers: bool,
    pub(super) highlight_line: bool,
    pub(super) highlight_scopes: bool,
    pub(super) highlight_parens: bool,
    pub(super) virtual_whitespace: bool,
    pub(super) regular_indent: usize,
    pub(super) wrap_code: bool,
    pub(super) wrap_output: bool,
    pub(super) indent_on_save: bool,
    pub(super) tab: usize,
    pub(super) hints: bool,
}

/// Pointer and drag gesture state for the current interaction.
#[derive(Default)]
pub(super) struct PointerState {
    pub(super) mouse_enabled: bool,
    pub(super) drag_anchor: Option<(usize, usize)>,
    pub(super) divider_drag: Option<layout::Divider>,
    pub(super) scroll_drag: Option<i32>,
}

/// Loose session/runtime state not owned by a subsystem.
#[derive(Default)]
pub(super) struct SessionState {
    pub(super) notepad: bool,
    pub(super) reload: bool,
    pub(super) next_job: usize,
    pub(super) indexing: bool,
    pub(super) extensions: String,
    pub(super) message: String,
    pub(super) jumps: Vec<(FileId, usize)>,
    pub(super) jump_list: Option<FileId>,
    pub(super) fps: Option<draw::Meter>,
    pub(super) rows: usize,
    pub(super) cols: usize,
    /// A terminal session read bytes during the last `poll_agents` call.
    pub(super) agent_flowed: bool,
    /// Rotating start index for the bounded synchronous reload sweep.
    pub(super) reload_cursor: usize,
}

/// Narrow borrowed view of the state consulted while painting a frame.
/// The draw modules take this instead of `&mut Editor`, so painting can only
/// touch files, panes, view options, session state and the subsystems it draws.
pub(crate) struct ViewContext<'a> {
    pub(super) files: &'a Files,
    pub(super) panes: &'a mut [Pane],
    pub(super) active: usize,
    pub(super) view: &'a ViewOptions,
    pub(super) session: &'a mut SessionState,
    pub(super) replay: &'a Option<follow::Replay>,
    pub(super) font_size: u32,
    pub(super) build: &'a build::Builds,
    pub(super) agents: &'a mut agents::Agents,
    pub(super) git: Option<&'a git::Panel>,
    pub(super) cursors: &'a mut cursor::Cursors,
    pub(super) theme: &'a Config,
    pub(super) start: &'a start::Start,
    pub(super) bindings: &'a Bindings,
    pub(super) theme_name: &'a str,
}

pub struct Editor {
    pub(super) recording: macros::Recording,
    pub(super) completion: Option<completion::Completion>,
    pub(super) git: Option<git::Panel>,
    pub(super) agents: agents::Agents,
    pub(super) replay: Option<follow::Replay>,
    pub(super) build: build::Builds,
    pub(super) files: Files,
    /// Handle of the built-in `*scratch*` buffer.
    pub(super) scratch: FileId,
    /// Handle of the built-in `*messages*` buffer.
    pub(super) messages: FileId,
    pub(super) worker: Worker,
    pub(super) reader: reader::Reader,
    pub(super) reload_scan: Option<worker_bridge::ReloadScan>,
    pub(super) layout: layout::Layout,
    pub(super) panes: Vec<Pane>,
    pub(super) active: usize,
    pub(super) query: Option<Query>,
    /// Last built lister menu, reused across frames until its inputs change.
    pub(super) menu_cache: std::cell::RefCell<Option<menus::MenuCache>>,
    /// Command keycaps by key map and command; bindings are fixed after start.
    pub(super) command_keycaps:
        std::cell::RefCell<std::collections::HashMap<(&'static str, Command), String>>,
    /// Whether the framed deck lister is collapsed to its fold flap. It belongs
    /// to the open lister; `set_query` clears it when that lister changes.
    pub(super) lister_folded: bool,
    pub(super) bindings: Bindings,
    pub(super) theme: Config,
    pub(super) themes: themes::Themes,
    pub(super) start: start::Start,
    pub(super) clipboard: clipboard::Clipboard,
    pub(super) cursors: cursor::Cursors,
    pub(super) wrap_scratch: wrap::Scratch,
    pub(super) view: ViewOptions,
    pub(super) pointer: PointerState,
    pub(super) session: SessionState,
    pub quit: bool,
    pub font_size: u32,
    pub toggle_fullscreen: bool,
    pub user_directory: Option<std::path::PathBuf>,
}

impl Editor {
    pub fn new(cfg: &Config, bindings: Bindings, theme: Config, log: &str) -> Self {
        let mut messages_doc = Document::scratch();
        messages_doc.buffer = Buffer::new(log.as_bytes().to_vec());
        let mut files = Files::default();
        let scratch = files.push(File::new(Document::scratch(), "*scratch*", false));
        let messages = files.push(File::new(messages_doc, "*messages*", true));
        Self {
            build: build::Builds::new(cfg),
            git: None,
            recording: Default::default(),
            completion: None,
            agents: agents::Agents::new(cfg),
            replay: None,
            worker: Worker::spawn(code::indents_of),
            reader: reader::Reader::spawn(),
            reload_scan: None,
            files,
            scratch,
            messages,
            layout: layout::Layout::pair(true),
            panes: vec![
                Pane {
                    hide_bar: !cfg.flag("use_file_bars", true),
                    file: scratch,
                    ..Default::default()
                },
                Pane {
                    hide_bar: !cfg.flag("use_file_bars", true),
                    file: messages,
                    ..Pane::default()
                },
            ],
            active: 0,
            query: None,
            menu_cache: Default::default(),
            command_keycaps: Default::default(),
            lister_folded: false,
            bindings,
            themes: {
                let mut themes = themes::Themes::default();
                themes.palette = Some(crate::palette::Palette::resolve(&theme));
                themes
            },
            theme,
            start: Default::default(),
            clipboard: Default::default(),
            cursors: Default::default(),
            wrap_scratch: Default::default(),
            view: ViewOptions {
                numbers: cfg.flag("show_line_number_margins", true),
                highlight_scopes: cfg.flag("use_scope_highlight", true),
                highlight_parens: cfg.flag("use_paren_helper", true),
                virtual_whitespace: cfg.flag("enable_virtual_whitespace", false),
                regular_indent: cfg
                    .number("virtual_whitespace_regular_indent")
                    .unwrap_or(4)
                    .clamp(0, 64) as usize,
                wrap_code: cfg.flag("enable_code_wrapping", false),
                wrap_output: cfg.flag("enable_output_wrapping", false),
                indent_on_save: cfg.flag("automatically_indent_text_on_save", false),
                tab: cfg.number("default_tab_width").unwrap_or(4).clamp(1, 64) as usize,
                hints: cfg.flag("show_key_hints", true),
                ..Default::default()
            },
            pointer: PointerState {
                mouse_enabled: true,
                ..Default::default()
            },
            session: SessionState {
                notepad: cfg.string("mode") == Some("notepad-like"),
                reload: cfg.flag("reload_changed_files", true),
                extensions: cfg
                    .string("treat_as_code")
                    .unwrap_or(".cpp.c.h.hpp.cc")
                    .into(),
                rows: 20,
                cols: 40,
                ..Default::default()
            },
            quit: false,
            font_size: cfg.number("default_font_size").unwrap_or(13).clamp(6, 128),
            toggle_fullscreen: false,
            user_directory: None,
        }
    }
    /// Open, close or replace the query. The lister fold belongs to one
    /// lister, so it resets whenever that lister closes or another opens;
    /// typing in the same lister keeps it. `replace_query` takes the identity
    /// of the query that was just taken out when the caller already owns it.
    pub(super) fn set_query(&mut self, query: Option<Query>) {
        let before = self.query.as_ref().and_then(Query::lister_key);
        self.replace_query(before, query);
    }
    pub(super) fn replace_query(
        &mut self,
        before: Option<(Command, Option<FileId>)>,
        query: Option<Query>,
    ) {
        if before.is_none() || query.as_ref().and_then(Query::lister_key) != before {
            self.lister_folded = false;
        }
        self.query = query;
    }
    pub fn open(&mut self, path: &Path, pane: Option<usize>) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        let id = if let Some(id) = self
            .files
            .iter()
            .find(|file| file.doc.path() == Some(&path))
            .map(|file| file.id)
        {
            id
        } else {
            let baseline = crate::worker_bridge::file_sig(&path);
            let doc = Document::open(&path)?;
            let mut file = File::new(doc, "", false);
            file.refresh_name(&self.session.extensions);
            let id = self.files.push(file);
            self.track_reload_file_with(id, &path, baseline);
            id
        };
        if let Some(p) = pane {
            self.show(p, id)
        }
        Ok(())
    }
    pub(super) fn show(&mut self, pane: usize, file: FileId) {
        self.agents.hide(pane);
        if self.panes[pane].file == file {
            return;
        }
        self.panes[pane] = Pane {
            hide_bar: self.panes[pane].hide_bar,
            show_scrollbar: self.panes[pane].show_scrollbar,
            previous: Some(self.panes[pane].file),
            file,
            ..Pane::default()
        };
    }
    pub(super) fn file(&self) -> &File {
        &self.files[self.panes[self.active].file]
    }
    pub fn buffer(&self) -> &Buffer {
        &self.file().doc.buffer
    }
    /// Append a line to the `*messages*` buffer, keeping the existing 4 MiB cap.
    pub(super) fn log_to_messages(&mut self, msg: &str) {
        let log = &mut self.files[self.messages].doc.buffer;
        if log.len() < 4 << 20 {
            let clean = clean_multiline(msg);
            log.append_output(format!("{clean}\n").as_bytes())
        }
    }

    pub fn close(&mut self) {
        if let Some(g) = &mut self.git {
            g.focus = false;
        }
        if self.files.iter().any(|f| f.doc.buffer.is_dirty()) {
            self.ask(Exit5ed)
        } else {
            self.quit = true
        }
    }

    pub(super) fn state_command(&mut self, cmd: Command) -> bool {
        match cmd {
            SetModeToNotepadLike | SetModeToOriginal => {
                self.session.notepad = cmd == SetModeToNotepadLike;
                for file in self.files.iter_mut() {
                    for v in &mut file.views {
                        v.mark = None
                    }
                }
            }
            ToggleFullscreen => self.toggle_fullscreen = !self.toggle_fullscreen,
            AllowMouse | SuppressMouse | ToggleMouse => {
                self.pointer.mouse_enabled =
                    cmd == AllowMouse || (cmd == ToggleMouse && !self.pointer.mouse_enabled);
            }
            ToggleLineNumbers => self.view.numbers = !self.view.numbers,
            ToggleShowWhitespace => {
                let id = self.panes[self.active].file;
                self.files[id].whitespace = !self.files[id].whitespace
            }
            ToggleHighlightLineAtCursor => self.view.highlight_line = !self.view.highlight_line,
            ToggleHighlightEnclosingScopes => {
                self.view.highlight_scopes = !self.view.highlight_scopes
            }
            ToggleParenMatchingHelper => self.view.highlight_parens = !self.view.highlight_parens,
            ToggleVirtualWhitespace => {
                self.view.virtual_whitespace = !self.view.virtual_whitespace;
                self.refresh_indents();
                self.session.message = if self.view.virtual_whitespace {
                    "Virtual whitespace on"
                } else {
                    "Virtual whitespace off"
                }
                .into();
            }
            ToggleFpsMeter => self.session.fps = self.session.fps.is_none().then(draw::Meter::new),
            _ => return false,
        }
        true
    }
}
