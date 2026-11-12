//! Rebuild a WordPress site, the front door's first choice: the WordPress folder (found near the
//! app, or picked), the address it runs at, the posts each post type's template is made from,
//! the Application Password when its content needs a login, and where the rebuild goes. Start
//! makes the project and builds it in React, Node and MongoDB.

use crate::i18n::tr;
use crate::theme::{self, Tokens};
use crate::{CraftApp, Done, Pick, icons, widgets};
use build_wp_ai::rebuild;
use build_wp_wordpress::credentials::WpCredentials;
use build_wp_wordpress::site::SiteUrl;
use egui::{Margin, RichText, Ui, Vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What's typed on the WordPress form, while the app is open. The password goes to the system
/// keychain when Start is pressed and is cleared here; it's never in the saved UI state.
#[derive(Default)]
pub struct WpForm {
    pub root: Option<PathBuf>,
    /// Why the picked folder isn't a WordPress site.
    pub root_problem: Option<String>,
    /// WordPress folders found near the app (`None` until the look is done).
    pub found: Option<Vec<PathBuf>>,
    pub looking: bool,
    pub url: String,
    pub examples: Vec<String>,
    pub example_input: String,
    pub login_open: bool,
    pub user: String,
    pub password: String,
    /// Where the rebuild goes (`None`: build-wp/output/<site> beside the WordPress folder).
    pub output: Option<PathBuf>,
}

impl std::fmt::Debug for WpForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WpForm")
            .field("root", &self.root)
            .field("url", &self.url)
            .field("examples", &self.examples)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// "localhost:8080" → "http://localhost:8080"; a public name gets https. Anything with a scheme
/// is kept.
pub fn normalize(url: &str) -> String {
    let t = url.trim();
    if t.is_empty() || t.contains("://") {
        return t.to_string();
    }
    let local = SiteUrl::parse(&format!("http://{t}")).is_ok_and(|s| s.is_local());
    format!("{}://{t}", if local { "http" } else { "https" })
}

/// The site, once a usable address is typed.
pub fn site(url: &str) -> Option<SiteUrl> {
    SiteUrl::parse(&normalize(url)).ok().filter(|s| s.authority.contains(['.', ':']) || s.host() == "localhost")
}

/// An example as typed: a full address on the site, or a path on it ("/news/hello/").
pub fn example_url(site: &SiteUrl, typed: &str) -> Result<String, &'static str> {
    let t = typed.trim();
    let url = if t.starts_with('/') { format!("{}{t}", site.origin()) } else { normalize(t) };
    if SiteUrl::parse(&url).is_err() {
        return Err("Paste the full address of a post, like http://localhost:8080/hello-world/.");
    }
    if !site.owns(&url) {
        return Err("That post isn't on this site.");
    }
    Ok(url)
}

/// Where a rebuild goes unless the person picks a folder.
pub fn output_for(form: &WpForm) -> Option<PathBuf> {
    let root = form.root.as_deref()?;
    form.output.clone().or_else(|| Some(build_wp_wordpress::output::default_output(root, &site(&form.url).map_or_else(|| "site".into(), |s| s.authority))))
}

/// The folders to look for a WordPress site in: where the app was started from, and the folder
/// the app is in (on macOS, the one its .app bundle is in).
fn places_to_look() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(cwd) = std::env::current_dir()
        && cwd.parent().is_some()
    {
        out.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        let bundle = exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).and_then(Path::parent);
        if let Some(dir) = bundle.or_else(|| exe.parent())
            && dir.parent().is_some()
            && !out.iter().any(|o| o == dir)
        {
            out.push(dir.to_path_buf());
        }
    }
    out
}

impl CraftApp {
    /// Look for WordPress folders near the app, once.
    fn look_for_wordpress(&mut self) {
        if self.wp.looking || self.wp.found.is_some() || self.headless {
            return;
        }
        self.wp.looking = true;
        self.jobs.spawn(tr("Look for a WordPress site"), false, move |_| {
            let mut found: Vec<PathBuf> = places_to_look().iter().flat_map(|p| build_wp_wordpress::root::find_near(p, 2)).collect();
            found.sort();
            found.dedup();
            Ok(Done::WpFound(found))
        });
    }

    /// Check a folder picked or found as the WordPress site.
    pub(crate) fn pick_wordpress(&mut self, path: PathBuf) {
        self.wp.root = Some(path.clone());
        self.wp.root_problem = None;
        self.jobs.spawn(tr("Check the WordPress folder"), false, move |_| {
            let result = build_wp_wordpress::root::check(&path).map(|r| r.root).map_err(|e| e.for_people());
            Ok(Done::WpRoot { path, result })
        });
    }

