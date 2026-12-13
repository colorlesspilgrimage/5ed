#![forbid(unsafe_code)]
mod bench;
use bench::Bench;
use fiveed_config::{ALT, Bindings, CONTROL, Paths, SHIFT, SUPER};
use fiveed_platform::Display;
use fiveed_render::Renderer;
use fiveed_ui::Editor;
use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, Ime, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    platform::{
        modifier_supplement::KeyEventExtModifierSupplement, wayland::EventLoopBuilderExtWayland,
    },
    window::{Fullscreen, Window, WindowAttributes, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
struct Frame {
    renderer: Renderer,
    display: Display,
}
struct App {
    bench: Option<Bench>,
    frame: Option<Frame>,
    attrs: WindowAttributes,
    code: (PathBuf, u32),
    ui: (PathBuf, u32),
    editor: Editor,
    mods: ModifiersState,
    mouse: (i32, i32),
    poll_at: Instant,
    index_at: Instant,
    animate_at: Instant,
    last_input: Instant,
    focused: bool,
    // Selection announcements already seen while collecting clipboard text.
    collected_changes: Option<u64>,
    error: Option<String>,
}

fn chord(key: &Key) -> String {
    match key {
        Key::Character(s) => match s.as_str() {
            "," => "Comma".into(),
            "." => "Period".into(),
            ";" => "Semicolon".into(),
            "\\" => "BackwardSlash".into(),
            "/" => "ForwardSlash".into(),
            "[" => "LeftBracket".into(),
            "]" => "RightBracket".into(),
            "-" => "Minus".into(),
            "=" => "Equal".into(),
            "'" => "Quote".into(),
            _ => s.to_ascii_uppercase(),
        },
        Key::Named(NamedKey::Enter) => "Return".into(),
        Key::Named(k) => format!("{k:?}").trim_start_matches("Arrow").into(),
        _ => String::new(),
    }
}
impl App {
    fn create(&self, events: &ActiveEventLoop) -> Result<Frame> {
        let (display, gl) = Display::open(events, self.attrs.clone())?;
        display.window().set_ime_allowed(true);
        let renderer = Renderer::new(gl, (&self.code.0, self.code.1), (&self.ui.0, self.ui.1))?;
        Ok(Frame { renderer, display })
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.frame.is_none() {
            match self.create(events) {
                Ok(f) => {
                    f.display.window().request_redraw();
                    self.frame = Some(f)
                }
                Err(e) => {
                    self.error = Some(e.to_string());
                    events.exit()
                }
            }
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let start = self.bench.as_ref().map(|_| Instant::now());
        let now = Instant::now();
        let changed = if now >= self.poll_at {
            self.poll_at = now + Duration::from_millis(250);
            self.index_at = now + Duration::from_millis(8);
            self.editor.poll()
        } else if self.editor.indexing() && now >= self.index_at {
            self.index_at = now + Duration::from_millis(8);
            self.editor.poll_index()
        } else {
            false
        };
        if (changed | self.editor.poll_build() | self.editor.poll_agents() | self.editor.poll_git())
            && let Some(f) = &self.frame
        {
            f.display.window().request_redraw()
        }
        let mut deadline =
            if self.editor.building() || self.editor.running_agent() || self.editor.git_busy() {
                self.poll_at.min(Instant::now() + Duration::from_millis(16))
            } else {
                self.poll_at
            };
        if self.editor.indexing() {
            deadline = deadline.min(self.index_at);
        }
        if self.focused
            && let Some(period) = self.editor.animation_period(self.last_input.elapsed())
            && let Some(f) = &self.frame
        {
            let now = Instant::now();
            if now >= self.animate_at {
                f.display.window().request_redraw();
                self.animate_at = now + period
            }
            deadline = deadline.min(self.animate_at)
        }
        events.set_control_flow(ControlFlow::WaitUntil(deadline));
        if let (Some(log), Some(start)) = (&mut self.bench, start) {
            log.step(start);
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let start = self.bench.as_ref().map(|_| Instant::now());
        if matches!(event, WindowEvent::RedrawRequested) {
            let Some(f) = &mut self.frame else { return };
            let size = f.display.window().inner_size();
            if size.width == 0 || size.height == 0 {
                return;
            }
            self.editor
                .draw(&mut f.renderer, size.width as i32, size.height as i32);
            if let (Some(log), Some(start)) = (&mut self.bench, start) {
                log.step(start);
            }
            let render = self.bench.as_ref().map(|_| Instant::now());
            f.renderer.finish();
            if let Err(e) = f.display.present() {
                self.error = Some(e.to_string());
                events.exit()
            } else if let (Some(log), Some(render)) = (&mut self.bench, render) {
                log.presented(render);
            }
        } else {
            self.handle_event(events, event);
            if let (Some(log), Some(start)) = (&mut self.bench, start) {
                log.step(start);
            }
        }
    }
}
impl App {
    fn handle_event(&mut self, events: &ActiveEventLoop, event: WindowEvent) {
        let Some(f) = &mut self.frame else { return };
        let window = f.display.window();
        if matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::Ime(_)
                | WindowEvent::Focused(true)
        ) {
            self.last_input = Instant::now()
        }
        match event {
            WindowEvent::Focused(true) => {
                self.focused = true;
                // Wayland announces the selection to the focused client, so
                // collection mode records what other programs copied meanwhile.
                if let Some(seen) = self.collected_changes
                    && self.editor.collecting_clipboard()
                    && let Ok(now) = f.display.selection_changes()
                    && now != seen
                {
                    self.collected_changes = Some(now);
                    match f.display.selection() {
                        Ok(Some(s)) => self.editor.accept_selection(s),
                        Ok(None) => (),
                        Err(e) => self.editor.clipboard_error(&e),
                    }
                }
            }
            WindowEvent::CloseRequested => self.editor.close(),
            WindowEvent::Resized(_) => f.display.resize(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                use winit::window::CursorIcon;
                window.set_cursor(
                    match self.editor.divider_direction(self.mouse.0, self.mouse.1) {
                        Some(true) => CursorIcon::ColResize,
                        Some(false) => CursorIcon::RowResize,
                        None => CursorIcon::Default,
                    },
                );
                if self.editor.agent_motion(self.mouse.0, self.mouse.1) {
                    window.request_redraw();
                    return;
                }
                if self.editor.drag(
                    self.mouse.0,
                    self.mouse.1,
                    f.renderer.cell,
                    f.renderer.height,
                ) {
                    window.request_redraw()
                }
                return;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y * 3.,
                    winit::event::MouseScrollDelta::PixelDelta(p) => {
                        p.y as f32 / f.renderer.height as f32
                    }
                };
                if self.mods.control_key() && lines != 0. {
                    self.editor.wheel_zoom(if lines > 0. { 1 } else { -1 })
                } else {
                    self.editor
                        .wheel(self.mouse.0, self.mouse.1, lines.round() as isize);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.editor.click(
                self.mouse.0,
                self.mouse.1,
                f.renderer.cell,
                f.renderer.height,
            ),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if !self
                    .editor
                    .agent_button(self.mouse.0, self.mouse.1, 0, false)
                {
                    self.editor.end_drag()
                }
            }
            WindowEvent::MouseInput {
                state,
                button: button @ (MouseButton::Middle | MouseButton::Right),
                ..
            } => {
                let number = if button == MouseButton::Middle { 1 } else { 2 };
                self.editor.agent_button(
                    self.mouse.0,
                    self.mouse.1,
                    number,
                    state == ElementState::Pressed,
                );
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                self.editor.set_modifiers(
                    (u8::from(self.mods.shift_key()) * SHIFT)
                        | (u8::from(self.mods.alt_key()) * ALT)
                        | (u8::from(self.mods.control_key()) * CONTROL),
                );
                return;
            }
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.editor.end_drag();
                self.mods = ModifiersState::empty();
                return;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() => {
                let mut mods = 0;
                for (active, mask) in [
                    (self.mods.control_key(), CONTROL),
                    (self.mods.alt_key(), ALT),
                    (self.mods.shift_key(), SHIFT),
                    (self.mods.super_key(), SUPER),
                ] {
                    if active {
                        mods |= mask
                    }
                }
                // Shift changes the symbol on punctuation keys. Shortcuts use
                // the unshifted key while text insertion keeps the typed symbol.
                let key = if mods & (CONTROL | ALT | SUPER) != 0 {
                    chord(&event.key_without_modifiers())
                } else {
                    chord(&event.logical_key)
                };
                if matches!(key.as_str(), "Shift" | "Control" | "Alt" | "Super") {
                    return;
                }
                let text = event
                    .text
                    .as_deref()
                    .filter(|s| !s.chars().any(char::is_control));
                if self.editor.needs_selection(&key, mods) {
                    match f.display.selection() {
                        Ok(Some(s)) => self.editor.accept_selection(s),
                        Ok(None) => (),
                        Err(e) => {
                            eprintln!("Clipboard unavailable: {e}");
                            self.editor.clipboard_error(&e);
                            window.request_redraw();
                            return;
                        }
                    }
                }
                self.editor.input(&key, mods, text);
                if self.editor.collecting_clipboard() {
                    // Start from the selection that existed before collection.
                    self.collected_changes = self
                        .collected_changes
                        .or_else(|| f.display.selection_changes().ok());
                } else {
                    self.collected_changes = None;
                }
                if let Some(s) = self.editor.take_selection() {
                    f.display.publish(s)
                }
            }
            WindowEvent::Ime(Ime::Commit(s)) => self.editor.input("", 0, Some(&s)),
            _ => return,
        }
        if std::mem::take(&mut self.editor.toggle_fullscreen) {
            window.set_fullscreen(
                window
                    .fullscreen()
                    .is_none()
                    .then_some(Fullscreen::Borderless(None)),
            )
        }
        if self.editor.quit {
            events.exit()
        } else {
            window.request_redraw()
        }
    }
}

fn run() -> Result<()> {
    let bench = Bench::from_env();
    let mut files = Vec::new();
    let mut args = env::args_os().skip(1);
    let mut attrs = Window::default_attributes().with_inner_size(PhysicalSize::new(1100, 720));
    let mut user = None;
    let mut size = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--version") => {
                println!("5ed {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("-U") => {
                user = Some(PathBuf::from(
                    args.next().ok_or("missing configuration directory")?,
                ))
            }
            Some("-w") => {
                let w = args
                    .next()
                    .ok_or("missing width")?
                    .to_string_lossy()
                    .parse::<u32>()?;
                let h = args
                    .next()
                    .ok_or("missing height")?
                    .to_string_lossy()
                    .parse::<u32>()?;
                attrs = attrs.with_inner_size(PhysicalSize::new(w.max(1), h.max(1)));
            }
            Some("-W") => attrs = attrs.with_maximized(true),
            Some("-F") => attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None))),
            Some("-f") => {
                size = Some(
                    args.next()
                        .ok_or("missing size")?
                        .to_string_lossy()
                        .parse::<u32>()?,
                )
            }
            Some("-L" | "-h") => (),
            Some("-d" | "-D") => {
                args.next();
            }
            Some("-p") => {
                args.next();
                args.next();
            }
            Some(s) if s.starts_with('-') => break,
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let mut shipped = env::current_exe()?
        .parent()
        .ok_or("missing binary directory")?
        .to_owned();
    if !shipped.join("config.5ed").is_file() {
        shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ship_files")
    }
    let paths = Paths::discover(user.clone(), shipped);
    let cfg = paths.load("config.5ed")?;
    let (bindings, errors) = Bindings::load(&paths.load("bindings.5ed")?);
    let font = |key: &str, default: &str| -> Result<PathBuf> {
        let name = cfg.string(key).filter(|n| !n.is_empty()).unwrap_or(default);
        paths
            .find(Path::new("fonts").join(name))
            .or_else(|| paths.find(Path::new("fonts").join(default)))
            .ok_or_else(|| format!("missing font {name}").into())
    };
    let code = (
        font("default_font_name", "MartianMono-Condensed.ttf")?,
        size.or(cfg.number("default_font_size")).unwrap_or(13),
    );
    let ui = (
        font("ui_font_name", "BarlowCondensed-SemiBold.ttf")?,
        size.or(cfg.number("ui_font_size")).unwrap_or(15),
    );
    let mut log = format!("Welcome to 5ed {}\n\n", env!("CARGO_PKG_VERSION"));
    if cfg
        .string("mode")
        .is_some_and(|m| !matches!(m, "notepad-like" | "5ed"))
    {
        log.push_str("Unknown mode.\n")
    }
    for e in errors {
        log.push_str(&format!("{e}\n"))
    }
    for (name, _, value) in &cfg.assignments {
        // Agent definitions may contain private arguments and environment values.
        if name != "agents" {
            log.push_str(&format!("  {name}: {value:?}\n"))
        }
    }
    let mut editor = Editor::new(&cfg, bindings, Default::default(), &log);
    editor.font_size = code.1.clamp(6, 128);
    editor.user_directory = Paths::user_directory(user);
    editor.load_themes(&paths);
    for (i, path) in files.iter().enumerate() {
        editor.open(path, (i < 2).then_some(i))?;
    }
    if cfg.flag("automatically_load_project", false)
        && let Err(e) = editor.load_project(&env::current_dir()?)
    {
        eprintln!("{e}")
    }
    let events = EventLoop::builder().with_wayland().build()?;
    let mut app = App {
        bench,
        frame: None,
        attrs,
        code,
        ui,
        editor,
        mods: ModifiersState::empty(),
        mouse: (0, 0),
        poll_at: Instant::now(),
        index_at: Instant::now(),
        animate_at: Instant::now(),
        last_input: Instant::now(),
        focused: true,
        collected_changes: None,
        error: None,
    };
    events.run_app(&mut app)?;
    if let Some(log) = app.bench {
        log.save()?;
    }
    if let Some(e) = app.error {
        return Err(e.into());
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Fatal Error: {e}");
        std::process::exit(1)
    }
}
