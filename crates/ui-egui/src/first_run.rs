//! First run: Welcome → Who builds → Ready. Three short screens, all skippable. Rebuilding needs a
//! builder, so that's what the middle step sets up.

use crate::i18n::tr;
use crate::state::FirstRunStep;
use crate::theme::{self, Tokens};
use crate::{CraftApp, icons, widgets};
use build_wp_ai::{BackendKind, Detected};
use build_wp_engine::Mode;
use egui::{Align2, RichText, Ui, Vec2};

pub fn show(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    // The purpose step isn't part of Build WP: a saved one goes straight to Ready.
    if app.state.first_run == FirstRunStep::Purpose {
        app.state.first_run = FirstRunStep::Done;
    }
    let full = ui.max_rect();
    let width = 640.0_f32.min(full.width() - 48.0);
    // A step taller than the window scrolls above the footer, so Continue stays reachable (#231).
    egui::ScrollArea::vertical().max_height(full.height() - 52.0).show(ui, |ui| {
        ui.add_space(((full.height() - 560.0) / 2.0).clamp(24.0, 120.0));
        ui.vertical_centered(|ui| {
            ui.set_max_width(width);
            match app.state.first_run {
                FirstRunStep::Welcome => welcome(app, ui),
                FirstRunStep::Brain => brain(app, ui, width),
                FirstRunStep::Purpose | FirstRunStep::Done => done(app, ui),
            }
        });
        ui.add_space(12.0);
    });
    // Where you are: "02 / 03  AI", plus a progress hairline.
    let step = match app.state.first_run {
        FirstRunStep::Welcome => 0,
        FirstRunStep::Brain => 1,
        FirstRunStep::Purpose | FirstRunStep::Done => 2,
    };
    let y = full.bottom() - 34.0;
    let names = ["Welcome", "AI", "Ready"];
    let label = format!("{:02} / 03   {}", step + 1, tr(names.get(step).copied().unwrap_or_default()));
    let g = widgets::label_galley(ui, &label, 12.0, t.text_dim);
    ui.painter().galley_with_override_text_color(egui::pos2(full.center().x - g.size().x / 2.0, y - g.size().y / 2.0), g, t.text_dim);
    let track = egui::Rect::from_min_size(egui::pos2(full.left(), full.bottom() - 2.0), Vec2::new(full.width(), 2.0));
    ui.painter().rect_filled(track, 0.0, t.separator);
    ui.painter().rect_filled(egui::Rect::from_min_size(track.min, Vec2::new(track.width() * (step + 1) as f32 / 3.0, 2.0)), 0.0, t.accent);
    if step == 1 {
        let r = egui::Rect::from_min_size(egui::pos2(full.left() + 24.0, y - 14.0), Vec2::new(120.0, 28.0));
        let resp = ui.interact(r, ui.id().with("fr-back"), egui::Sense::click());
        let g = widgets::label_galley(ui, &tr("← Back"), 12.0, t.text);
        let col = if resp.hovered() { t.text } else { t.text_dim };
        ui.painter().galley_with_override_text_color(egui::pos2(r.left(), r.center().y - g.size().y / 2.0), g, col);
        widgets::focus_ring(ui, &resp, r);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("Back")));
        if resp.clicked() {
            app.state.first_run = FirstRunStep::Welcome;
        }
    }
}

fn welcome(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.add(crate::app_icon(112.0));
    ui.add_space(24.0);
    ui.label(theme::heading(tr("Build WP"), theme::TITLE));
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Rebuild your WordPress site in React, Node and MongoDB.")).size(theme::LEAD).color(t.text_dim));
    ui.add_space(36.0);
    if widgets::primary_sized(ui, Some("chevron-right"), "Get started", true, 44.0, 14.0).clicked() {
        app.settings.mode = Mode::Beginner;
        app.state.first_run = FirstRunStep::Brain;
    }
    ui.add_space(16.0);
    if widgets::link(ui, "Skip setup").on_hover_text(tr("You can set up the AI later in Settings.")).clicked() {
        app.finish_first_run();
    }
}

fn header(ui: &mut Ui, title: &str, sub: &str) {
    let t = Tokens::get(ui.ctx());
    ui.label(theme::heading(tr(title), theme::TITLE));
    ui.add_space(4.0);
    ui.label(RichText::new(tr(sub)).size(theme::BODY).color(t.text_dim));
    ui.add_space(22.0);
}

