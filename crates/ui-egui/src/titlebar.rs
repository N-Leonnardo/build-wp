//! The custom title bar: app mark, what's open, Clean room / Deep, AI backend, Simple · Advanced,
//! settings and the window buttons. Empty parts drag the window. On Windows and Linux the native
//! frame is off, so we draw the window buttons and the window edges resize it; macOS keeps its own
//! frame and buttons, drawn over the bar's left end.

use crate::i18n::tr;
use crate::state::Screen;
use crate::theme::{self, Tokens};
use crate::{CraftApp, icons, widgets};
use egui::viewport::ResizeDirection;
use egui::{RichText, Ui, Vec2};

/// macOS draws its own window buttons, frame and resize edges (#20).
pub const NATIVE_FRAME: bool = cfg!(target_os = "macos");
/// Height of the custom title bar. On macOS it matches the system's title bar, so its window
/// buttons sit centred in it.
const HEIGHT: f32 = if NATIVE_FRAME { 32.0 } else { 40.0 };
/// How close to the window edge the pointer must be to resize.
const EDGE: f32 = 5.0;
/// Room left of the app mark for macOS's window buttons.
const NATIVE_BUTTONS_WIDTH: f32 = 84.0;

/// How much the bar's sizes are scaled: on macOS it keeps its size when the app is zoomed
/// (Cmd − / Cmd =), like the system's window buttons beside it, so every size in it is divided by
/// the zoom and only the rest of the window zooms. Sizes, not a scaled layer, keep text sharp.
fn scale(ctx: &egui::Context) -> f32 {
    if NATIVE_FRAME { 1.0 / ctx.zoom_factor() } else { 1.0 }
}

/// A size for `label_text` / `label_galley` that comes out as `size` scaled by `s`: they add a
/// fixed 1.5 pt to the size they're given.
fn label(size: f32, s: f32) -> f32 {
    (size + 1.5) * s - 1.5
}

/// The title bar across the top of the window.
pub fn bar(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let height = HEIGHT * scale(ui.ctx());
    egui::Panel::top("titlebar").exact_size(height).frame(egui::Frame::new().fill(t.chrome)).show(ui, |ui| {
        crate::guard_ui(ui, "title bar", |ui| show(app, ui));
    });
}

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false))
}

/// The window edge (or corner) under the pointer, when the window can be resized from there.
pub fn edge_at(ctx: &egui::Context) -> Option<ResizeDirection> {
    if NATIVE_FRAME || maximized(ctx) {
        return None;
    }
    let pos = ctx.input(|i| i.pointer.hover_pos())?;
    let r = ctx.content_rect();
    let (w, e, n, s) = (pos.x - r.left() < EDGE, r.right() - pos.x < EDGE, pos.y - r.top() < EDGE, r.bottom() - pos.y < EDGE);
    Some(match (w, e, n, s) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::West,
        (_, true, ..) => ResizeDirection::East,
        (_, _, true, _) => ResizeDirection::North,
        (_, _, _, true) => ResizeDirection::South,
        _ => return None,
    })
}

/// A 1 px edge around the window (the native frame is off), so it doesn't melt into the desktop.
pub fn window_edge(ctx: &egui::Context) {
    if NATIVE_FRAME || maximized(ctx) {
        return;
    }
    let t = Tokens::get(ctx);
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window-edge"))).rect_stroke(
        ctx.content_rect(),
        0.0,
        egui::Stroke::new(1.0, t.field_border),
        egui::StrokeKind::Inside,
    );
}

/// Resizing from the window edges (the native frame is off, so we provide it).
pub fn resize_edges(ctx: &egui::Context) {
    let Some(dir) = edge_at(ctx) else { return };
    ctx.set_cursor_icon(match dir {
        ResizeDirection::North => egui::CursorIcon::ResizeNorth,
        ResizeDirection::South => egui::CursorIcon::ResizeSouth,
        ResizeDirection::East => egui::CursorIcon::ResizeEast,
        ResizeDirection::West => egui::CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => egui::CursorIcon::ResizeNorthEast,
        ResizeDirection::NorthWest => egui::CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => egui::CursorIcon::ResizeSouthEast,
        ResizeDirection::SouthWest => egui::CursorIcon::ResizeSouthWest,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// A thin vertical rule between title bar cells.
fn rule(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let s = scale(ui.ctx());
    let (r, _) = ui.allocate_exact_size(Vec2::new(s, HEIGHT * s), egui::Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), egui::Stroke::new(s, t.separator));
}

/// One of the window buttons (minimise, maximise, close): a full-height cell.
fn window_button(ui: &mut Ui, icon: &str, tip: &str, close: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(46.0, HEIGHT), egui::Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(rect, 0.0, if close { t.danger } else { t.hover });
    }
    let col = if hot && close { egui::Color32::WHITE } else { t.icon };
    icons::paint(ui, egui::Rect::from_center_size(rect.center(), Vec2::splat(14.0)), icon, 14.0, col);
    widgets::focus_ring(ui, &resp, rect.shrink(3.0));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(tip)));
    resp.on_hover_text(tr(tip))
}