    pub(crate) fn wordpress_checked(&mut self, path: PathBuf, result: Result<PathBuf, String>) {
        if self.wp.root.as_ref() != Some(&path) {
            return;
        }
        match result {
            Ok(root) => self.wp.root = Some(root),
            Err(e) => self.wp.root_problem = Some(e),
        }
    }

    /// Make the WordPress project and start building it.
    pub fn start_wordpress(&mut self) {
        if self.creating.is_some() || !self.settings.deep_mode {
            return;
        }
        let f = &self.wp;
        let (Some(root), Some(site), Some(output)) = (f.root.clone(), site(&f.url), output_for(f)) else { return };
        let examples = f.examples.clone();
        let login = WpCredentials::new(f.user.clone(), f.password.clone());
        let Some(backend) = self.builder_backend(self.state.make.ai.clone().as_deref()) else { return self.need_builder(false) };
        self.wp.password.clear();
        let (settings, hub, engine, ai) = (self.settings.clone(), self.hub.clone(), self.engine.clone(), self.state.make.ai.clone());
        self.creating = Some(self.jobs.spawn(tr("Create the project"), false, move |_| {
            let output = build_wp_wordpress::output::check(&output, Some(&root)).map_err(|e| e.for_people())?;
            // The login is kept in the keychain for this site, and given to this run's tools
            // through the session: never to the coding agent.
            let key = WpCredentials::key_name(&site.origin());
            let login = if login.is_complete() {
                if let Err(e) = hub.set_secret(&key, &format!("{}\n{}", login.user, login.app_password)) {
                    log::warn!("couldn't keep the WordPress login: {}", e.message);
                }
                Some(login)
            } else {
                hub.secret(&key).and_then(|s| s.split_once('\n').map(|(u, p)| WpCredentials::new(u, p))).filter(WpCredentials::is_complete)
            };
            if let Some(login) = login {
                engine.session().ext.insert(Arc::new(login));
            }
            let (ws, attached) =
                rebuild::project::new_wordpress_project(&settings, &root, &site.home(), &examples, &output, "", ai.as_deref()).map_err(|e| e.for_people())?;
            let request = ws.manifest.request.clone();
            Ok(Done::Created { ws: Box::new(ws), request, backend, pictures: None, attached })
        }));
    }
}

/// The form.
pub fn form(app: &mut CraftApp, ui: &mut Ui, w: f32) {
    let t = Tokens::get(ui.ctx());
    app.look_for_wordpress();
    ui.label(theme::heading(tr("Rebuild your WordPress site"), theme::TITLE));
    ui.add_space(6.0);
    ui.label(
        RichText::new(tr("Every page is rebuilt in React, with a Node server, MongoDB and an admin portal. Posts get one template per type."))
            .size(theme::LEAD)
            .color(t.text_dim),
    );
    ui.add_space(16.0);
    widgets::card(&t).inner_margin(Margin::same(20)).show(ui, |ui| {
        ui.set_width(w - 50.0);
        // The study reads the site's files and code, which Clean room never does.
        if !app.settings.deep_mode {
            deep_needed(app, ui);
            return;
        }
        crate::make::step_title(ui, 1, "Where is the WordPress site?");
        ui.add_space(12.0);
        folder(app, ui);
        ui.add_space(20.0);
        crate::make::step_title(ui, 2, "What address does it open at?");
        ui.add_space(12.0);
        address(app, ui);
        ui.add_space(20.0);
        crate::make::step_title(ui, 3, "Which post shows how posts look?");
        ui.add_space(12.0);
        examples(app, ui);
        ui.add_space(20.0);
        login(app, ui);
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            crate::builders::built_by(app, ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let f = &app.wp;
                let missing = if f.root.is_none() || f.root_problem.is_some() {
                    Some("Choose the WordPress folder first.")
                } else if site(&f.url).is_none() {
                    Some("Enter the address the site opens at first.")
                } else {
                    None
                };
                let ready = missing.is_none() && app.creating.is_none();
                let start = widgets::primary_sized(ui, Some("sparkles"), "Start", ready, 50.0, 14.0);
                let start = match missing {
                    Some(why) => start.on_disabled_hover_text(tr(why)),
                    None => start,
                };
                if start.clicked() && ready {
                    app.start_wordpress();
                }
            });
        });
        ui.add_space(10.0);
        saved_in(app, ui);
    });
}

