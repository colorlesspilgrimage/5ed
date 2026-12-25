#![forbid(unsafe_code)]
mod bench;
mod decorations;
use bench::Bench;
use decorations::{Action, Decorations, Hit};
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
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, Ime, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    platform::{
        modifier_supplement::KeyEventExtModifierSupplement, wayland::EventLoopBuilderExtWayland,
    },
    window::{Fullscreen, Window, WindowAttributes, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
// Fields drop in order: the renderer deletes its GL objects while the
// display's context, surface and window are still alive. Keep this order.
struct Frame {
    renderer: Renderer,
    display: Display,
}
struct App {
    bench: Option<Bench>,
    frame: Option<Frame>,
    attrs: WindowAttributes,
    /// The editor area's logical size the window opens with.
    size: (u32, u32),
    decorations: Decorations,
    title_font: Option<PathBuf>,
    code: (PathBuf, u32),
    ui: (PathBuf, u32),
    editor: Editor,
    mods: ModifiersState,
    /// Pointer position in the editor area, in logical pixels.
    mouse: (i32, i32),
    poll_at: Instant,
    index_at: Instant,
    animate_at: Instant,
    /// Earliest time the next coalesced streaming redraw may be requested.
    frame_at: Instant,
    /// A redraw was deferred by the streaming throttle.
    redraw_pending: bool,
    last_input: Instant,
    focused: bool,
    /// Keyboard focus as the compositor reported it, for the title bar. Unlike `focused`
    /// it starts false, as the C++ backend's activated state does.
    activated: bool,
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
    fn create(&mut self, events: &ActiveEventLoop) -> Result<Frame> {
        let choice = env::var("FIVEED_DECORATIONS").ok();
        self.decorations.active = decorations::wanted(choice.as_deref(), || {
            fiveed_platform::server_decorations(events)
        });
        let [l, t, r, b] = self.decorations.insets(Default::default());
        let attrs = self
            .attrs
            .clone()
            .with_decorations(!self.decorations.active)
            .with_inner_size(LogicalSize::new(
                self.size.0 as i32 + l + r,
                self.size.1 as i32 + t + b,
            ));
        let (display, gl) = Display::open(events, attrs)?;
        display.window().set_ime_allowed(true);
        let mut renderer = Renderer::new(gl, (&self.code.0, self.code.1), (&self.ui.0, self.ui.1))?;
        renderer.set_scale(display.window().scale_factor() as f32)?;
        if self.decorations.active
            && let Some(path) = &self.title_font
        {
            match renderer.add_face(path, decorations::TITLE_SIZE) {
                Ok(face) => self.decorations.face = Some(face),
                Err(e) => eprintln!("Title font unavailable: {e}"),
            }
        }
        Ok(Frame { renderer, display })
    }
    fn chrome_state(&self, window: &Window) -> decorations::State {
        window_state(window, self.activated)
    }
}
fn window_state(window: &Window, focused: bool) -> decorations::State {
    decorations::State {
        maximized: window.is_maximized(),
        fullscreen: window.fullscreen().is_some(),
        focused,
    }
}
/// Modifier bits as the editor expects them.
fn modifiers(m: ModifiersState) -> u8 {
    (u8::from(m.shift_key()) * SHIFT)
        | (u8::from(m.alt_key()) * ALT)
        | (u8::from(m.control_key()) * CONTROL)
        | (u8::from(m.super_key()) * SUPER)
}

/// The window's size in logical pixels, covering every physical pixel.
fn logical_size(window: &Window, scale: f32) -> (i32, i32) {
    let size = window.inner_size();
    let up = |v: u32| (v as f32 / scale).ceil().min(16384.) as i32;
    (up(size.width), up(size.height))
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
            let changed = self.editor.poll();
            self.index_at = Instant::now() + self.editor.index_wake();
            changed
        } else if self.editor.indexing() && now >= self.index_at {
            let changed = self.editor.poll_index();
            self.index_at = Instant::now() + self.editor.index_wake();
            changed
        } else {
            false
        };
        let dirty =
            changed | self.editor.poll_build() | self.editor.poll_agents() | self.editor.poll_git();
        let flowed = self.editor.agent_flowed();
        let streaming = flowed && self.editor.running_agent();
        let now = Instant::now();
        if dirty {
            self.redraw_pending = true;
        }
        // While terminal output streams, the parser keeps draining the pty and
        // redraws are coalesced to a bounded rate instead of one per poll.
        if self.redraw_pending
            && (!streaming || now >= self.frame_at)
            && let Some(f) = &self.frame
        {
            f.display.window().request_redraw();
            self.redraw_pending = false;
            self.frame_at = now + Duration::from_millis(33);
        }
        let mut deadline = if self.editor.building() || self.editor.git_busy() {
            self.poll_at.min(now + Duration::from_millis(16))
        } else if self.editor.running_agent() {
            if flowed {
                // Output is arriving: keep draining now instead of waiting for
                // the next frame tick. The event loop dispatches pending input
                // between polls.
                now
            } else {
                self.poll_at.min(now + Duration::from_millis(16))
            }
        } else {
            self.poll_at
        };
        if self.redraw_pending {
            deadline = deadline.min(self.frame_at);
        }
        if self.editor.indexing() {
            deadline = deadline.min(self.index_at);
        }
        // A theme shader animates only while focused and not idle. A moving cursor runs to its
        // end (at most a second, as in 5ed), so neither keeps an idle 5ed drawing.
        let shader = (self.focused)
            .then(|| self.editor.animation_period(self.last_input.elapsed()))
            .flatten();
        let cursor = (self.editor.cursor_animating()).then_some(Duration::from_millis(8));
        if let Some(period) = shader.into_iter().chain(cursor).min()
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
            let Some(f) = &self.frame else { return };
            let size = f.display.window().inner_size();
            if size.width == 0 || size.height == 0 {
                return;
            }
            let state = self.chrome_state(f.display.window());
            let title = self.decorations.active.then(|| f.display.window().title());
            let Some(f) = &mut self.frame else { return };
            let (w, h) = logical_size(f.display.window(), f.renderer.scale());
            let area = self.decorations.content(w, h, state);
            f.renderer.set_target(size.width as i32, size.height as i32);
            f.renderer.set_origin(area.x, area.y);
            self.editor.draw(&mut f.renderer, area.w, area.h);
            if let (Some(log), Some(start)) = (&mut self.bench, start) {
                log.step(start);
            }
            let render = self.bench.as_ref().map(|_| Instant::now());
            f.renderer.finish();
            if let Some(title) = title {
                f.renderer.overlay(w, h);
                let style = self.editor.window_chrome();
                self.decorations
                    .draw(&mut f.renderer, (w, h), state, style, &title);
                f.renderer.flush();
            }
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
        let scale = f.renderer.scale();
        let state = window_state(window, self.activated);
        let (w, h) = logical_size(window, scale);
        match event {
            WindowEvent::Focused(true) => {
                (self.focused, self.activated) = (true, true);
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
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Err(e) = f.renderer.set_scale(scale_factor as f32) {
                    eprintln!("Cannot scale the fonts: {e}")
                }
                f.display.resize()
            }
            WindowEvent::CursorLeft { .. } => {
                if self.decorations.leave() {
                    window.request_redraw()
                }
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (
                    (position.x as f32 / scale) as i32,
                    (position.y as f32 / scale) as i32,
                );
                let area = self.decorations.content(w, h, state);
                self.mouse = (x - area.x, y - area.y);
                let hit = self.decorations.hit(x, y, w, h, state);
                if self.decorations.hover(hit) {
                    window.request_redraw()
                }
                use winit::window::CursorIcon;
                window.set_cursor(if hit != Hit::None {
                    hit.cursor()
                } else {
                    match self.editor.divider_direction(self.mouse.0, self.mouse.1) {
                        Some(true) => CursorIcon::ColResize,
                        Some(false) => CursorIcon::RowResize,
                        None => CursorIcon::Default,
                    }
                });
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
                        p.y as f32 / scale / f.renderer.height as f32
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
                button,
                ..
            } if self.decorations.hovered() => {
                if button == MouseButton::Right && self.decorations.hit_title() {
                    let (x, y) = (self.mouse.0 as f64, self.mouse.1 as f64);
                    let area = self.decorations.content(w, h, state);
                    let at = PhysicalPosition::new(
                        (x + area.x as f64) * scale as f64,
                        (y + area.y as f64) * scale as f64,
                    );
                    window.show_window_menu(at)
                } else if button == MouseButton::Left {
                    let action = self.decorations.press(Instant::now());
                    self.decoration_action(events, action);
                }
                return;
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } if self.decorations.pressing() => {
                let action = self.decorations.release();
                self.decoration_action(events, action);
                return;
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
                f.renderer.ui_height(),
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
                self.editor.set_modifiers(modifiers(self.mods));
                return;
            }
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.activated = false;
                self.editor.end_drag();
                self.mods = ModifiersState::empty();
                if self.decorations.active {
                    window.request_redraw()
                }
                return;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() => {
                let mods = modifiers(self.mods);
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
            WindowEvent::Ime(Ime::Commit(s)) => {
                let text = ime_text(&s);
                if !text.is_empty() {
                    self.editor.input("", 0, Some(&text))
                }
            }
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

impl App {
    fn decoration_action(&mut self, events: &ActiveEventLoop, action: Option<Action>) {
        let Some(f) = &self.frame else { return };
        let window = f.display.window();
        let result = match action {
            Some(Action::Move) => window.drag_window(),
            Some(Action::Resize(d)) => window.drag_resize_window(d),
            Some(Action::ToggleMaximized) => {
                window.set_maximized(!window.is_maximized());
                Ok(())
            }
            Some(Action::Minimize) => {
                window.set_minimized(true);
                Ok(())
            }
            Some(Action::Close) => {
                self.editor.close();
                if self.editor.quit {
                    events.exit()
                }
                Ok(())
            }
            None => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("Window request failed: {e}")
        }
        window.request_redraw()
    }
}

const DEFAULT_WINDOW_SIZE: (u32, u32) = (1100, 720);
const USAGE: &str = "usage: 5ed [--version] [-U dir] [-w width height] [-W] [-F] [-f size] [-L] [-h] [-d path] [-D path] [-p x y] [--] [files...]";

#[derive(Debug, Default, PartialEq, Eq)]
struct CliArgs {
    user: Option<PathBuf>,
    window_size: (u32, u32),
    size: Option<u32>,
    maximized: bool,
    fullscreen: bool,
    files: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Version,
    Run(CliArgs),
}

fn parse_number(value: &std::ffi::OsStr, what: &str) -> std::result::Result<u32, String> {
    value
        .to_string_lossy()
        .parse::<u32>()
        .map_err(|_| format!("invalid {what}"))
}

fn parse_args(
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> std::result::Result<CliAction, String> {
    let mut args = args.into_iter();
    let mut cli = CliArgs {
        window_size: DEFAULT_WINDOW_SIZE,
        ..CliArgs::default()
    };
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--version") => return Ok(CliAction::Version),
            Some("-U") => {
                cli.user = Some(PathBuf::from(
                    args.next().ok_or("missing configuration directory")?,
                ))
            }
            Some("-w") => {
                let w = parse_number(&args.next().ok_or("missing width")?, "width")?;
                let h = parse_number(&args.next().ok_or("missing height")?, "height")?;
                cli.window_size = (w.clamp(1, 16384), h.clamp(1, 16384));
            }
            Some("-W") => cli.maximized = true,
            Some("-F") => cli.fullscreen = true,
            Some("-f") => {
                let size = parse_number(&args.next().ok_or("missing size")?, "size")?;
                cli.size = Some(size.clamp(6, 128));
            }
            Some("-L" | "-h") => (),
            Some("-d" | "-D") => {
                args.next().ok_or("missing path")?;
            }
            Some("-p") => {
                args.next().ok_or("missing x position")?;
                args.next().ok_or("missing y position")?;
            }
            Some("--") => {
                cli.files.extend(args.map(PathBuf::from));
                break;
            }
            Some(s) if s.starts_with('-') => {
                return Err(format!("unknown option {s}\n{USAGE}"));
            }
            _ => cli.files.push(PathBuf::from(arg)),
        }
    }
    Ok(CliAction::Run(cli))
}

fn run() -> Result<()> {
    let bench = Bench::from_env();
    let CliArgs {
        user,
        window_size,
        size,
        maximized,
        fullscreen,
        files,
    } = match parse_args(env::args_os().skip(1))? {
        CliAction::Version => {
            println!("5ed {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        CliAction::Run(cli) => cli,
    };
    let mut attrs = Window::default_attributes();
    if maximized {
        attrs = attrs.with_maximized(true);
    }
    if fullscreen {
        attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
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
        font("ui_font_name", "Inter-SemiBold.ttf")?,
        size.or(cfg.number("ui_font_size")).unwrap_or(12),
    );
    let title_font = paths.find(Path::new("fonts").join("liberation-mono.ttf"));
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
    for (name, _, value) in cfg.iter() {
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
        size: window_size,
        decorations: Decorations::default(),
        title_font,
        code,
        ui,
        editor,
        mods: ModifiersState::empty(),
        mouse: (0, 0),
        poll_at: Instant::now(),
        index_at: Instant::now(),
        animate_at: Instant::now(),
        frame_at: Instant::now(),
        redraw_pending: false,
        last_input: Instant::now(),
        focused: true,
        activated: false,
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
/// Text from an input method is committed straight into the buffer; drop
/// control bytes so a misbehaving input method cannot insert them as text.
fn ime_text(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).collect()
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Fatal Error: {e}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ime_text_drops_control_characters() {
        assert_eq!(ime_text("plain"), "plain");
        assert_eq!(ime_text("a\x1b[31m\nb\u{9b}"), "a[31mb");
        assert_eq!(ime_text("\x1b\x07"), "");
    }

    fn parse(items: &[&str]) -> std::result::Result<CliAction, String> {
        parse_args(items.iter().map(std::ffi::OsString::from))
    }

    #[test]
    fn cli_parses_version_files_and_options() {
        assert_eq!(parse(&["--version"]), Ok(CliAction::Version));
        let CliAction::Run(cli) = parse(&["-U", "/tmp/cfg", "-W", "-F", "a.c", "b.c"]).unwrap()
        else {
            panic!("expected run");
        };
        assert_eq!(cli.user, Some(PathBuf::from("/tmp/cfg")));
        assert!(cli.maximized && cli.fullscreen);
        assert_eq!(cli.files, [PathBuf::from("a.c"), PathBuf::from("b.c")]);
        assert_eq!(cli.window_size, DEFAULT_WINDOW_SIZE);
        let CliAction::Run(cli) = parse(&["-d", "/ignored", "-p", "10", "20", "--", "-x"]).unwrap()
        else {
            panic!("expected run");
        };
        assert_eq!(cli.files, [PathBuf::from("-x")]);
    }

    #[test]
    fn cli_rejects_missing_values_and_unknown_flags() {
        for args in [
            vec!["-U"],
            vec!["-w"],
            vec!["-w", "100"],
            vec!["-w", "nope", "100"],
            vec!["-f"],
            vec!["-f", "nope"],
            vec!["-d"],
            vec!["-D"],
            vec!["-p", "10"],
            vec!["--bogus"],
            vec!["-Z"],
        ] {
            let err = parse(&args).unwrap_err();
            assert!(!err.is_empty(), "{args:?}");
        }
        assert!(parse(&["--bogus"]).unwrap_err().contains("unknown option"));
        assert!(parse(&["-w"]).unwrap_err().contains("missing"));
        assert!(parse(&["-p", "1"]).unwrap_err().contains("missing"));
    }

    #[test]
    fn cli_clamps_window_and_font_bounds() {
        let CliAction::Run(cli) = parse(&["-w", "0", "999999", "-f", "0"]).unwrap() else {
            panic!("expected run");
        };
        assert_eq!(cli.window_size, (1, 16384));
        assert_eq!(cli.size, Some(6));
        let CliAction::Run(cli) = parse(&["-w", "200", "100", "-f", "999"]).unwrap() else {
            panic!("expected run");
        };
        assert_eq!(cli.window_size, (200, 100));
        assert_eq!(cli.size, Some(128));
    }
}
