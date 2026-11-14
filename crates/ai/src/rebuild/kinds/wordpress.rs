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

/// Whether a page with this template lists posts (the blog page, an archive): its posts come
/// from the database, so it's photographed but not compared.
pub fn is_listing(template: &str) -> bool {
    template == "home" || template.starts_with("archive") || template.starts_with("category") || template.starts_with("tag")
}

/// The pages that list posts: (path, folder under capture/routes/).
pub fn listings(ws: &Workspace) -> Vec<(String, String)> {
    let compared: Vec<String> = kinds::website::routes(ws).into_iter().map(|r| r.slug).collect();
    read_json(&ws.app_dir().join(".build-wp").join("routes.json"))
        .and_then(|v| v.get("routes").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter(|r| r.get("role").and_then(Value::as_str) != Some("example") && r.get("template").and_then(Value::as_str).is_some_and(is_listing))
        .filter_map(|r| r.get("path").and_then(Value::as_str).map(str::to_string))
        .filter(|p| !p.trim_matches('/').is_empty())
        .filter_map(|p| {
            let slug =
                p.trim_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-").to_ascii_lowercase();
            (!compared.contains(&slug) && ws.capture_dir().join("routes").join(&slug).is_dir()).then_some((p, slug))
        })
        .collect()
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
        "the WordPress site as a React site with a Node API and MongoDB: every page looks like the original at every width, and each post type has one template its posts are shown with"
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
             filter). It's the person's own site (they gave its folder), so keep its text, pictures, logos, fonts and stylesheets as they are: the rule \
             about placeholders above doesn't apply here."
        )];
        let pages = kinds::website::routes(ws);
        let list = std::iter::once("/ (capture/)".to_string())
            .chain(pages.iter().map(|r| format!("{} (capture/routes/{}/)", r.path, r.slug)))
            .collect::<Vec<_>>()
            .join(", ");
        out.push(format!(
            "Pages: every page of the site is its own React page in app/client/src/site/pages/, one file each, already listed in pages/index.js with its \
             address, title and the original's body classes (that list is rewritten by Build WP: don't edit it). Rebuild each page so it looks exactly like \
             the original at every width: its markup, classes and text from its saved HTML, its look from its screenshots and measurements: {list}. Each is \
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
            "Shared parts: the header, footer and menus are in app/client/src/site/components/ (Layout.jsx, Header.jsx, Footer.jsx, Menu.jsx), the styles \
             in app/client/src/site/styles/. Port the CSS the pages load (their HTML lists the stylesheets; the files are in the WordPress folder under \
             wp-content/themes/ and wp-content/plugins/), and copy the images, fonts and other files the pages use into app/client/public/ at the same \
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
            "Keep the server's API, the admin portal (app/client/src/admin/), the models and the seed as they are: posts, forms, comments (with their \
             moderation) and members already work through them. A form on a page is <Form formKey=\"…\" /> (components/Form.jsx) with the key from \
             app/content/forms.json. Never copy a password, key or salt from wp-config.php into the project. Leave WooCommerce's shop features out for now."
                .into(),
        );
        out
    }

    fn checks(&self, _ws: &Workspace) -> Vec<Box<dyn Check>> {
        vec![Box::new(BuildCheck), Box::new(WebVisualCheck)]
    }

    fn refine(&self, check: &CheckResult, sees_pictures: bool) -> String {
        WebsiteKind.refine(check, sees_pictures)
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
