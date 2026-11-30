//! WordPress sites, rebuilt as a React site with a Node API and MongoDB. Every page becomes its
//! own React page, checked against the original screenshot by screenshot; each example post the
//! person gives becomes the template all posts of its type are shown with, their content coming
//! from the database. The look comes from how the pages render, never from the theme's PHP.

use super::*;
use website::read_json;

pub struct WordPressKind;

impl WordPressKind {
    pub const ID: &'static str = "wordpress";
    /// The stack every WordPress rebuild uses (stacks.toml).
    pub const STACK: &'static str = "React + Node + MongoDB";
}

/// Where the example posts are captured in the capture folder (they aren't compared: their
/// content comes from the database).
pub const EXAMPLES_DIR: &str = "examples";

pub(crate) fn empty_selection() -> ToolError {
    ToolError::invalid("No WordPress pages are selected. Choose and approve at least one page before building.")
}

/// URL-only discovery context for the page grid: examples remain template inputs, not choices.
pub(crate) fn page_urls(routes: &Value) -> Vec<Value> {
    let mut urls: Vec<Value> = routes
        .get("routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| r.get("role").and_then(Value::as_str) != Some("example"))
        .filter_map(|r| Some(json!({"path": r.get("path")?.as_str()?, "url": r.get("url")?.as_str()?})))
        .collect();
    urls.sort_by_key(Value::to_string);
    urls.dedup();
    urls
}

pub(crate) fn approval_receipt(discovered: &Value, paths: &[String]) -> Value {
    json!({"version":1, "paths":paths, "routes":page_urls(discovered), "limited":discovered.get("limited"), "failed":discovered.get("failed")})
}

pub(crate) fn approval_received(ws: &Workspace, discovered: &Value) -> bool {
    let Some(source) = ws.manifest.wordpress.as_ref() else {
        return false;
    };
    let TargetRef::Website { url } = &ws.manifest.target else {
        return false;
    };
    let Ok(paths) = build_wp_engine::workspace::wordpress_selected_paths(url, discovered, &source.selected_pages) else {
        return false;
    };
    read_json(&ws.app_dir().join(".build-wp/page-approval.json")) == Some(approval_receipt(discovered, &paths))
}

/// The scaffold receives only approved pages, plus all example posts for reusable templates.
pub(crate) fn filter_routes(site: &str, discovered: &Value, selected: &[String]) -> Result<Value, ToolError> {
    use build_wp_engine::workspace::{wordpress_page_path, wordpress_selected_paths};
    let paths = wordpress_selected_paths(site, discovered, selected)?;
    if paths.is_empty() {
        return Err(empty_selection());
    }
    let mut filtered = discovered.clone();
    let routes = filtered.get_mut("routes").and_then(Value::as_array_mut).ok_or_else(|| ToolError::invalid("Missing discovered routes."))?;
    routes.retain(|r| {
        r.get("role").and_then(Value::as_str) == Some("example")
            || r.get("path").and_then(Value::as_str).and_then(|p| wordpress_page_path(site, p)).is_some_and(|p| paths.contains(&p))
    });
    let mut templates = serde_json::Map::new();
    for route in routes {
        if let Some(template) = route.get("template").and_then(Value::as_str) {
            let count = templates.get(template).and_then(Value::as_u64).unwrap_or(0);
            templates.insert(template.to_string(), json!(count + 1));
        }
    }
    filtered["templates"] = Value::Object(templates);
    Ok(filtered)
}

pub(crate) fn approved_paths(ws: &Workspace, discovered: &Value) -> Result<Vec<String>, ToolError> {
    use build_wp_engine::workspace::{PAGE_SELECTION_FILE, PageSelection, wordpress_selected_paths};
    let current = Workspace::open(&ws.root)?;
    if !approval_received(&current, discovered) {
        return Err(ToolError::invalid("The page selection has no matching human inbox approval. Run the study to approve it."));
    }
    let source = current
        .manifest
        .wordpress
        .as_ref()
        .filter(|s| s.pages_approved)
        .ok_or_else(|| ToolError::invalid("WordPress pages have not been approved. Run the study and approve the page selection first."))?;
    let TargetRef::Website { url } = &ws.manifest.target else {
        return Err(ToolError::invalid("A WordPress project needs a website target."));
    };
    let paths = wordpress_selected_paths(url, discovered, &source.selected_pages)?;
    if paths.is_empty() {
        return Err(empty_selection());
    }
    // A changed file cannot silently reuse an earlier manifest approval (or stale captures).
    let file = ws.app_dir().join(".build-wp").join(PAGE_SELECTION_FILE);
    let selection: PageSelection = read_json(&file)
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or_else(|| ToolError::invalid("The approved page-selection file is missing or unreadable. Select the pages again."))?;
    if selection.version != 1 || wordpress_selected_paths(url, discovered, &selection.paths)? != paths {
        return Err(ToolError::invalid("The page selection changed after approval. Select and approve the pages again."));
    }
    Ok(paths)
}

pub(crate) fn selected_routes(ws: &Workspace) -> Result<Vec<Value>, ToolError> {
    use build_wp_engine::workspace::{DISCOVERED_ROUTES_FILE, wordpress_page_path};
    let discovered = read_json(&ws.app_dir().join(".build-wp").join(DISCOVERED_ROUTES_FILE))
        .ok_or_else(|| ToolError::invalid("Discover and approve the WordPress pages before building."))?;
    let paths = approved_paths(ws, &discovered)?;
    let TargetRef::Website { url } = &ws.manifest.target else {
        return Err(ToolError::invalid("Missing site URL."));
    };
    Ok(discovered
        .get("routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| r.get("role").and_then(Value::as_str) != Some("example"))
        .filter(|r| r.get("path").and_then(Value::as_str).and_then(|p| wordpress_page_path(url, p)).is_some_and(|p| paths.contains(&p)))
        .cloned()
        .collect())
}

/// Whether a page with this template lists posts (the blog page, an archive): its posts come
/// from the database, so it's photographed but not compared.
pub fn is_listing(template: &str) -> bool {
    template == "home" || template.starts_with("archive") || template.starts_with("category") || template.starts_with("tag")
}

/// The pages that list posts: (path, folder under capture/routes/).
pub fn listings(ws: &Workspace) -> Vec<(String, String)> {
    let selected = selected_routes(ws).unwrap_or_default();
    let captured: Vec<website::Route> = read_json(&ws.capture_dir().join("listings.json")).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    captured.into_iter().filter(|r| selected.iter().any(|s| s.get("path").and_then(Value::as_str) == Some(r.path.as_str()))).map(|r| (r.path, r.slug)).collect()
}

/// The example posts captured for a project: (address, folder under capture/examples/, template).
pub fn examples(ws: &Workspace) -> Vec<(String, String, String)> {
    read_json(&ws.capture_dir().join(EXAMPLES_DIR).join("examples.json"))
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|e| Some((e.get("url")?.as_str()?.to_string(), e.get("slug")?.as_str()?.to_string(), e.get("template")?.as_str()?.to_string())))
        .collect()
}

impl TargetKind for WordPressKind {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn words(&self) -> KindWords {
        KindWords {
            button: "Open the website",
            icon: "external-link",
            ready: "Your rebuilt site is ready",
            change_hint: "Ask for a change, e.g. \"the footer's links are missing\" or \"match the blog's spacing\"",
        }
    }

    /// A project made with the WordPress stack is one, whatever its request says; a request that
    /// says WordPress about a website is one too.
    fn detect(&self, cx: &DetectCx) -> Option<u32> {
        if cx.stack == Self::STACK {
            Some(1000)
        } else if matches!(cx.target, TargetRef::Website { .. }) && cx.says(&[" wordpress"]) {
            Some(150)
        } else {
            None
        }
    }

    fn default_stack(&self, _cx: &DetectCx) -> &'static str {
        Self::STACK
    }

    fn goal(&self) -> &'static str {
        "the approved WordPress pages as a React site with a Node API and MongoDB, faithful at every width, plus reusable templates for the supplied example posts"
    }

    fn self_screenshots(&self) -> bool {
        false
    }

    fn brief_sections(&self, cx: &BriefCx) -> Vec<String> {
        let ws = cx.ws;
        let root = ws.manifest.wordpress.as_ref().map(|w| w.root.clone()).unwrap_or_default();
        let mut out = vec![format!(
            "This is a WordPress site ({root}) rebuilt in React, Node and MongoDB. Build WP has studied it and written the project's skeleton in app/: \
             app/inventory.json lists every file of the WordPress site, app/.build-wp/core-map.json what its theme and plugins register (post types, \
             taxonomies, menus, shortcodes, forms), and app/.build-wp/routes.json the pages and example posts, each with the HTML the original sent in \
             app/.build-wp/pages/. Follow how the pages render, not the theme's PHP: read PHP only to learn what a feature does (a form, a slider, a \
             filter). It's the person's own site (they gave its folder), so retain its real text, pictures, logos and fonts: the rule \
             about placeholders above doesn't apply here."
        )];
        let selected = selected_routes(ws).unwrap_or_default();
        let pages: Vec<_> = kinds::website::routes(ws)
            .into_iter()
            .filter(|r| selected.iter().any(|s| s.get("path").and_then(Value::as_str) == Some(r.path.as_str())))
            .collect();
        let list = pages.iter().map(|r| format!("{} (capture/routes/{}/)", r.path, r.slug)).collect::<Vec<_>>().join(", ");
        out.push(format!(
            "Scope is ONLY the explicitly approved pages in app/.build-wp/page-selection.json; empty never means all. Do not add a homepage, redirect to it, \
             or build other discovered routes unless selected. Each approved page is its own React page in app/client/src/site/pages/, one file each, already listed in pages/index.js with its \
             address, title and the original's body classes (that list is rewritten by Build WP: don't edit it). Rebuild each page so it looks exactly like \
             the original at every width: semantic markup and real text from its saved HTML, its look from its screenshots and measurements: {list}. Each is \
             compared with the original."
        ));
        let listings = listings(ws);
        if !listings.is_empty() {
            let list = listings.iter().map(|(path, slug)| format!("{path} (capture/routes/{slug}/)")).collect::<Vec<_>>().join(", ");
            out.push(format!(
                "Pages that list posts get them from the API (/api/content), so they aren't compared: the preview has no database. Match their look \
                 from the captures and keep the list coming from the API: {list}."
            ));
        }
        let examples = examples(ws);
        if examples.is_empty() {
            out.push("No example post was given, so there's no post template to rebuild yet; leave client/src/site/templates/ as it is.".into());
        } else {
            let list =
                examples.iter().map(|(url, slug, template)| format!("{template} from {url} (capture/{EXAMPLES_DIR}/{slug}/)")).collect::<Vec<_>>().join(", ");
            out.push(format!(
                "Posts: each example post is rebuilt as the template every post of its type is shown with, in app/client/src/site/templates/ (listed in \
                 templates/site.js): {list}. A template gets the post from the API as props (title, content, date, featured image, terms, author, custom \
                 fields): render those, never one post's text, so every other post looks right too. The posts themselves come from MongoDB later."
            ));
        }
        out.push(
            "Shared parts: reuse the header, footer and menus in app/client/src/site/components/ (Layout.jsx, Header.jsx, Footer.jsx, Menu.jsx). \
             Read the original CSS only as visual evidence for measurements and tokens; don't port whole stylesheets or preserve theme classes as the styling system. \
             Rebuild the design Tailwind-first, with small scoped CSS only where utilities cannot express it. Copy the images, fonts and other files approved pages use into app/client/public/ at the same \
             paths (/wp-content/uploads/…, /wp-content/themes/…), so the same addresses work. Every picture comes from the site's own media library \
             (wp-content/uploads/ in the WordPress folder) or its theme: never generate, draw or stand in pictures or 3D models."
                .into(),
        );
        out.push(
            "Use Tailwind CSS as the primary styling system for the rebuilt site: prefer utilities and design tokens instead of reusing raw WordPress theme class names. \
             Keep each page's layout faithful to the original, but put the styling in Tailwind so the rebuild stays clean and easy to change."
                .into(),
        );
        out.push(
            "Read app/ADMIN_TEMPLATE.md first and reuse its working /admin implementation in app/client/src/admin/ as the reusable dashboard reference, \
             not a request to replace it. Preserve its Build WP branding, navigation, responsive Tailwind-first layout and real API integrations. \
             Display real imported data and truthful empty/loading/error states: never invented totals, records, fake users or simulated successful actions."
                .into(),
        );
        out.push(
            "JSON import is owned by the desktop tools wp_import_preview and wp_import_apply, and by the admin portal's existing Import WordPress data page \
             (POST /api/admin/import, admins only); the server seed reads normalized content/. Keep that page and endpoint; don't add another import endpoint. Reuse the existing user/role-management endpoints. Missing users, roles or required export data are unknown: ask through \
             core_person_ask, never create sample administrators or guess credentials. Protect admin routes AND server endpoints with authentication and \
             role checks; retain password hashing, session handling, input validation and existing security protections. UI-only role checks are insufficient."
                .into(),
        );
        out.push(
            "Keep and integrate the server's API, admin portal, models and seed rather than replacing working behavior: posts, forms, comments (with their \
             moderation) and members already work through them. A form on a page is <Form formKey=\"…\" /> (components/Form.jsx) with the key from \
             app/content/forms.json. Never copy a password, key or salt from wp-config.php into the project. Leave WooCommerce's shop features out for now."
                .into(),
        );
        out.push("Readiness requires a successful production build and real validation of selected routes at desktop/mobile widths, /admin login/logout, denied unauthenticated and insufficient-role access, import validation and persisted CRUD. Run the existing server/security tests. Missing data, unavailable database, untested flows or failing checks must be reported as blockers, never described as ready.".into());
        out
    }

    fn follow_up_sections(&self, cx: &BriefCx) -> Vec<String> {
        // A resumed builder must not carry an obsolete every-page brief forward.
        self.brief_sections(cx)
    }

    fn checks(&self, _ws: &Workspace) -> Vec<Box<dyn Check>> {
        vec![Box::new(ApprovedBuildCheck), Box::new(SelectedPagesCheck)]
    }

    fn refine(&self, check: &CheckResult, sees_pictures: bool) -> String {
        WebsiteKind.refine(check, sees_pictures)
    }
}

