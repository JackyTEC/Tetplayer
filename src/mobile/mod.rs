//! The interface for phones, used on Android. The desktop app shows it too
//! when started with `--phone`, which is the quickest way to work on it.
//!
//! It draws the same state and sends the same [`Cmd`]s as the desktop
//! layout in `ui/`; only the pages are different. One page fills the screen
//! at a time. From the bottom up: the library pages, the player, the queue,
//! forms (edit details, download), the file browser. Menus are sheets that
//! slide over the bottom of the page.

mod browse;
mod download;
mod forms;
mod library;
mod player;
mod settings;
mod sheets;
mod widgets;

use egui::{pos2, vec2, Align2, CornerRadius, Id, Rect, Sense, Ui};
use std::path::Path;
use std::time::Duration;

use crate::app::Core;
use crate::i18n::t;
use crate::ui::icons::{self, Icon};
use crate::ui::{palette, palette_ctx, Cmd, Dialog, UiState, View};
pub use widgets::{insets, set_insets, Insets};

const TABS_H: f32 = 60.0;

/// Pages that exist only here; the rest are the shared [`View`]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Library,
    Playlists,
    Settings(settings::Section),
}

/// What the phone layout remembers between frames.
#[derive(Default)]
pub struct PhoneState {
    /// The full-screen player, and the queue on top of it.
    player: bool,
    queue: bool,
    sheet: Option<sheets::Sheet>,
    browse: Option<browse::Browser>,
    /// The bar with Cut, Copy and Paste above the keyboard, and the text box
    /// it belongs to.
    tools: Vec<(Rect, Tool)>,
    typing: bool,
    events: Vec<egui::Event>,
    keyboard: f32,
    /// Plugin choices when the app started, to offer a restart.
    plugins_then: Option<(Vec<String>, Vec<String>)>,
    /// Finger movement across the cover in the player.
    swipe: egui::Vec2,
}

impl PhoneState {
    /// Opens the file browser. `kind` is the same as for `platform::pick`.
    pub fn browse(&mut self, kind: &'static str, start: Option<&Path>) {
        self.browse = Some(browse::Browser::new(kind, start));
    }
}

/// Everything a page needs.
struct Cx<'a> {
    core: &'a Core,
    st: &'a mut UiState,
    p: &'a mut PhoneState,
    out: &'a mut Vec<Cmd>,
}

impl Cx<'_> {
    /// Shows a library page, closing whatever is on top of it.
    fn go(&mut self, view: View) {
        self.p.player = false;
        self.p.queue = false;
        self.p.sheet = None;
        self.out.push(Cmd::Navigate(view));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    SelectAll,
    Cut,
    Copy,
    Paste,
    Hide,
}

fn back_id() -> Id {
    Id::NULL.with("back-pressed")
}

/// Tells the interface that the phone's back button or gesture was used.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn press_back(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(back_id(), true));
}

pub fn draw(ctx: &egui::Context, core: &Core, st: &mut UiState, out: &mut Vec<Cmd>) {
    let Some(mut p) = st.phone.take() else {
        return;
    };
    let mut cx = Cx {
        core,
        st,
        p: &mut p,
        out,
    };
    frame(ctx, &mut cx);
    st.phone = Some(p);
}

/// Whether the page has the tabs and the small player below it.
fn in_library(cx: &Cx) -> bool {
    !cx.p.player
        && !cx.p.queue
        && cx.p.browse.is_none()
        && !matches!(cx.st.dialog, Some(Dialog::Edit(_) | Dialog::Download(_)))
}

