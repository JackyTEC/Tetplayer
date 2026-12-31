//! The Android side of Tetplayer: what `desktop.rs` and eframe do elsewhere.
//!
//! One thread owns the [`App`] for as long as the process lives. While the
//! page is on screen it draws with OpenGL ES on the surface Android provides;
//! otherwise it only runs [`App::logic`], which is how the music goes on with
//! the screen off. The Java shell in `android/` sends everything it hears
//! about to this thread (see `jni.rs`).

pub mod audio;
mod gl;
mod jni;
mod keys;
pub mod media;
pub mod platform;
mod setup;
pub use setup::{bin_dir, python};

use crossbeam_channel::{Receiver, Sender};
use egui::{pos2, vec2, Event, Rect, ViewportCommand, ViewportId};
use ndk::native_window::NativeWindow;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::app::App;
use crate::mobile::{self, Insets};

enum Msg {
    /// Something is ready to be picked up.
    Wake,
    /// egui wants another frame by then.
    Repaint(Instant),
    /// A surface to draw on, its size, and pixels per point.
    Surface(NativeWindow, [u32; 2], f32),
    /// The surface is about to go; answer when done with it.
    SurfaceGone(Sender<()>),
    Visible(bool),
    /// In pixels.
    Insets(Insets),
    /// Positions in pixels; `first` for the finger that acts as the pointer.
    Touch {
        phase: egui::TouchPhase,
        id: u64,
        at: egui::Pos2,
        first: bool,
    },
    Scroll(egui::Pos2, egui::Vec2),
    Event(Event),
    Modifiers(egui::Modifiers),
    Compose(String),
    Commit(String),
    Back,
    Link(String),
    Files(Vec<PathBuf>),
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();

fn send(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(m);
    }
}

/// Runs the app's logic soon, whether or not anything is on screen.
pub fn wake() {
    send(Msg::Wake);
}

fn start() {
    let (tx, rx) = crossbeam_channel::unbounded();
    if TX.set(tx).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("tetplayer".into())
        .stack_size(4 << 20)
        .spawn(move || {
            jni::keep_attached();
            setup::run();
            Runner::new().run(rx);
        })
        .expect("start the app's thread");
}

/// Narrower than this and pages would not fit, whatever the phone's text size.
const MIN_WIDTH: f32 = 320.0;
/// How long to wait before closing the keyboard: tapping one of the text
/// tools takes the focus from the text box for a frame.
const KEYBOARD_LINGERS: Duration = Duration::from_millis(120);

struct Runner {
    ctx: egui::Context,
    app: App,
    gl: Option<gl::Screen>,
    size: [u32; 2],
    scale: f32,
    visible: bool,
    insets: Insets,
    events: Vec<Event>,
    modifiers: egui::Modifiers,
    started: Instant,
    /// When to run next, if nothing happens before.
    due: Option<Instant>,
    typing: Typing,
    light_bars: Option<bool>,
    working_on: String,
}

/// The keyboard, as far as Rust knows.
#[derive(Default)]
struct Typing {
    /// The text box the keyboard was opened for.
    id: Option<egui::Id>,
    /// Set while no text box wants the keyboard any more.
    idle_since: Option<Instant>,
    /// The keyboard still works on part of the text.
    composing: bool,
    tapped: bool,
}