/// A direct self-check must not bypass the study approval gate by starting a build first.
struct ApprovedBuildCheck;

impl Check for ApprovedBuildCheck {
    fn id(&self) -> &'static str {
        CheckResult::BUILD
    }

    fn run(&self, cx: &mut CheckCx) -> Result<CheckResult, ToolError> {
        selected_routes(cx.ws)?;
        BuildCheck.run(cx)
    }
}

/// Unlike the generic website check, WordPress has no implicit start page. Every compared page
/// must be approved and present in the filtered capture index, including '/' when selected.
struct SelectedPagesCheck;

impl Check for SelectedPagesCheck {
    fn id(&self) -> &'static str {
        CheckResult::WEB_VISUAL
    }

    fn run(&self, cx: &mut CheckCx) -> Result<CheckResult, ToolError> {
        use build_wp_engine::workspace::PageLikeness;
        let selected = selected_routes(cx.ws)?;
        let ws = cx.ws;
        let Some(site) = site_dir(&ws.app_dir()) else {
            return Ok(CheckResult::new(self.id(), cx.round, false, "No built site found for the approved pages."));
        };
        let base = cx.serve_preview(&site)?;
        let out = ws.checks_dir().join(format!("round-{}", cx.round));
        if out.exists() {
            std::fs::remove_dir_all(&out).map_err(|e| ToolError::io(out.display(), e))?;
        }
        let captured = website::routes(ws);
        let widths = cx.build_settings().widths();
        let mut result = CheckResult::new(self.id(), cx.round, true, "");
        let mut notes = Vec::new();
        let mut scores = Vec::new();
        for route in selected {
            let path = route.get("path").and_then(Value::as_str).unwrap_or_default();
            if route.get("template").and_then(Value::as_str).is_some_and(is_listing) {
                // Dynamic listings are captured for the builder, but need the database to compare.
                result.unknowns.push(format!("{path}: database-backed listing needs live validation; the static preview cannot verify it"));
                continue;
            }
            let Some(capture) = captured.iter().find(|r| r.path == path) else {
                result.unknowns.push(format!("{path}: set aside because it couldn't be photographed (reason in capture/skipped-pages.json); fix it and run the study again"));
                continue;
            };
            let dir = format!("routes/{}", capture.slug);
            let original = ws.capture_dir().join(&dir);
            let built = out.join(&dir);
            if let Some(parent) = built.parent() {
                std::fs::create_dir_all(parent).map_err(|e| ToolError::io(parent.display(), e))?;
            }
            cx.call("web_site_open", json!({"url": format!("{}{path}", base.trim_end_matches('/')), "settle_ms":1200}))?;
            cx.call("web_site_capture", json!({"output_directory":built, "include_html":false, "widths":widths}))?;
            let mut page_scores = Vec::new();
            for width in &widths {
                let name = format!("screenshot-{width}.png");
                let before = original.join(&name);
                let after = built.join(&name);
                if !before.is_file() || !after.is_file() {
                    result.unknowns.push(format!("{path} at {width} px couldn't be compared"));
                    continue;
                }
                let mut params = json!({"before":{"path":before}, "after":{"path":after}, "common_area":true,"tolerance":24});
                let noise = original.join(format!("noise-{width}.png"));
                if noise.is_file() {
                    params["ignore"] = json!({"path":noise});
                }
                let comparison = cx.call("web_pixels_compare", params)?.to_json();
                if let Some(layout) = comparison.pointer("/result/layout_similarity").and_then(Value::as_f64) {
                    let detail = comparison.pointer("/result/perceptual_similarity").and_then(Value::as_f64).unwrap_or(layout);
                    page_scores.push((layout + detail) * 50.0);
                    if let Ok(rel) = after.strip_prefix(&ws.root) {
                        result.artifacts.push(rel.to_path_buf());
                    }
                } else {
                    result.unknowns.push(format!("{path} at {width} px has no comparison result"));
                }
            }
            if let (Some(a), Some(b)) = (read_json(&original.join("capture.json")), read_json(&built.join("capture.json"))) {
                result.claims.extend(website::page_claims(path, &a, &b));
                notes.extend(website::text_likeness(&a, &b).map(|t| format!("{path}: {}", t.note())));
                notes.extend(website::structure_likeness(&a, &b).map(|s| format!("{path}: {}", s.note())));
                notes.extend(website::design_notes(&a, &b).into_iter().chain(website::health_notes(&a, &b)).map(|n| format!("{path}: {n}")));
            }
            if !page_scores.is_empty() {
                let score = page_scores.iter().sum::<f64>() / page_scores.len() as f64;
                scores.push(score);
                notes.push(format!("{path}: {score:.0}% alike"));
                result.pages.push(PageLikeness { name: path.to_string(), dir, similarity: score });
            }
        }
        result.similarity = (!scores.is_empty()).then(|| scores.iter().sum::<f64>() / scores.len() as f64);
        result.passed = !scores.is_empty() && result.unknowns.is_empty();
        if scores.is_empty() {
            notes.push("No approved static pages could be compared; database-backed listings still need live validation.".into());
        }
        result.note = notes.join(" | ");
        if !result.unknowns.is_empty() {
            result.note.push_str(&format!(" | Unverified: {}", result.unknowns.join("; ")));
        }
        Ok(result)
    }

    fn can_refine(&self, result: &CheckResult) -> bool {
        // More builder turns cannot supply the live database oracle this preview lacks.
        !result.unknowns.iter().any(|u| u.contains("database-backed listing needs live validation"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wordpress_project_is_recognised_by_its_stack_or_its_words() {
        let site = TargetRef::Website { url: "http://localhost:8089".into() };
        let kinds = KindRegistry::built_in();
        assert_eq!(kinds.detect("Rebuild it", &site, WordPressKind::STACK).map(|k| k.id()), Some(WordPressKind::ID));
        assert_eq!(kinds.detect("Rebuild this WordPress site", &site, "").map(|k| k.id()), Some(WordPressKind::ID));
        assert_eq!(kinds.detect("Recreate this website", &site, "").map(|k| k.id()), Some(WebsiteKind::ID), "other sites stay websites");
        let (kind, stack) = kinds.choose("Rebuild this WordPress site", &site, true).unwrap();
        assert_eq!((kind.id(), stack), (WordPressKind::ID, WordPressKind::STACK));
    }

    #[test]
    fn pages_that_list_posts_are_told_apart() {
        assert!(is_listing("home") && is_listing("archive-event") && is_listing("category-news"));
        assert!(!is_listing("page") && !is_listing("front-page") && !is_listing("single-post") && !is_listing("page-template-landing"));
    }
}