fn brain(app: &mut CraftApp, ui: &mut Ui, width: f32) {
    let t = Tokens::get(ui.ctx());
    header(ui, "Who rebuilds your sites", "A coding agent such as Claude Code does the building. Change this any time in Settings → AI.");
    // Whether something can build yet, in one line: the same rule Make and Start use.
    match app.default_builder() {
        Some(b) => {
            ui.horizontal(|ui| {
                icons::show(ui, "check", 16.0, t.success);
                ui.label(RichText::new(crate::i18n::trf("{name} builds what you make.", &[("name", &b)])).color(t.text_dim));
            });
        }
        None => {
            ui.horizontal_wrapped(|ui| {
                icons::show(ui, "triangle-alert", 16.0, t.warning);
                ui.label(
                    RichText::new(tr("Nothing can build yet: install Claude Code (and sign in to it once), or add an AI with an API key below."))
                        .color(t.text_dim),
                );
            });
        }
    }
    ui.add_space(10.0);
    let detected: Vec<Detected> = app.detected.clone().unwrap_or_default();
    let tab = crate::detect_tabs::bar(ui, &mut app.state.detect_tab, &detected);
    let list_h = (ui.ctx().content_rect().height() - 330.0).clamp(220.0, 520.0);
    egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
        ui.set_width(width);
        if app.detecting {
            ui.horizontal(|ui| {
                ui.add(crate::widgets::Spinner::new().color(t.accent));
                ui.label(RichText::new(tr("Looking for AI on this computer…")).color(t.text_dim));
            });
            ui.add_space(8.0);
        }
        ui.add_space(4.0);
        let mut shown = 0;
        for d in detected.iter().filter(|d| crate::detect_tabs::tab_of(d) == tab) {
            brain_card(app, ui, d);
            ui.add_space(8.0);
            shown += 1;
        }
        if !app.detecting && shown == 0 && !detected.is_empty() {
            ui.label(RichText::new(tr("Nothing of this kind was found.")).color(t.text_faint));
        }
        // Once an AI is added by its address, "we didn't find one" no longer applies.
        if !app.detecting && detected.is_empty() && app.backends.is_empty() {
            widgets::card(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::show(ui, "radar", 22.0, t.text_faint);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr("We didn't find an AI on this computer yet")).font(theme::medium(theme::BODY)));
                        ui.label(RichText::new(tr("You can add a Claude, ChatGPT or OpenRouter key, a local model (Ollama, LM Studio) or an agent you already use, later in Settings → AI.")).color(t.text_dim));
                    });
                });
            });
            ui.add_space(8.0);
        }
        // A model server on another computer can't be found by looking here (#54, #98).
        crate::settings_ui::server_form(app, ui);
        ui.add_space(8.0);
        // "No AI for now"
        let none_on = app.state.backend.is_none();
        let r = option_row(ui, "circle-stop", "No AI for now", "Set one up later in Settings before you start a rebuild.", none_on);
        if r.clicked() {
            app.choose_backend(None);
            app.state.first_run = FirstRunStep::Done;
        }
    });
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - 240.0) / 2.0).max(0.0));
        if widgets::secondary(ui, Some("refresh-cw"), "Look again").clicked() {
            app.detect_backends();
        }
        if widgets::primary(ui, "Continue").clicked() {
            app.state.first_run = FirstRunStep::Done;
        }
    });
}

fn kind_icon(k: BackendKind) -> &'static str {
    match k {
        BackendKind::Anthropic | BackendKind::Openai | BackendKind::Openrouter | BackendKind::Gemini => "key-round",
        BackendKind::OpenaiCompatible => "server",
        BackendKind::AgentCli => "terminal",
    }
}