/// Clean room is on: rebuilding reads the site's files, so Deep mode comes first. Ghidra isn't
/// offered (WordPress doesn't need it).
fn deep_needed(app: &mut CraftApp, ui: &mut Ui) {
    widgets::empty_state(
        ui,
        "shield-check",
        "Rebuilding WordPress needs Deep mode",
        "Clean room never reads a site's files. Deep mode lets Build WP read your WordPress folder and the pages it sends.",
    );
    ui.vertical_centered(|ui| {
        if widgets::primary_icon(ui, Some("microscope"), "Turn on Deep mode", true).clicked() {
            app.settings.deep_mode = true;
            app.settings_changed();
        }
    });
}

fn folder(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let size = Vec2::new(ui.available_width(), 56.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    let mut picked = None;
    for f in app.wp.found.clone().unwrap_or_default() {
        let on = app.wp.root.as_ref() == Some(&f);
        let name = f.file_name().map_or_else(|| f.display().to_string(), |n| n.to_string_lossy().into_owned());
        if widgets::choice_tile(ui, size, "globe", &name, &crate::short_path(&f), on).clicked() {
            picked = Some(f);
        }
    }
    if let Some(root) = app.wp.root.clone().filter(|r| !app.wp.found.as_ref().is_some_and(|f| f.contains(r))) {
        let name = root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
        widgets::choice_tile(ui, size, "folder", &name, &crate::short_path(&root), true);
    }
    if let Some(p) = picked.filter(|p| app.wp.root.as_ref() != Some(p)) {
        app.pick_wordpress(p);
    }
    ui.horizontal(|ui| {
        if app.wp.looking {
            ui.add(widgets::Spinner::new().color(t.accent));
            ui.label(RichText::new(tr("Looking for a WordPress site near the app…")).size(theme::SMALL).color(t.text_dim));
        } else if app.wp.found.as_ref().is_some_and(Vec::is_empty) && app.wp.root.is_none() {
            ui.label(RichText::new(tr("No WordPress site was found next to the app.")).size(theme::SMALL).color(t.text_dim));
        }
        if widgets::link(ui, if app.wp.root.is_some() { "Choose another folder…" } else { "Choose the folder…" }).clicked() {
            app.pick(Pick::WpRoot);
        }
    });
    ui.label(RichText::new(tr("The folder with wp-config.php and wp-content in it.")).size(theme::SMALL).color(t.text_faint));
    if let Some(problem) = &app.wp.root_problem {
        problem_line(ui, problem);
    }
}

fn address(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.label(RichText::new(tr("Start the site on this computer, then type its address:")).size(theme::BODY).color(t.text_dim));
    ui.add_space(6.0);
    let before = app.wp.url.clone();
    ui.add(
        egui::TextEdit::singleline(&mut app.wp.url)
            .hint_text("http://localhost:8080")
            .desired_width(520.0)
            .font(egui::FontId::proportional(theme::LEAD))
            .frame(widgets::text_field_frame(&t).inner_margin(Margin::symmetric(14, 12))),
    );
    if !app.wp.url.trim().is_empty() && site(&app.wp.url).is_none() {
        problem_line(ui, &tr("Enter a full web address, like http://localhost:8080 or https://mysite.local."));
    } else if site(&app.wp.url).is_some_and(|s| !s.is_local()) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            icons::show(ui, "info", 14.0, t.text_faint);
            ui.label(
                RichText::new(tr("That address isn't on this computer. Build WP works best with a copy of the site running locally."))
                    .size(theme::SMALL)
                    .color(t.text_dim),
            );
        });
    }
    // The examples are on the site: a new site's examples don't carry over.
    if before.trim() != app.wp.url.trim() && site(&before).map(|s| s.origin()) != site(&app.wp.url).map(|s| s.origin()) && !before.trim().is_empty() {
        app.wp.examples.clear();
    }
}