fn frame(ctx: &egui::Context, cx: &mut Cx) {
    let pal = palette_ctx(ctx);
    if cx.p.plugins_then.is_none() {
        let s = &cx.core.settings;
        cx.p.plugins_then = Some((s.disabled_plugins.clone(), s.enabled_plugins.clone()));
    }
    let events = std::mem::take(&mut cx.p.events);
    ctx.input_mut(|i| i.events.extend(events));
    let focused = ctx.memory(|m| m.focused());
    let tool = pressed_tool(ctx, cx);

    let back = ctx.data_mut(|d| d.remove_temp::<bool>(back_id())).is_some()
        || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if back {
        go_back(ctx, cx);
    }
    if cx.st.focus_search && cx.st.view != View::Search {
        cx.go(View::Search);
    }

    let ins = insets(ctx);
    if ins.keyboard > cx.p.keyboard {
        widgets::keep_focus_visible(ctx);
    }
    cx.p.keyboard = ins.keyboard;
    let keyboard = ins.keyboard > 0.0;

    // Side cut-outs, for screens that have them.
    for (id, w, right) in [("inset-l", ins.left, false), ("inset-r", ins.right, true)] {
        if w > 0.0 {
            let panel = if right {
                egui::SidePanel::right(id)
            } else {
                egui::SidePanel::left(id)
            };
            panel
                .exact_width(w)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(pal.background))
                .show(ctx, |_| {});
        }
    }

    let library = in_library(cx);
    let bar = egui::Frame::new().fill(pal.header);
    let under = if keyboard { ins.keyboard } else { ins.bottom };
    if library && !keyboard {
        egui::TopBottomPanel::bottom("tabs")
            .exact_height(TABS_H + under)
            .show_separator_line(false)
            .frame(bar)
            .show(ctx, |ui| tabs(ui, cx));
        player::activity(ctx, cx);
        if cx.core.current.is_some() {
            egui::TopBottomPanel::bottom("mini-player")
                .exact_height(player::MINI_H)
                .show_separator_line(false)
                .frame(bar)
                .show(ctx, |ui| player::mini(ui, cx));
        }
    } else {
        let tools = if cx.p.typing && keyboard { 48.0 } else { 0.0 };
        if under + tools > 0.0 {
            egui::TopBottomPanel::bottom("under")
                .exact_height(under + tools)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(if tools > 0.0 {
                    pal.header
                } else {
                    pal.background
                }))
                .show(ctx, |ui| {
                    if tools > 0.0 {
                        text_tools(ui, cx);
                    }
                });
        }
    }
    if !(cx.p.typing && keyboard) || library {
        cx.p.tools.clear();
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.background))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            page(ui, cx);
        });

    forms::small_dialogs(ctx, cx);
    sheets::show(ctx, cx);
    toasts(ctx, cx, library, under);
    if in_library(cx) != library {
        // The tabs were drawn for the page before this tap.
        ctx.request_discard("another kind of page");
    }

    // Tapping the text tools must not end typing.
    if let Some(tool) = tool {
        if let Some(id) = focused {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        use_tool(ctx, cx, tool, focused);
        ctx.request_repaint();
    } else {
        cx.p.typing = ctx.output(|o| o.ime.is_some());
    }
}

fn page(ui: &mut Ui, cx: &mut Cx) {
    if cx.p.browse.is_some() {
        return browse::page(ui, cx);
    }
    match cx.st.dialog.take() {
        Some(Dialog::Edit(d)) => return forms::edit(ui, cx, d),
        Some(Dialog::Download(f)) => return download::page(ui, cx, f),
        other => cx.st.dialog = other,
    }
    if cx.p.queue {
        return player::queue(ui, cx);
    }
    if cx.p.player {
        return player::full(ui, cx);
    }
    let view = cx.st.view.clone();
    ui.push_id(&view, |ui| match &view {
        View::Phone(Page::Library) => library::hub(ui, cx),
        View::Phone(Page::Playlists) => library::playlists(ui, cx),
        View::Phone(Page::Settings(s)) => settings::section(ui, cx, *s),
        View::Settings => settings::list(ui, cx),
        View::Albums => library::albums(ui, cx),
        View::Album(key) => library::album(ui, cx, key),
        View::Artists => library::artists(ui, cx),
        View::Artist(name) => library::artist(ui, cx, name),
        View::Songs | View::NoAlbum | View::Recent | View::MostPlayed | View::Liked => {
            library::songs(ui, cx, &view)
        }
        View::Playlist(id) => library::playlist(ui, cx, *id),
        View::Search => library::search(ui, cx),
        View::Info(id) => library::details(ui, cx, *id),
        // The queue has its own place here, over the player.
        View::Queue => {
            cx.p.queue = true;
            cx.out.push(Cmd::Back);
        }
    });
}

/// Undoes the last step, as the back button does everywhere on Android.
fn go_back(ctx: &egui::Context, cx: &mut Cx) {
    if cx.p.sheet.take().is_some() {
        return;
    }
    match &mut cx.st.dialog {
        Some(Dialog::Name(_) | Dialog::Confirm { .. }) => {
            cx.st.dialog = None;
            return;
        }
        _ if cx.p.browse.is_some() => {
            if !cx.p.browse.as_mut().is_some_and(|b| b.up()) {
                cx.p.browse = None;
            }
            return;
        }
        Some(Dialog::Download(f)) => {
            if !f.cancel_adjusting() {
                cx.st.dialog = None;
                if matches!(cx.core.download, crate::ytdlp::State::Done { .. }) {
                    cx.out.push(Cmd::ClearDownload);
                }
            }
            return;
        }
        Some(Dialog::Edit(_)) => {
            cx.st.dialog = None;
            return;
        }
        None => {}
    }
    if cx.p.queue {
        cx.p.queue = false;
    } else if cx.p.player {
        cx.p.player = false;
    } else if !cx.st.selected.is_empty() {
        cx.st.selected.clear();
    } else if let Some(v) = cx.st.history.pop() {
        cx.st.view = v;
    } else if cx.st.view != View::Phone(Page::Library) {
        cx.st.view = View::Phone(Page::Library);
    } else {
        crate::platform::leave_app(ctx);
    }
}

/// Which tab a page was reached from.
fn current_tab(st: &UiState) -> View {
    std::iter::once(&st.view)
        .chain(st.history.iter().rev())
        .find(|v| {
            matches!(
                v,
                View::Phone(Page::Library | Page::Playlists) | View::Search | View::Settings
            )
        })
        .cloned()
        .unwrap_or(View::Phone(Page::Library))
}

