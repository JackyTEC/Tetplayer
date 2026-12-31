//! OpenGL ES through EGL. The context outlives the surface, so the fonts and
//! covers already on the graphics chip are still there when the app comes
//! back to the screen.

use khronos_egl as egl;
use ndk::native_window::NativeWindow;
use std::sync::Arc;

#[link(name = "EGL")]
extern "C" {}

type Egl = egl::Instance<egl::Static>;

pub struct Screen {
    egl: Egl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    /// The window has to live as long as its surface.
    surface: Option<(egl::Surface, NativeWindow)>,
    painter: egui_glow::Painter,
}

impl Screen {
    pub fn new(window: NativeWindow) -> Result<Self, String> {
        let egl = Egl::new(egl::Static);
        // SAFETY: the default display always exists.
        let display =
            unsafe { egl.get_display(egl::DEFAULT_DISPLAY) }.ok_or("no graphics display")?;
        egl.initialize(display).map_err(|e| e.to_string())?;
        let config = egl
            .choose_first_config(
                display,
                &[
                    egl::RENDERABLE_TYPE,
                    egl::OPENGL_ES2_BIT,
                    egl::SURFACE_TYPE,
                    egl::WINDOW_BIT,
                    egl::RED_SIZE,
                    8,
                    egl::GREEN_SIZE,
                    8,
                    egl::BLUE_SIZE,
                    8,
                    egl::NONE,
                ],
            )
            .map_err(|e| e.to_string())?
            .ok_or("no suitable graphics mode")?;
        egl.bind_api(egl::OPENGL_ES_API)
            .map_err(|e| e.to_string())?;
        // Every phone with Android 8 has version 3; some emulators only 2.
        let context = [3, 2]
            .iter()
            .find_map(|v| {
                let attributes = [egl::CONTEXT_CLIENT_VERSION, *v, egl::NONE];
                egl.create_context(display, config, None, &attributes).ok()
            })
            .ok_or("OpenGL ES is not available")?;
        let surface = make_surface(&egl, display, config, &window)?;
        egl.make_current(display, Some(surface), Some(surface), Some(context))
            .map_err(|e| e.to_string())?;
        // SAFETY: the context was made current just above.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |p| p as *const _)
            })
        };
        let painter =
            egui_glow::Painter::new(Arc::new(gl), "", None, false).map_err(|e| e.to_string())?;
        Ok(Self {
            egl,
            display,
            config,
            context,
            surface: Some((surface, window)),
            painter,
        })
    }

    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    pub fn max_texture_side(&self) -> usize {
        self.painter.max_texture_side()
    }

    /// Draws on this window from now on.
    pub fn attach(&mut self, window: NativeWindow) -> Result<(), String> {
        if self.surface.as_ref().is_some_and(|(_, w)| *w == window) {
            return Ok(()); // Only its size changed.
        }
        self.detach();
        let s = make_surface(&self.egl, self.display, self.config, &window)?;
        self.egl
            .make_current(self.display, Some(s), Some(s), Some(self.context))
            .map_err(|e| e.to_string())?;
        self.surface = Some((s, window));
        Ok(())
    }

    /// Lets go of the window.
    pub fn detach(&mut self) {
        if let Some((s, _window)) = self.surface.take() {
            let _ = self.egl.make_current(self.display, None, None, None);
            let _ = self.egl.destroy_surface(self.display, s);
        }
    }

    /// False if the frame did not reach the screen.
    pub fn paint(
        &mut self,
        size: [u32; 2],
        pixels_per_point: f32,
        shapes: &[egui::ClippedPrimitive],
        textures: &egui::TexturesDelta,
    ) -> bool {
        self.painter.clear(size, [0.0, 0.0, 0.0, 1.0]);
        self.painter
            .paint_and_update_textures(size, pixels_per_point, shapes, textures);
        let Some((s, _)) = &self.surface else {
            return false;
        };
        match self.egl.swap_buffers(self.display, *s) {
            Ok(()) => true,
            Err(egl::Error::ContextLost) => {
                // The graphics chip was reset and everything on it is gone.
                // Rare enough to simply start over.
                log::error!("The graphics context was lost");
                super::platform::restart();
                false
            }
            Err(e) => {
                log::warn!("Could not show a frame: {e}");
                false
            }
        }
    }
}

fn make_surface(
    egl: &Egl,
    display: egl::Display,
    config: egl::Config,
    window: &NativeWindow,
) -> Result<egl::Surface, String> {
    let format = egl
        .get_config_attrib(display, config, egl::NATIVE_VISUAL_ID)
        .map_err(|e| e.to_string())?;
    let _ = window.set_buffers_geometry(0, 0, Some(format.into()));
    // SAFETY: the window is alive; `Screen` keeps it as long as the surface.
    unsafe { egl.create_window_surface(display, config, window.ptr().as_ptr().cast(), None) }
        .map_err(|e| e.to_string())
}