fn brain_card(app: &mut CraftApp, ui: &mut Ui, d: &Detected) {
    let t = Tokens::get(ui.ctx());
    let name = d.suggestion.name.clone();
    let on = app.state.backend.as_ref() == Some(&name);
    let configured = app.backends.iter().any(|b| b.name == name);
    let frame = egui::Frame::new()
        .fill(if on { t.accent_soft } else { t.card })
        .stroke(egui::Stroke::new(1.0, if on { t.accent } else { t.card_border }))
        .corner_radius(t.r_lg())
        .inner_margin(egui::Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, t.radius, t.raised);
            icons::paint(ui, rect, kind_icon(d.suggestion.kind), 20.0, t.accent_ink);
            ui.vertical(|ui| {
                ui.label(theme::heading(&name, theme::CARD));
                ui.label(RichText::new(&d.reason).color(t.text_dim).size(theme::SMALL));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if on {
                    widgets::pill(ui, "Selected", t.on_accent, t.accent);
                } else if configured {
                    if widgets::secondary(ui, None, "Use this").clicked() {
                        app.choose_backend(Some(name.clone()));
                    }
                } else if !d.needs_key && widgets::primary(ui, "Use this").clicked() {
                    app.add_backend(d.suggestion.clone(), None);
                }
            });
        });
        // A subscription key is worth pasting even when the environment already has one, so a
        // different key can be used without restarting the app.
        let pastable = d.needs_key || d.suggestion.base_url.as_deref().is_some_and(build_wp_ai::openai::is_opencode_go);
        if pastable && !configured {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let key = app.key_inputs.entry(name.clone()).or_default();
                ui.add(
                    egui::TextEdit::singleline(key)
                        .password(true)
                        .hint_text(tr("Paste your API key (kept in your system keychain)"))
                        .desired_width(ui.available_width() - 140.0)
                        .frame(widgets::text_field_frame(&t)),
                );
                let key = key.trim().to_string();
                if widgets::primary_icon(ui, None, "Connect", !key.is_empty()).clicked() && !key.is_empty() {
                    // The key goes to the keychain; the app keeps no copy of it.
                    app.key_inputs.remove(&name);
                    app.add_backend(d.suggestion.clone(), Some(key));
                }
            });
        }
    });
}

fn option_row(ui: &mut Ui, icon: &str, title: &str, sub: &str, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 64.0), egui::Sense::click());
    let h = widgets::hover_t(ui, &resp);
    let fill = if on { t.accent_soft } else { theme::mix(t.card, t.raised, h) };
    let stroke = if on { egui::Stroke::new(1.0, t.accent) } else { egui::Stroke::new(1.0, theme::mix(t.card_border, t.field_border, h)) };
    ui.painter().rect(rect, t.radius_lg, fill, stroke, egui::StrokeKind::Inside);
    let ir = egui::Rect::from_min_size(rect.min + Vec2::new(14.0, 12.0), Vec2::splat(40.0));
    ui.painter().rect_filled(ir, t.radius, t.raised);
    icons::paint(ui, ir, icon, 20.0, if on { t.accent_ink } else { t.icon });
    ui.painter().text(egui::pos2(ir.right() + 14.0, rect.top() + 14.0), Align2::LEFT_TOP, tr(title), theme::semibold(theme::BODY), t.text);
    ui.painter().text(egui::pos2(ir.right() + 14.0, rect.top() + 35.0), Align2::LEFT_TOP, tr(sub), egui::FontId::proportional(theme::SMALL), t.text_dim);
    if on {
        icons::paint(ui, egui::Rect::from_center_size(egui::pos2(rect.right() - 26.0, rect.center().y), Vec2::splat(20.0)), "check", 18.0, t.accent);
    }
    widgets::focus_ring(ui, &resp, rect);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, tr(title)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn done(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), egui::Sense::hover());
    ui.painter().rect(rect, rect.width() / 2.0, t.accent_soft, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    icons::paint(ui, rect, "check", 34.0, t.accent);
    ui.add_space(18.0);
    ui.label(theme::heading(tr("You're all set"), theme::TITLE));
    ui.add_space(6.0);
    let builds = match app.default_builder() {
        Some(b) => crate::i18n::trf("{name} rebuilds your sites.", &[("name", &b)]),
        None => tr("To rebuild a site, set up a coding agent in Settings → AI."),
    };
    ui.label(RichText::new(builds).size(theme::BODY).color(t.text_dim));
    ui.add_space(8.0);
    ui.label(
        RichText::new(tr(
            "Next: start your WordPress site on this computer, pick its folder, type its address and press Start. Deep mode is on, so Build WP can read your site's files.",
        ))
        .size(theme::BODY)
        .color(t.text_dim),
    );
    ui.add_space(28.0);
    if widgets::primary_icon(ui, Some("rocket"), "Let's go", true).clicked() {
        app.finish_first_run();
    }
}
