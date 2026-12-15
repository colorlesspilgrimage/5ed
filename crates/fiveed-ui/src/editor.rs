//! The editor state and its construction: buffers, panes and the root struct.
use super::*;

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
    pub(super) next_job: usize,
    pub(super) indexing: bool,
    pub(super) jumps: Vec<(FileId, usize)>,
    pub(super) jump_list: Option<FileId>,
    pub user_directory: Option<std::path::PathBuf>,
    pub(super) extensions: String,
    pub(super) layout: layout::Layout,
    pub(super) panes: Vec<Pane>,
    pub(super) active: usize,
    pub(super) query: Option<Query>,
    pub(super) bindings: Bindings,
    pub(super) theme: Config,
    pub(super) themes: themes::Themes,
    pub(super) message: String,
    pub quit: bool,
    pub(super) numbers: bool,
    pub(super) highlight_line: bool,
    pub(super) highlight_scopes: bool,
    pub(super) highlight_parens: bool,
    pub(super) notepad: bool,
    pub(super) mouse_enabled: bool,
    pub(super) drag_anchor: Option<(usize, usize)>,
    pub(super) divider_drag: Option<layout::Divider>,
    pub(super) scroll_drag: Option<i32>,
    pub(super) fps: Option<draw::Meter>,
    pub(super) cursors: cursor::Cursors,
    pub font_size: u32,
    pub toggle_fullscreen: bool,
    pub(super) hints: bool,
    pub(super) rows: usize,
    pub(super) cols: usize,
    pub(super) tab: usize,
    pub(super) clipboard: clipboard::Clipboard,
    pub(super) reload: bool,
    pub(super) wrap_code: bool,
    pub(super) wrap_output: bool,
    pub(super) virtual_whitespace: bool,
    pub(super) regular_indent: usize,
    pub(super) indent_on_save: bool,
}

impl Editor {
    pub fn new(cfg: &Config, bindings: Bindings, theme: Config, log: &str) -> Self {
        let mut messages_doc = Document::scratch();
        messages_doc.buffer = Buffer::new(log.as_bytes().to_vec());
        let mut files = Files::new();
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
            next_job: 0,
            indexing: false,
            jumps: vec![],
            jump_list: None,
            user_directory: None,
            extensions: cfg
                .string("treat_as_code")
                .unwrap_or(".cpp.c.h.hpp.cc")
                .into(),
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
            bindings,
            theme,
            themes: Default::default(),
            message: String::new(),
            quit: false,
            notepad: cfg.string("mode") == Some("notepad-like"),
            mouse_enabled: true,
            drag_anchor: None,
            divider_drag: None,
            scroll_drag: None,
            fps: None,
            cursors: Default::default(),
            font_size: cfg.number("default_font_size").unwrap_or(13).clamp(6, 128),
            toggle_fullscreen: false,
            highlight_line: false,
            highlight_scopes: cfg.flag("use_scope_highlight", true),
            highlight_parens: cfg.flag("use_paren_helper", true),
            numbers: cfg.flag("show_line_number_margins", true),
            hints: cfg.flag("show_key_hints", true),
            rows: 20,
            cols: 40,
            tab: cfg.number("default_tab_width").unwrap_or(4).clamp(1, 64) as usize,
            clipboard: Default::default(),
            reload: cfg.flag("reload_changed_files", true),
            wrap_code: cfg.flag("enable_code_wrapping", false),
            wrap_output: cfg.flag("enable_output_wrapping", false),
            virtual_whitespace: cfg.flag("enable_virtual_whitespace", false),
            regular_indent: cfg
                .number("virtual_whitespace_regular_indent")
                .unwrap_or(4)
                .clamp(0, 64) as usize,
            indent_on_save: cfg.flag("automatically_indent_text_on_save", false),
        }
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
            let doc = Document::open(&path)?;
            let mut file = File::new(doc, "", false);
            file.refresh_name(&self.extensions);
            self.files.push(file)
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
            log.append_output(format!("{msg}\n").as_bytes())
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
                self.notepad = cmd == SetModeToNotepadLike;
                for file in self.files.iter_mut() {
                    for v in &mut file.views {
                        v.mark = None
                    }
                }
            }
            ToggleFullscreen => self.toggle_fullscreen = !self.toggle_fullscreen,
            AllowMouse | SuppressMouse | ToggleMouse => {
                self.mouse_enabled =
                    cmd == AllowMouse || (cmd == ToggleMouse && !self.mouse_enabled);
            }
            ToggleLineNumbers => self.numbers = !self.numbers,
            ToggleShowWhitespace => {
                let id = self.panes[self.active].file;
                self.files[id].whitespace = !self.files[id].whitespace
            }
            ToggleHighlightLineAtCursor => self.highlight_line = !self.highlight_line,
            ToggleHighlightEnclosingScopes => self.highlight_scopes = !self.highlight_scopes,
            ToggleParenMatchingHelper => self.highlight_parens = !self.highlight_parens,
            ToggleVirtualWhitespace => {
                self.virtual_whitespace = !self.virtual_whitespace;
                self.refresh_indents();
                self.message = if self.virtual_whitespace {
                    "Virtual whitespace on"
                } else {
                    "Virtual whitespace off"
                }
                .into();
            }
            ToggleFpsMeter => self.fps = self.fps.is_none().then(draw::Meter::new),
            _ => return false,
        }
        true
    }
}