fn examples(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.label(
        RichText::new(tr("Paste the address of a post. Its look becomes the template every post of that type uses; the posts themselves come from the database. Add one for each type (a blog post, an event…)."))
            .size(theme::BODY)
            .color(t.text_dim),
    );
    ui.add_space(8.0);
    let mut remove = None;
    for (i, e) in app.wp.examples.iter().enumerate() {
        ui.horizontal(|ui| {
            icons::show(ui, "file", 14.0, t.icon);
            ui.add(egui::Label::new(RichText::new(e).size(theme::BODY)).truncate()).on_hover_text(e);
            if icons::button(ui, "x", 22.0, false, &tr("Remove")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        app.wp.examples.remove(i);
    }
    let site = site(&app.wp.url);
    let mut add = false;
    ui.horizontal(|ui| {
        let r = ui.add_enabled(
            site.is_some(),
            egui::TextEdit::singleline(&mut app.wp.example_input)
                .hint_text(site.as_ref().map_or_else(|| tr("Type the site's address first"), |s| s.at("hello-world/")))
                .desired_width(420.0)
                .frame(widgets::text_field_frame(&t).inner_margin(Margin::symmetric(12, 9))),
        );
        add = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.add_enabled_ui(site.is_some() && !app.wp.example_input.trim().is_empty(), |ui| widgets::secondary(ui, Some("plus"), "Add")).inner.clicked() {
            add = true;
        }
    });
    let typed = app.wp.example_input.trim().to_string();
    let checked = site.as_ref().filter(|_| !typed.is_empty()).map(|s| example_url(s, &typed));
    match checked {
        Some(Ok(url)) if add => {
            if !app.wp.examples.contains(&url) {
                app.wp.examples.push(url);
            }
            app.wp.example_input.clear();
        }
        Some(Err(why)) => problem_line(ui, &tr(why)),
        _ => {}
    }
    if app.wp.examples.is_empty() {
        ui.label(RichText::new(tr("Optional: without one, only the pages are rebuilt.")).size(theme::SMALL).color(t.text_faint));
    }
}

fn login(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        icons::show(ui, "key-round", 16.0, t.icon);
        let label = if app.wp.login_open { "Hide the login" } else { "Does the site need a login to read its content? (optional)" };
        if widgets::link(ui, label).clicked() {
            app.wp.login_open = !app.wp.login_open;
        }
    });
    if !app.wp.login_open {
        return;
    }
    ui.add_space(6.0);
    ui.label(
        RichText::new(tr("Make an Application Password in WordPress (in Users, open your profile, then Application Passwords) and enter it here. It's kept in this computer's keychain and only sent to this site; the AI never sees it."))
            .size(theme::SMALL)
            .color(t.text_dim),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.wp.user)
                .hint_text(tr("User name"))
                .desired_width(200.0)
                .frame(widgets::text_field_frame(&t).inner_margin(Margin::symmetric(12, 9))),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.wp.password)
                .password(true)
                .hint_text(tr("Application Password"))
                .desired_width(260.0)
                .frame(widgets::text_field_frame(&t).inner_margin(Margin::symmetric(12, 9))),
        );
    });
}

fn saved_in(app: &mut CraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let place = output_for(&app.wp).map_or_else(|| tr("build-wp/output, beside the WordPress folder"), |p| p.display().to_string());
    ui.horizontal(|ui| {
        icons::show(ui, "folder", 14.0, t.text_faint);
        ui.label(RichText::new(tr("Saved in")).size(theme::SMALL).color(t.text_dim));
        ui.add(egui::Label::new(RichText::new(&place).size(theme::SMALL).color(t.text)).truncate()).on_hover_text(&place);
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(22.0);
        if widgets::link(ui, "Choose a folder…").clicked() {
            app.pick(Pick::WpOutput);
        }
        if app.wp.output.is_some() {
            ui.label(RichText::new("·").size(theme::SMALL).color(t.text_faint));
            if widgets::link(ui, "Use the usual folder").clicked() {
                app.wp.output = None;
            }
        }
    });
}

fn problem_line(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        icons::show(ui, "triangle-alert", 16.0, t.danger);
        ui.label(RichText::new(text).color(t.danger).size(theme::BODY));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed_and_examples_must_be_on_the_site() {
        assert_eq!(normalize("localhost:8080"), "http://localhost:8080");
        assert_eq!(normalize("mysite.local"), "http://mysite.local");
        assert_eq!(normalize("example.com"), "https://example.com");
        assert_eq!(normalize("https://example.com/"), "https://example.com/");
        assert!(site("hello").is_none() && site("localhost:8089").is_some());
        let s = site("http://localhost:8089").unwrap();
        assert_eq!(example_url(&s, "/news/hi/").as_deref(), Ok("http://localhost:8089/news/hi/"));
        assert_eq!(example_url(&s, "http://localhost:8089/event/party/").as_deref(), Ok("http://localhost:8089/event/party/"));
        assert!(example_url(&s, "https://other.com/post/").is_err());
    }

    #[test]
    fn the_rebuild_goes_beside_the_site_unless_a_folder_is_picked() {
        let mut f = WpForm { root: Some(PathBuf::from("/sites/shop")), url: "localhost:8089".into(), ..Default::default() };
        assert_eq!(output_for(&f), Some(PathBuf::from("/sites/build-wp/output/localhost-8089")));
        f.output = Some(PathBuf::from("/elsewhere"));
        assert_eq!(output_for(&f), Some(PathBuf::from("/elsewhere")));
        assert!(!format!("{:?}", WpForm { password: "secret-pass".into(), ..Default::default() }).contains("secret-pass"));
    }
}
