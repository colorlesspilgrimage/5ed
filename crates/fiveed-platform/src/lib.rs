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
use std::{error::Error, ffi::CString};
use winit::{
    event_loop::ActiveEventLoop,
    platform::wayland::WindowAttributesExtWayland,
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle},
    window::{Window, WindowAttributes},
};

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
        // GL symbol names never contain NUL, so the CString cannot fail.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(&CString::new(name).unwrap())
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
