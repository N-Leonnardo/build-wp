//! The left sidebar: New rebuild, the sites you've rebuilt (each with its address and status),
//! and at the bottom the AI that builds and Settings. A faintly grey column beside the white
//! screen; the open site is a white card.

use crate::i18n::tr;
use crate::make::{ago, status_shown};
use crate::state::Screen;
use crate::theme::{self, Tokens};
use crate::{CraftApp, icons, widgets};
use egui::{RichText, Sense, Ui, Vec2};

pub const WIDTH: f32 = 264.0;
/// Folded to icons.
pub const FOLDED: f32 = 56.0;
/// Below this window width the sidebar folds by itself, leaving the room to the screen.
const FOLD_BELOW: f32 = 860.0;

/// Folded: by the person, or because the window is narrow.
pub fn folded(app: &CraftApp, ctx: &egui::Context) -> bool {
    app.state.sidebar_folded || ctx.content_rect().width() < FOLD_BELOW
}

pub fn width(app: &CraftApp, ctx: &egui::Context) -> f32 {
    if folded(app, ctx) { FOLDED } else { WIDTH }
}
const ROW_H: f32 = 34.0;
/// Room above the first row and below Settings.
const EDGE: f32 = 14.0;

pub fn show(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let fold = folded(app, ui.ctx());
    ui.data_mut(|d| d.insert_temp(egui::Id::new("sidebar-folded"), fold));
    let w = ui.available_width();
    // The AI and Settings sit at the bottom under a rule; the sites scroll above them.
    let gap = ui.spacing().item_spacing.y;
    let bottom_h = 2.0 * (ROW_H + gap) + 10.0 + EDGE;
    let top_h = (ui.available_height() - bottom_h).max(120.0);
    ui.allocate_ui_with_layout(Vec2::new(w, top_h), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_height(top_h);
        ui.add_space(EDGE + 4.0);
        let home = app.state.screen == Screen::Home;
        if fold {
            if row(ui, "plus", "New rebuild", None, home).clicked() {
                app.new_rebuild();
            }
        } else {
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                let w = ui.available_width() - 2.0;
                if widgets::primary_wide(ui, Some("plus"), "New rebuild", w, 40.0, 13.0).clicked() {
                    app.new_rebuild();
                }
            });
        }
        section_gap(ui, fold, 22.0);
        if !fold {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                widgets::caption(ui, "Sites");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, "refresh-cw", 22.0, false, "Look for sites again").clicked() {
                        app.refresh_projects();
                    }
                });
            });
            ui.add_space(6.0);
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let sites: Vec<_> = app.projects.iter().filter(|p| p.manifest.wordpress.is_some()).cloned().collect();
            if sites.is_empty() && !fold {
                egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 8, top: 2, bottom: 2 }).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(tr("Your rebuilt sites show up here.")).color(t.text_faint).size(theme::SMALL)).wrap());
                });
                return;
            }
            let open_root = (app.state.screen == Screen::Project).then(|| app.workspace.as_ref().map(|w| w.root.clone())).flatten();
            let mut open = None;
            for ws in &sites {
                let m = &ws.manifest;
                let (label, fg, _) = status_shown(app, ws, &t);
                let on = open_root.as_ref() == Some(&ws.root);
                let r = if fold {
                    let urgent = matches!(label, "Needs you" | "Interrupted");
                    row(ui, "globe", &m.name, Some((fg, label, urgent)), on)
                } else {
                    site_row(ui, &m.name, &address(&m.target), (fg, label), on)
                };
                let r = r.on_hover_text(format!("{} · {}", m.target.label(), ago(m.updated_ms)));
                // Right-click: rename, duplicate or delete it.
                r.context_menu(|ui| crate::manage::menu(app, ui, ws));
                if r.clicked() {
                    open = Some(ws.clone());
                }
                ui.add_space(2.0);
            }
            if let Some(ws) = open {
                app.open_workspace(ws);
            }
        });
    });
    ui.painter().hline(ui.max_rect().shrink2(Vec2::new(8.0, 0.0)).x_range(), ui.cursor().top() + 1.0, egui::Stroke::new(1.0, t.separator));
    ui.add_space(10.0);
    let ai = app.default_builder().unwrap_or_else(|| tr("Set up an AI"));
    if row(ui, "bot", &ai, None, false).on_hover_text(tr("The AI that rebuilds your sites (Settings → AI)")).clicked() {
        app.state.settings_open = true;
        app.state.settings_tab = crate::state::SettingsTab::Ai;
        app.detect_backends();
    }
    if row(ui, "settings", "Settings", None, app.state.settings_open).clicked() {
        app.state.settings_open = !app.state.settings_open;
    }
}

/// "localhost:8080" from a site's address.
pub fn address(target: &build_wp_engine::workspace::TargetRef) -> String {
    match target {
        build_wp_engine::workspace::TargetRef::Website { url } => {
            url.split_once("://").map_or(url.as_str(), |(_, rest)| rest).trim_end_matches('/').to_string()
        }
        other => other.label(),
    }
}