/// Draws the bar: the app mark and what's open on the left, the switches, settings and (off
/// macOS) the window buttons on the right. Empty parts move the window; a double-click zooms it.
pub fn show(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let s = scale(&ctx);
    let bar = ui.max_rect();
    // Empty parts of the bar move the window and double-click maximises. This is registered
    // before the controls, so they get their own clicks.
    let drag = ui.interact(bar, ui.id().with("titlebar-drag"), egui::Sense::click_and_drag());
    if edge_at(&ctx).is_none() && drag.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized(&ctx)));
    }
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5 * s, egui::Stroke::new(s, t.separator));
    // A download anywhere in the app fills the bottom edge of the bar, on every screen.
    let download = crate::engine_ui::global_download(app);
    if let Some((_, Some(f), _)) = &download {
        let x = bar.left() + bar.width() * f.clamp(0.0, 1.0);
        ui.painter().line_segment([egui::pos2(bar.left(), bar.bottom() - s), egui::pos2(x, bar.bottom() - s)], egui::Stroke::new(2.0 * s, t.accent));
    }
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0 * s;
        // Room for macOS's buttons, kept in full screen too: they slide back in when the pointer
        // reaches the top of the screen, and land there instead of over the app mark.
        ui.add_space(if NATIVE_FRAME { NATIVE_BUTTONS_WIDTH } else { 12.0 } * s);
        if ui.add(crate::app_icon(20.0 * s).sense(egui::Sense::click())).on_hover_text(tr("New rebuild")).clicked() {
            app.new_rebuild();
        }
        ui.label(theme::label_text("Build WP", label(12.0, s)).color(t.text).strong());
        let site = (app.state.screen == Screen::Project).then(|| app.workspace.as_ref().map(|w| w.manifest.name.clone())).flatten();
        if let Some(name) = site {
            ui.label(RichText::new("/").color(t.text_faint));
            ui.add(egui::Label::new(theme::label_text(&name, label(12.0, s)).color(t.text_dim)).truncate());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if !NATIVE_FRAME {
                if window_button(ui, "x", "Close", true).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                let max = maximized(&ctx);
                if window_button(ui, if max { "layers" } else { "square" }, if max { "Restore" } else { "Maximise" }, false).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
                if window_button(ui, "minus", "Minimise", false).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                rule(ui);
            }
            ui.spacing_mut().item_spacing.x = 10.0 * s;
            // Without window buttons on the right, keep the controls off the window's rounded corner.
            ui.add_space(if NATIVE_FRAME { 12.0 } else { 4.0 } * s);
            if let Some((title, fraction, message)) = download {
                if download_pill(ui, &title, fraction).on_hover_text(message).clicked() {
                    app.state.modal = Some(match app.engine_flow.job {
                        Some((b, _)) => crate::state::Modal::Engine(b),
                        None => crate::state::Modal::Ghidra,
                    });
                }
                rule(ui);
            }
            // During first run there is nothing to show yet.
            if !app.settings.first_run_done {
                return;
            }
            usage_pill(app, ui);
        });
    });
}

/// What the AI has used since the app opened ("about $3.20", or tokens without a price), once
/// it has used anything; the details are in its tooltip.
fn usage_pill(app: &CraftApp, ui: &mut Ui) {
    let u = &app.session_usage;
    if !u.used_anything() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let text = if u.priced { crate::usage::cost_short(u) } else { crate::usage::tokens_words(u.tokens()) };
    let r = widgets::pill_sized(ui, &text, t.text_dim, t.raised, label(11.0, scale(ui.ctx())));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text));
    r.on_hover_ui(|ui| {
        ui.label(RichText::new(tr("AI use this session")).font(theme::semibold(theme::SMALL)));
        ui.label(crate::usage::explain(u, "Since Build WP opened."));
    });
}

/// "Getting Godot · 42%" with a small bar; opens the engine's steps when clicked.
fn download_pill(ui: &mut Ui, title: &str, fraction: Option<f32>) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let text = match fraction {
        Some(f) => format!("{title} · {:.0}%", f * 100.0),
        None => title.to_string(),
    };
    let s = scale(ui.ctx());
    let g = widgets::label_galley(ui, &text, label(12.0, s), t.text);
    let size = Vec2::new(g.size().x + (26.0 + 52.0) * s, 26.0 * s);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let h = widgets::hover_t(ui, &resp);
    ui.painter().rect(rect, t.radius, crate::theme::mix(t.raised, t.hover, h), egui::Stroke::new(s, t.card_border), egui::StrokeKind::Inside);
    icons::paint(ui, egui::Rect::from_center_size(egui::pos2(rect.left() + 14.0 * s, rect.center().y), Vec2::splat(14.0 * s)), "download", 14.0 * s, t.accent);
    ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + 26.0 * s, rect.center().y - g.size().y / 2.0), g, t.text);
    let track = egui::Rect::from_min_size(egui::pos2(rect.right() - 48.0 * s, rect.center().y - 1.5 * s), Vec2::new(38.0, 3.0) * s);
    ui.painter().rect_filled(track, 1.5 * s, t.separator);
    let f = fraction.unwrap_or_else(|| (ui.input(|i| i.time) * 0.6).fract() as f32).clamp(0.0, 1.0);
    ui.painter().rect_filled(egui::Rect::from_min_size(track.min, Vec2::new(track.width() * f, track.height())), 1.5 * s, t.accent);
    widgets::focus_ring(ui, &resp, rect);
    widgets::animate(ui, std::time::Duration::from_millis(250));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text.clone()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