impl Runner {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.set_request_repaint_callback(|info| {
            if let Some(at) = Instant::now().checked_add(info.delay) {
                send(Msg::Repaint(at));
            }
        });
        let media = media::Media::new();
        let app = App::new(ctx.clone(), media, true);
        Self {
            ctx,
            app,
            gl: None,
            size: [0, 0],
            scale: 1.0,
            visible: false,
            insets: Insets::default(),
            events: Vec::new(),
            modifiers: Default::default(),
            started: Instant::now(),
            due: Some(Instant::now()),
            typing: Typing::default(),
            light_bars: None,
            working_on: String::new(),
        }
    }

    fn run(mut self, rx: Receiver<Msg>) {
        loop {
            let first = match self.due {
                Some(at) => rx.recv_deadline(at).ok(),
                None => rx.recv().ok(),
            };
            for m in first.into_iter().chain(rx.try_iter()) {
                self.take(m);
            }
            if self.due.is_none_or(|at| at > Instant::now()) {
                continue;
            }
            self.due = None;
            self.app.logic();
            let drawn = self.on_screen() && self.frame();
            if let Some(d) = self.app.next_run(!drawn, true) {
                self.by(Instant::now() + d);
            }
            self.tell_android();
        }
    }

    fn on_screen(&self) -> bool {
        self.visible && self.gl.as_ref().is_some_and(gl::Screen::has_surface)
    }

    fn by(&mut self, at: Instant) {
        self.due = Some(self.due.map_or(at, |d| d.min(at)));
    }

    fn now(&mut self) {
        self.by(Instant::now());
    }

    /// Pixels to points.
    fn point(&self, p: egui::Pos2) -> egui::Pos2 {
        pos2(p.x / self.scale, p.y / self.scale)
    }

    fn take(&mut self, m: Msg) {
        match m {
            Msg::Wake => self.now(),
            Msg::Repaint(at) => {
                // Without a page there is nothing to paint.
                if self.on_screen() {
                    self.by(at);
                }
            }
            Msg::Surface(window, size, scale) => {
                self.size = size;
                self.scale = scale.min(size[0] as f32 / MIN_WIDTH).max(0.5);
                let ok = match &mut self.gl {
                    Some(gl) => gl.attach(window),
                    None => gl::Screen::new(window).map(|gl| self.gl = Some(gl)),
                };
                if let Err(e) = ok {
                    log::error!("Could not draw on the screen: {e}");
                }
                self.now();
            }
            Msg::SurfaceGone(done) => {
                if let Some(gl) = &mut self.gl {
                    gl.detach();
                }
                let _ = done.send(());
            }
            Msg::Visible(on) => {
                if self.visible && !on {
                    self.app.hidden();
                }
                self.visible = on;
                self.now();
            }
            Msg::Insets(px) => {
                self.insets = px;
                self.now();
            }
            Msg::Touch {
                phase,
                id,
                at,
                first,
            } => {
                self.touch(phase, id, at, first);
                self.now();
            }
            Msg::Scroll(at, delta) => {
                self.events.push(Event::PointerMoved(self.point(at)));
                self.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta,
                    modifiers: self.modifiers,
                });
                self.now();
            }
            Msg::Event(e) => {
                self.events.push(e);
                self.now();
            }
            Msg::Modifiers(m) => self.modifiers = m,
            Msg::Compose(text) => {
                self.compose(text);
                self.now();
            }
            Msg::Commit(text) => {
                self.commit(text);
                self.now();
            }
            Msg::Back => {
                mobile::press_back(&self.ctx);
                self.now();
            }
            Msg::Link(text) => {
                self.app.open_link(&text);
                self.now();
            }
            Msg::Files(paths) => {
                self.app.import(paths);
                self.now();
            }
        }
    }

    fn touch(&mut self, phase: egui::TouchPhase, id: u64, at: egui::Pos2, first: bool) {
        use egui::{PointerButton::Primary, TouchPhase as P};
        let pos = self.point(at);
        self.events.push(Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        });
        if !first {
            return;
        }
        let modifiers = self.modifiers;
        let button = |pressed| Event::PointerButton {
            pos,
            button: Primary,
            pressed,
            modifiers,
        };
        match phase {
            P::Start => {
                self.events.push(Event::PointerMoved(pos));
                self.events.push(button(true));
            }
            P::Move => self.events.push(Event::PointerMoved(pos)),
            P::End => {
                self.events.push(button(false));
                self.events.push(Event::PointerGone);
                self.typing.tapped = true;
            }
            P::Cancel => self.events.push(Event::PointerGone),
        }
    }

    // --- typing ---

    fn compose(&mut self, text: String) {
        use egui::ImeEvent::{Commit, Enabled, Preedit};
        if !self.typing.composing {
            self.events.push(Event::Ime(Enabled));
        }
        self.typing.composing = !text.is_empty();
        self.events.push(Event::Ime(Preedit(text)));
        if !self.typing.composing {
            // Taken back: without this egui ignores the backspace key.
            self.events.push(Event::Ime(Commit(String::new())));
        }
    }

    fn commit(&mut self, text: String) {
        use egui::ImeEvent::{Commit, Preedit};
        if std::mem::take(&mut self.typing.composing) {
            self.events.push(Event::Ime(Preedit(text.clone())));
            self.events.push(Event::Ime(Commit(text)));
        } else if !text.is_empty() {
            self.events.push(Event::Text(text));
        }
    }

    /// Opens and closes the keyboard to follow the text box in use.
    fn follow_typing(&mut self, wanted: bool) {
        let tapped = std::mem::take(&mut self.typing.tapped);
        if wanted {
            self.typing.idle_since = None;
            let id = self.ctx.memory(|m| m.focused());
            // Also after a tap on a box whose keyboard was put away.
            let again = tapped && self.insets.keyboard == 0.0;
            if self.typing.id != id || again {
                self.typing.id = id;
                self.typing.composing = false;
                jni::keyboard(true);
            }
        } else if self.typing.id.is_some() {
            let since = *self.typing.idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= KEYBOARD_LINGERS {
                self.typing = Typing::default();
                jni::keyboard(false);
            } else {
                self.by(since + KEYBOARD_LINGERS);
            }
        }
    }

    // --- drawing ---

    /// One frame. False if it could not be shown.
    fn frame(&mut self) -> bool {
        let scale = self.scale;
        let rect = Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(self.size[0] as f32, self.size[1] as f32) / scale,
        );
        mobile::set_insets(
            &self.ctx,
            Insets {
                top: self.insets.top / scale,
                bottom: self.insets.bottom / scale,
                left: self.insets.left / scale,
                right: self.insets.right / scale,
                keyboard: self.insets.keyboard / scale,
            },
        );
        let Some(gl) = &mut self.gl else {
            return false;
        };
        let mut input = egui::RawInput {
            screen_rect: Some(rect),
            max_texture_side: Some(gl.max_texture_side()),
            time: Some(self.started.elapsed().as_secs_f64()),
            modifiers: self.modifiers,
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        let view = input.viewports.entry(ViewportId::ROOT).or_default();
        view.native_pixels_per_point = Some(scale);
        view.inner_rect = Some(rect);
        view.focused = Some(true);
        view.minimized = Some(false);

        let app = &mut self.app;
        let out = self.ctx.run(input, |ctx| app.draw(ctx));
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let shown = gl.paint(
            self.size,
            out.pixels_per_point,
            &shapes,
            &out.textures_delta,
        );

        for c in out.platform_output.commands {
            match c {
                egui::OutputCommand::CopyText(text) => jni::copy(&text),
                egui::OutputCommand::OpenUrl(u) => platform::open_url(&u.url),
                egui::OutputCommand::CopyImage(_) => {}
            }
        }
        for v in out.viewport_output.into_values() {
            for c in v.commands {
                match c {
                    ViewportCommand::RequestPaste => {
                        let text = jni::paste();
                        if !text.is_empty() {
                            self.events.push(Event::Paste(text));
                            self.now();
                        }
                    }
                    ViewportCommand::Close | ViewportCommand::Minimized(true) => jni::leave(),
                    _ => {}
                }
            }
        }
        self.follow_typing(out.platform_output.ime.is_some());
        shown
    }

    /// What Android shows or decides itself, when it changed.
    fn tell_android(&mut self) {
        let light = self.app.light_page();
        if self.light_bars != Some(light) {
            self.light_bars = Some(light);
            jni::bars(light);
        }
        let now = self.app.working_on().unwrap_or_default();
        if now != self.working_on {
            jni::work(&now);
            self.working_on = now;
        }
    }
}