/// One site in the list: its name and address on two lines, and its status as a dot (and in
/// words when it needs the person). `on` = the open one, shown as a white card.
fn site_row(ui: &mut Ui, name: &str, address: &str, status: (egui::Color32, &str), on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), SITE_ROW_H), Sense::click());
    let h = widgets::hover_t(ui, &resp);
    if on {
        ui.painter().rect(rect, t.radius, t.card, egui::Stroke::new(1.0, t.card_border), egui::StrokeKind::Inside);
    } else {
        ui.painter().rect_filled(rect, t.radius, theme::mix(egui::Color32::TRANSPARENT, t.hover, h));
    }
    let (color, label) = status;
    ui.painter().circle_filled(egui::pos2(rect.left() + 16.0, rect.top() + 18.0), 4.0, color);
    let max_w = (rect.width() - 40.0).max(20.0);
    let line = |text: String, font: egui::FontId, col: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, col);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        ui.painter().layout_job(job)
    };
    let title = line(name.to_string(), theme::medium(theme::SMALL), t.text);
    let sub = line(format!("{address} · {}", tr(label)), egui::FontId::proportional(theme::CAPTION), t.text_faint);
    ui.painter().galley(egui::pos2(rect.left() + 30.0, rect.top() + 9.0), title, t.text);
    ui.painter().galley(egui::pos2(rect.left() + 30.0, rect.top() + 29.0), sub, t.text_faint);
    widgets::focus_ring(ui, &resp, rect);
    let spoken = format!("{name}, {}", tr(label));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &spoken));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const SITE_ROW_H: f32 = 50.0;

/// A folded section's heading: a row as tall as the open one, with something `width` wide centred.
pub(crate) fn centred_row<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        add(ui)
    })
    .inner
}

/// The space before a section. Folded, a rule across it takes the place of the section's name.
pub(crate) fn section_gap(ui: &mut Ui, fold: bool, height: f32) {
    let y = ui.cursor().top() + height / 2.0;
    ui.add_space(height);
    if fold {
        let t = Tokens::get(ui.ctx());
        ui.painter().hline(ui.max_rect().shrink2(Vec2::new(12.0, 0.0)).x_range(), y, egui::Stroke::new(1.0, t.separator));
    }
}

/// One sidebar row: icon, label, and for projects a status dot, or the status in words when it
/// needs the person (`urgent`). `on` = the open one.
pub(crate) fn row(ui: &mut Ui, icon: &str, label: &str, status: Option<(egui::Color32, &str, bool)>, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let fold = ui.data(|d| d.get_temp::<bool>(egui::Id::new("sidebar-folded")).unwrap_or(false));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    let h = widgets::hover_t(ui, &resp);
    let fill = if on { t.pressed } else { theme::mix(egui::Color32::TRANSPARENT, t.hover, h) };
    ui.painter().rect_filled(rect, t.radius, fill);
    let ink = if on { t.text } else { theme::mix(t.text_dim, t.text, h) };
    // Project names are shown as written; the app's own rows are translated.
    let text = if status.is_some() { label.to_string() } else { tr(label) };
    let icon_x = if fold { rect.center().x } else { rect.left() + 22.0 };
    icons::paint(ui, egui::Rect::from_center_size(egui::pos2(icon_x, rect.center().y), Vec2::splat(16.0)), icon, 16.0, if on { t.text } else { t.icon });
    let name = match status {
        Some((_, s, _)) => format!("{text}, {}", tr(s)),
        None => text.clone(),
    };
    // Folded: the icon, a dot for a project that needs the person, and the name on hover.
    if fold {
        if let Some((color, _, urgent)) = status
            && urgent
        {
            ui.painter().circle_filled(egui::pos2(rect.right() - 10.0, rect.top() + 9.0), 4.0, color);
        }
        widgets::focus_ring(ui, &resp, rect);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &name));
        return resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    // An urgent status is a small pill on the right; the name gives way to it.
    let pill = status.filter(|s| s.2).map(|(color, s, _)| (color, ui.painter().layout_no_wrap(tr(s), theme::semibold(theme::CAPTION), color)));
    let right = match (&pill, status) {
        (Some((_, g)), _) => g.size().x + 26.0,
        (None, Some(_)) => 26.0,
        (None, None) => 10.0,
    };
    let max_w = (rect.width() - 40.0 - right).max(20.0);
    let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), egui::FontId::proportional(theme::SMALL), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(rect.left() + 38.0, rect.center().y - g.size().y / 2.0), g, ink);
    match (pill, status) {
        (Some((color, g)), _) => {
            let r = egui::Rect::from_min_size(egui::pos2(rect.right() - 10.0 - g.size().x - 12.0, rect.center().y - 10.0), Vec2::new(g.size().x + 12.0, 20.0));
            ui.painter().rect_filled(r, t.r_sm(), color.gamma_multiply(0.16));
            ui.painter().galley(r.center() - g.size() / 2.0, g, color);
        }
        (None, Some((color, _, _))) => {
            ui.painter().circle_filled(egui::pos2(rect.right() - 16.0, rect.center().y), 3.5, color);
        }
        (None, None) => {}
    }
    widgets::focus_ring(ui, &resp, rect);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
