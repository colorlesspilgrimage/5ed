//! Native Wayland window and EGL surface. The UI stays on the event thread.
#![deny(clippy::undocumented_unsafe_blocks)]
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, GlProfile, PossiblyCurrentContext, Version},
    display::GetGlDisplay,
    prelude::*,
    surface::{Surface, WindowSurface},
};
use glutin_winit::{DisplayBuilder, GlWindow};
use std::{cell::RefCell, error::Error, ffi::CString};
mod selection;
pub use selection::LIMIT as SELECTION_LIMIT;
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
    // Publishes 5ed's own selection from a worker thread.
    clipboard: smithay_clipboard::Clipboard,
    // Reads other clients' selections with a time limit on this thread.
    reader: Option<RefCell<selection::Reader>>,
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
        // GL symbol names never contain NUL; if one did, treat it as missing.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                CString::new(name)
                    .ok()
                    .map_or(std::ptr::null(), |name| egl.get_proc_address(&name))
            })
        };
        let RawDisplayHandle::Wayland(handle) = window.display_handle()?.as_raw() else {
            return Err("A Wayland display is required".into());
        };
        // SAFETY: winit owns this wl_display. The clipboard is private, is the
        // first field dropped, and its Drop joins the worker thread. The window
        // keeps a clone of winit's Connection in its state, so the wl_display
        // stays connected until the window drops, even after run_app returns
        // and the event loop itself is gone.
        let clipboard = unsafe { smithay_clipboard::Clipboard::new(handle.display.as_ptr()) };
        // SAFETY: as above. The reader's queue only borrows the connection,
        // and the reader is dropped before the window.
        let conn = sctk::reexports::client::Connection::from_backend(unsafe {
            wayland_backend::client::Backend::from_foreign_display(handle.display.as_ptr().cast())
        });
        let reader = match selection::Reader::new(conn) {
            Ok(r) => Some(RefCell::new(r)),
            Err(e) => {
                eprintln!("Clipboard reads unavailable: {e}");
                None
            }
        };
        Ok((
            Self {
                clipboard,
                reader,
                context,
                surface,
                window,
            },
            gl,
        ))
    }
    /// Read the desktop selection. Gives up after a second without data,
    /// five seconds overall or 64 MiB. `Ok(None)` means it holds no text.
    pub fn selection(&self) -> std::io::Result<Option<String>> {
        self.reader
            .as_ref()
            .ok_or_else(|| std::io::Error::other("no Wayland data device"))?
            .borrow_mut()
            .read()
    }
    /// Count of selection changes announced to this window so far.
    pub fn selection_changes(&self) -> std::io::Result<u64> {
        self.reader
            .as_ref()
            .ok_or_else(|| std::io::Error::other("no Wayland data device"))?
            .borrow_mut()
            .changes()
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