fn tabs(ui: &mut Ui, cx: &mut Cx) {
    let pal = palette(ui);
    let all = ui.max_rect();
    ui.painter().hline(
        all.x_range(),
        all.top(),
        egui::Stroke::new(1.0_f32, pal.border),
    );
    let items = [
        (
            View::Phone(Page::Library),
            Icon::Album,
            t("sidebar.library"),
        ),
        (
            View::Phone(Page::Playlists),
            Icon::Playlist,
            t("sidebar.playlists"),
        ),
        (View::Search, Icon::Search, t("search.title")),
        (View::Settings, Icon::Settings, t("sidebar.settings")),
    ];
    let here = current_tab(cx.st);
    let w = all.width() / items.len() as f32;
    for (i, (view, icon, label)) in items.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(all.left() + i as f32 * w, all.top()), vec2(w, TABS_H));
        let resp = ui.interact(r, Id::new(("tab", i)), Sense::click());
        let on = here == view;
        let color = if on { pal.accent } else { pal.text_muted };
        let c = Rect::from_center_size(pos2(r.center().x, r.top() + 22.0), vec2(23.0, 23.0));
        icons::paint(ui.painter(), c, icon, color);
        ui.painter().text(
            pos2(r.center().x, r.top() + 46.0),
            Align2::CENTER_CENTER,
            &label,
            egui::FontId::proportional(pal.small_size),
            color,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &label)
        });
        if resp.clicked() {
            // A tab starts over from its first page; back then leads to the
            // library.
            cx.st.selected.clear();
            cx.st.history.clear();
            let home = View::Phone(Page::Library);
            if view != home {
                cx.st.history.push(home);
            }
            if view == View::Search {
                cx.st.focus_search = cx.st.view == View::Search || cx.st.search.is_empty();
            }
            cx.st.view = view;
        }
    }
}

// --- cut, copy and paste ----------------------------------------------------

/// Android draws its own menu for this only over its own text boxes.
fn text_tools(ui: &mut Ui, cx: &mut Cx) {
    let pal = palette(ui);
    let all = ui.max_rect();
    ui.painter().hline(
        all.x_range(),
        all.top(),
        egui::Stroke::new(1.0_f32, pal.border),
    );
    let items = [
        (Tool::SelectAll, t("phone.text.select_all")),
        (Tool::Cut, t("phone.text.cut")),
        (Tool::Copy, t("phone.text.copy")),
        (Tool::Paste, t("phone.text.paste")),
        (Tool::Hide, String::new()),
    ];
    let w = all.width() / items.len() as f32;
    cx.p.tools.clear();
    for (i, (tool, label)) in items.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(all.left() + i as f32 * w, all.top()), vec2(w, 48.0));
        if tool == Tool::Hide {
            let c = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
            icons::paint(ui.painter(), c, Icon::Down, pal.text_muted);
        } else {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(pal.small_size + 1.0),
                pal.text,
            );
        }
        cx.p.tools.push((r, tool));
    }
}

/// The tools act when they are touched, not when the finger is lifted: by
/// then the text box would have given up its focus.
fn pressed_tool(ctx: &egui::Context, cx: &Cx) -> Option<Tool> {
    let at = ctx.input(|i| {
        i.pointer
            .primary_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten()
    })?;
    cx.p.tools
        .iter()
        .find(|(r, _)| r.contains(at))
        .map(|(_, t)| *t)
}

fn use_tool(ctx: &egui::Context, cx: &mut Cx, tool: Tool, focused: Option<Id>) {
    match tool {
        Tool::SelectAll => cx.p.events.push(egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }),
        Tool::Cut => cx.p.events.push(egui::Event::Cut),
        Tool::Copy => cx.p.events.push(egui::Event::Copy),
        Tool::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
        Tool::Hide => {
            if let Some(id) = focused {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }
}

// --- messages ---------------------------------------------------------------

fn toasts(ctx: &egui::Context, cx: &mut Cx, library: bool, under: f32) {
    let life = Duration::from_secs(5);
    cx.st.toasts.retain(|(_, at)| at.elapsed() < life);
    // They would cover what a menu offers.
    if cx.st.toasts.is_empty() || cx.p.sheet.is_some() {
        return;
    }
    let pal = palette_ctx(ctx);
    let mut above = under + 14.0;
    if library && cx.p.keyboard == 0.0 {
        above += TABS_H;
        if cx.core.current.is_some() {
            above += player::MINI_H;
        }
    }
    let mut tapped = None;
    egui::Area::new(Id::new("toasts"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -above))
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            ui.set_width(ctx.screen_rect().width() - 24.0);
            let skip = cx.st.toasts.len().saturating_sub(3);
            for (i, (text, _)) in cx.st.toasts.iter().enumerate().skip(skip) {
                let r = egui::Frame::new()
                    .fill(pal.surface_hover)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border))
                    .corner_radius(CornerRadius::same(pal.radius + 4))
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(text).wrap());
                    })
                    .response;
                if r.interact(Sense::click()).clicked() {
                    tapped = Some(i);
                }
            }
        });
    if let Some(i) = tapped {
        cx.st.toasts.remove(i);
    }
    ctx.request_repaint_after(Duration::from_millis(500));
}
