//! Native Wayland window and EGL surface. The UI stays on the event thread.
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, GlProfile, PossiblyCurrentContext, Version},
    display::GetGlDisplay,
    prelude::*,
    surface::{Surface, WindowSurface},
};
use glutin_winit::{DisplayBuilder, GlWindow};
use std::{error::Error, ffi::CString};
use winit::{
    event_loop::ActiveEventLoop,
    platform::wayland::WindowAttributesExtWayland,
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle},
    window::{Window, WindowAttributes},
};

/// Whether the compositor offers server-side decorations (xdg-decoration), as the C++
/// build asks for them. Without them the application draws its own title bar.
pub fn server_decorations(events: &ActiveEventLoop) -> bool {
    use wayland_client::{
        Connection, Dispatch, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry::WlRegistry,
    };
    struct Globals;
    impl Dispatch<WlRegistry, GlobalListContents> for Globals {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: <WlRegistry as wayland_client::Proxy>::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    let Ok(RawDisplayHandle::Wayland(handle)) = events.display_handle().map(|h| h.as_raw()) else {
        return false;
    };
    // SAFETY: winit owns this live wl_display. The connection only borrows it and
    // is dropped, with its private queue, before this function returns.
    let backend = unsafe {
        wayland_backend::client::Backend::from_foreign_display(handle.display.as_ptr().cast())
    };
    let connection = Connection::from_backend(backend);
    let Ok((globals, _queue)) = registry_queue_init::<Globals>(&connection) else {
        return false;
    };
    globals.contents().with_list(|list| {
        list.iter()
            .any(|g| g.interface == "zxdg_decoration_manager_v1")
    })
}

pub struct Display {
    clipboard: smithay_clipboard::Clipboard,
    // Drop the context and the native surface before dropping the window.
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    window: Window,
}

impl Display {
    pub fn open(
        events: &ActiveEventLoop,
        attrs: WindowAttributes,
    ) -> Result<(Self, glow::Context), Box<dyn Error>> {
        let attrs = attrs
            .with_name("io.github.colorlesspilgrimage.FiveEd", "5ed-rs")
            .with_title("5ed • Rust");
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attrs))
            .build(events, ConfigTemplateBuilder::new(), |configs| {
                configs
                    .min_by_key(|c| c.num_samples())
                    .expect("no EGL configs")
            })?;
        let window = window.ok_or("Wayland window unavailable")?;
        let egl = config.display();
        let attrs = ContextAttributesBuilder::new()
            .with_profile(GlProfile::Core)
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(window.window_handle()?.as_raw()));
        let surface_attrs = window.build_surface_attributes(Default::default())?;
        // SAFETY: both handles belong to this live window, which outlives
        // both EGL objects. No other thread makes this context current.
        let (context, surface) = unsafe {
            (
                egl.create_context(&config, &attrs)?,
                egl.create_window_surface(&config, &surface_attrs)?,
            )
        };
        let context = context.make_current(&surface)?;
        // SAFETY: resolve GL functions from the current context's own display.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(&CString::new(name).unwrap())
            })
        };
        let RawDisplayHandle::Wayland(handle) = window.display_handle()?.as_raw() else {
            return Err("A Wayland display is required".into());
        };
        // SAFETY: winit owns this wl_display. The clipboard is private and
        // joins its worker before the window and its connection are dropped.
        let clipboard = unsafe { smithay_clipboard::Clipboard::new(handle.display.as_ptr()) };
        Ok((
            Self {
                clipboard,
                context,
                surface,
                window,
            },
            gl,
        ))
    }
    pub fn selection(&self) -> std::io::Result<String> {
        self.clipboard.load()
    }
    pub fn publish(&self, text: String) {
        self.clipboard.store(text)
    }
    pub fn window(&self) -> &Window {
        &self.window
    }
    pub fn resize(&self) {
        self.window.resize_surface(&self.surface, &self.context)
    }
    pub fn present(&self) -> Result<(), glutin::error::Error> {
        self.window.pre_present_notify();
        self.surface.swap_buffers(&self.context)
    }
}
