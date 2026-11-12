//! The routes that are rebuilt and checked: every page of the site (the front page, the posts page
//! and each published page, which become React pages), and the example posts the person gives
//! (one per post type is enough: each becomes the template every other post of its type is
//! rendered with, from the database). Each is labelled with the template WordPress rendered it
//! with, from the `<body>` classes it prints (`page-template-landing`, `single-post`…), and its
//! HTML is kept for the builder: the rebuild follows how the pages render, not the theme's PHP.

use crate::site::{Client, SiteUrl};
use build_wp_evidence::ToolError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Where the routes live in the output folder.
pub const FILE_NAME: &str = "routes.json";
/// Most pages listed (a site with more is cut, and says so).
pub const MAX_PAGES: usize = 500;

/// What a route is rebuilt as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// A page: rebuilt as its own React page.
    #[default]
    Page,
    /// An example post: rebuilt as the template its whole post type is shown with.
    Example,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Route {
    /// The full address on the original site.
    pub url: String,
    /// Relative to the install, with its query (`/about/`, `/?s=x`).
    pub path: String,
    /// The template label (`front-page`, `home`, `page`, `page-template-landing`, `single-post`…).
    pub template: String,
    #[serde(default)]
    pub role: Role,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub title: String,
    /// The page's own name (the REST API's title), when known.
    #[serde(default)]
    pub name: Option<String>,
    /// The post or page id WordPress printed in the body classes.
    #[serde(default)]
    pub object_id: Option<u64>,
    /// A page builder that laid the page out (`elementor`, `divi`, `wpbakery`, `beaver`, `oxygen`, `bricks`, `gutenberg`).
    #[serde(default)]
    pub builder: Option<String>,
    /// Where the route came from: `rest`, `sitemap`, `probe`, `example`.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Compared screenshot by screenshot with the original.
    #[serde(default)]
    pub visual: bool,
    #[serde(default)]
    pub body_classes: Vec<String>,
    /// The page's HTML as the server sent it, saved under `.build-wp/pages/` (relative to the output folder).
    #[serde(default)]
    pub snapshot: Option<String>,
    /// The HTML itself, while it's being listed (not saved in routes.json).
    #[serde(skip)]
    pub html: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Routes {
    pub site: String,
    pub routes: Vec<Route>,
    /// Template label → how many routes use it.
    pub templates: BTreeMap<String, usize>,
    pub limited: bool,
    pub sitemaps: Vec<String>,
    /// Routes that couldn't be fetched, with why.
    #[serde(default)]
    pub failed: Vec<(String, String)>,
    /// What the person should know: no example post, an example that isn't a post…
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// The `class` attribute of `<body>`, split.
pub fn body_classes(html: &str) -> Vec<String> {
    let Some(body) = pattern!(r#"(?is)<body\b[^>]*?\bclass\s*=\s*(?:"([^"]*)"|'([^']*)')"#).and_then(|re| re.captures(html)) else { return Vec::new() };
    body.get(1).or_else(|| body.get(2)).map(|m| m.as_str().split_whitespace().map(str::to_string).collect()).unwrap_or_default()
}

/// The page's `<title>`, decoded enough to read.
pub fn title(html: &str) -> String {
    pattern!(r"(?is)<title[^>]*>(.*?)</title>")
        .and_then(|re| re.captures(html))
        .and_then(|c| c.get(1))
        .map(|m| decode_entities(m.as_str().trim()))
        .unwrap_or_default()
}

/// HTML entities WordPress puts in titles (`&#8211;`, `&amp;`, `&#x27;`…) as characters.
pub fn decode_entities(s: &str) -> String {
    let Some(re) = pattern!(r"&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-zA-Z]{2,8});") else { return s.to_string() };
    re.replace_all(s, |c: &regex::Captures| {
        let e = c.get(1).map_or("", |m| m.as_str());
        let code = if let Some(hex) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16).ok()
        } else if let Some(dec) = e.strip_prefix('#') {
            dec.parse().ok()
        } else {
            None
        };
        let named = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "rdquo" => Some('”'),
            "ldquo" => Some('“'),
            _ => None,
        };
        match code.and_then(char::from_u32).or(named) {
            Some(ch) => ch.to_string(),
            None => c.get(0).map_or(String::new(), |m| m.as_str().to_string()),
        }
    })
    .into_owned()
}

/// The page's own name from its `<title>` ("About Us – Demo Shop" → "About Us").
pub fn heading(title: &str) -> String {
    for sep in [" – ", " — ", " | ", " - ", " · "] {
        if let Some((first, _)) = title.split_once(sep) {
            return first.trim().to_string();
        }
    }
    title.trim().to_string()
}

/// The file a route's HTML is kept in under `.build-wp/pages/` (`/` → `front-page.html`,
/// `/about-us/team/` → `about-us-team.html`).
pub fn snapshot_name(path: &str) -> String {
    let s = crate::output::slug(path.trim_matches('/'));
    if path.trim_matches('/').is_empty() { "front-page.html".into() } else { format!("{s}.html") }
}

/// The template label for a set of body classes (WordPress's template hierarchy, as printed).
pub fn template_of(classes: &[String]) -> String {
    let has = |c: &str| classes.iter().any(|x| x == c);
    let with = |prefix: &str| classes.iter().find_map(|x| x.strip_prefix(prefix).map(str::to_string));
    if has("error404") {
        return "404".into();
    }
    if has("search") {
        return "search".into();
    }
    if has("home") && has("blog") {
        return "home".into();
    }
    if has("home") && (has("page") || classes.iter().any(|c| c.starts_with("page-id-"))) {
        return "front-page".into();
    }
    if has("page") || classes.iter().any(|c| c.starts_with("page-id-")) {
        // A custom template prints its file name, sanitised, ending in `-php`.
        return match classes.iter().find_map(|c| c.strip_prefix("page-template-").and_then(|t| t.strip_suffix("-php"))) {
            Some(t) => format!("page-template-{t}"),
            None => "page".into(),
        };
    }
    if has("single") || classes.iter().any(|c| c.starts_with("postid-")) {
        let kind = classes.iter().find_map(|c| c.strip_prefix("single-").filter(|k| !k.starts_with("format-") && !k.is_empty()));
        return format!("single-{}", kind.unwrap_or("post"));
    }
    if let Some(t) = with("post-type-archive-") {
        return format!("archive-{t}");
    }
    if has("category") {
        return "category".into();
    }
    if has("tag") {
        return "tag".into();
    }
    if let Some(t) = with("tax-") {
        return format!("taxonomy-{t}");
    }
    if has("author") {
        return "author".into();
    }
    if has("date") {
        return "date".into();
    }
    if has("blog") {
        return "home".into();
    }
    if has("archive") {
        return "archive".into();
    }
    if has("home") {
        return "home".into();
    }
    "index".into()
}

/// The post or term id in the body classes.
pub fn object_id(classes: &[String]) -> Option<u64> {
    ["postid-", "page-id-", "term-", "category-", "tag-", "author-"]
        .iter()
        .find_map(|p| classes.iter().find_map(|c| c.strip_prefix(p).and_then(|n| n.parse().ok())))
}

/// The page builder that laid the page out, from its body classes or markup.
pub fn builder_of(classes: &[String], html: &str) -> Option<String> {
    let has = |c: &str| classes.iter().any(|x| x == c || x.starts_with(&format!("{c}-")));
    if has("elementor-page") || has("elementor-default") && html.contains("data-elementor-type") {
        Some("elementor".into())
    } else if has("et_pb_pagebuilder_layout") || has("et-db") || html.contains("et_pb_section") {
        Some("divi".into())
    } else if has("wpb-js-composer") || html.contains("vc_row") {
        Some("wpbakery".into())
    } else if has("fl-builder") {
        Some("beaver".into())
    } else if has("oxygen-body") {
        Some("oxygen".into())
    } else if has("brx-body") || html.contains("brxe-") {
        Some("bricks".into())
    } else if html.contains("wp-block-") {
        Some("gutenberg".into())
    } else {
        None
    }
}

fn normalise(site: &SiteUrl, url: &str) -> Option<(String, String)> {
    let path = site.path_of(url)?;
    let url = site.at(&path);
    Some((url, path))
}

/// (full address, role, where it was found, its own name).
type Candidate = (String, Role, BTreeSet<String>, Option<String>);
/// Path → its candidate.
type Candidates = BTreeMap<String, Candidate>;

/// Whether a sitemap file lists pages (WordPress's `wp-sitemap-posts-page-1.xml`, Yoast's and
/// Rank Math's `page-sitemap.xml`).
pub fn is_page_sitemap(url: &str) -> bool {
    let file = url.rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    file.starts_with("wp-sitemap-posts-page-") || file.starts_with("page-sitemap")
}

/// The pages and examples to fetch. Pages come from the REST API (every published page), else
/// from the page sitemaps; the front page is always there.
fn candidates(client: &Client, examples: &[String], max_pages: usize, cancel: &dyn Fn() -> bool) -> (Candidates, Vec<String>, bool, Vec<String>) {
    let site = &client.site;
    let mut out: Candidates = BTreeMap::new();
    let mut warnings = Vec::new();
    let add = |url: &str, role: Role, source: &str, name: Option<String>, out: &mut Candidates| {
        if let Some((url, path)) = normalise(site, url) {
            let entry = out.entry(path).or_insert_with(|| (url, role, BTreeSet::new(), None));
            entry.2.insert(source.to_string());
            if entry.3.is_none() {
                entry.3 = name;
            }
        }
    };
    add(&site.home(), Role::Page, "probe", None, &mut out);
    let mut limited = false;
    let mut from_rest = 0;
    if client.rest_root.is_some() {
        match client.collect("wp/v2/pages", &[("_fields", "link,title".into())], max_pages + 1, cancel) {
            Ok(items) => {
                limited |= items.len() > max_pages;
                for item in items.iter().take(max_pages) {
                    let Some(link) = item.get("link").and_then(Value::as_str) else { continue };
                    let name = item.pointer("/title/rendered").and_then(Value::as_str).map(decode_entities).filter(|n| !n.is_empty());
                    add(link, Role::Page, "rest", name, &mut out);
                    from_rest += 1;
                }
            }
            Err(e) => warnings.push(format!("The REST API didn't list the pages ({}); the sitemaps were used.", e.message)),
        }
    }
    let mut sitemaps = Vec::new();
    if from_rest == 0 {
        let maps = crate::sitemap::discover(client, max_pages, &is_page_sitemap, cancel);
        limited |= maps.limited;
        for u in &maps.urls {
            add(u, Role::Page, "sitemap", None, &mut out);
        }
        sitemaps = maps.sitemaps;
        if maps.urls.is_empty() {
            warnings.push("Neither the REST API nor a sitemap listed the pages: only the front page was found. Check that the site's REST API is on.".into());
        }
    }
    if examples.is_empty() {
        warnings.push("No example post was given: the post template can't be rebuilt or checked. Give the address of one post.".into());
    }
    for e in examples {
        // A path on the site ("/news/hello/") is that address on it.
        let e = &if e.starts_with('/') { format!("{}{e}", site.origin()) } else { e.clone() };
        if site.owns(e) {
            match out.get_mut(&site.path_of(e).unwrap_or_default()) {
                Some(existing) => warnings.push(format!("{e} is a page of the site, so it's rebuilt as a page, not as a post template ({:?}).", existing.0)),
                None => add(e, Role::Example, "example", None, &mut out),
            }
        } else {
            warnings.push(format!("{e} isn't on this site ({}), so it was left out.", site.home()));
        }
    }
    (out, sitemaps, limited, warnings)
}

/// List and label the pages and examples. `workers` pages are fetched at a time; `progress`
/// hears how far.
pub fn list(
    client: &Client,
    examples: &[String],
    max_pages: usize,
    workers: usize,
    cancel: &(dyn Fn() -> bool + Sync),
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Routes, ToolError> {
    let (found, sitemaps, limited, warnings) = candidates(client, examples, max_pages, cancel);
    let total = found.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(workers.clamp(1, 16)).build().map_err(|e| ToolError::internal(e.to_string()))?;
    let jobs: Vec<(String, Candidate)> = found.into_iter().collect();
    let results: Vec<Result<Route, (String, String)>> = pool.install(|| {
        use rayon::prelude::*;
        jobs.into_par_iter()
            .map(|(path, (url, role, sources, name))| {
                if cancel() {
                    return Err((url, "stopped".into()));
                }
                let r = client.get(&url);
                let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                progress(n, total);
                let f = r.map_err(|e| (url.clone(), e.message))?;
                if !(200..300).contains(&f.status) {
                    return Err((url, format!("answered {}", f.status)));
                }
                let classes = body_classes(&f.body);
                if classes.is_empty() {
                    return Err((url, "has no WordPress <body class>".into()));
                }
                let mut route = classify(url, path, role, sources, f.status, f.body, classes);
                route.name = name;
                Ok(route)
            })
            .collect()
    });
    if cancel() {
        return Err(ToolError::cancelled());
    }
    let mut ok = Vec::new();
    let mut failed = Vec::new();
    for r in results {
        match r {
            Ok(route) => ok.push(route),
            Err(f) => failed.push(f),
        }
    }
    let mut routes = finish(client.site.home(), ok, failed, warnings);
    routes.limited = limited;
    routes.sitemaps = sitemaps;
    Ok(routes)
}

fn classify(url: String, path: String, role: Role, sources: BTreeSet<String>, status: u16, html: String, classes: Vec<String>) -> Route {
    Route {
        title: title(&html),
        name: None,
        object_id: object_id(&classes),
        builder: builder_of(&classes, &html),
        template: template_of(&classes),
        status,
        url,
        path,
        role,
        sources: sources.into_iter().collect(),
        visual: true,
        body_classes: classes,
        snapshot: None,
        html,
    }
}

/// Sort the routes, count their templates, and say what's off about the examples: one that
/// isn't a post is rebuilt as a page; two of one post type keep only the first as the template.
pub fn finish(site: String, mut routes: Vec<Route>, failed: Vec<(String, String)>, mut warnings: Vec<String>) -> Routes {
    routes.sort_by(|a, b| (a.role, &a.path).cmp(&(b.role, &b.path)));
    let mut example_templates = BTreeSet::new();
    for r in routes.iter_mut().filter(|r| r.role == Role::Example) {
        if !r.template.starts_with("single-") {
            warnings.push(format!("{} looks like a {} rather than a post, so it's rebuilt as a page.", r.url, r.template));
            r.role = Role::Page;
        } else if !example_templates.insert(r.template.clone()) {
            warnings.push(format!("{} is a second example of {}; the first one is the template, this one is checked against it.", r.url, r.template));
        }
    }
    routes.sort_by(|a, b| (a.role, &a.path).cmp(&(b.role, &b.path)));
    let mut templates = BTreeMap::new();
    for r in &routes {
        *templates.entry(r.template.clone()).or_default() += 1;
    }
    Routes { site, routes, templates, limited: false, sitemaps: Vec::new(), failed, warnings }
}

impl Route {
    /// The page's own name: the REST API's title, else the first part of its `<title>`.
    pub fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| heading(&self.title))
    }
}

impl Routes {
    pub fn load(path: &std::path::Path) -> Option<Routes> {
        let bytes = build_wp_platform::fs::read_file_capped(path, 256 * 1024 * 1024).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), ToolError> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| ToolError::internal(e.to_string()))?;
        build_wp_platform::fs::write_atomic(path, &text)
    }

    /// Routes for one template, compared or all.
    pub fn of(&self, template: &str) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(move |r| r.template == template)
    }

    /// The routes rebuilt as React pages.
    pub fn pages(&self) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(|r| r.role == Role::Page)
    }

    /// The example posts: the first of each template is that template's model.
    pub fn examples(&self) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(|r| r.role == Role::Example)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn labels_routes_by_their_body_classes() {
        for (body, want) in [
            ("home page-template-default page page-id-2", "front-page"),
            ("home blog", "home"),
            ("blog", "home"),
            ("page-template-default page page-id-7", "page"),
            ("page-template page-template-templates page-template-landing page-template-templateslanding-php page page-id-9", "page-template-templateslanding"),
            ("post-template-default single single-post postid-1 single-format-standard", "single-post"),
            ("product-template-default single single-product postid-44 woocommerce", "single-product"),
            ("archive post-type-archive post-type-archive-product woocommerce-shop", "archive-product"),
            ("archive category category-news category-3", "category"),
            ("archive tag tag-red tag-5", "tag"),
            ("archive tax-product_cat term-shoes term-12", "taxonomy-product_cat"),
            ("archive author author-admin author-1", "author"),
            ("search search-results", "search"),
            ("error404", "404"),
            ("archive date", "date"),
        ] {
            assert_eq!(template_of(&classes(body)), want, "{body}");
        }
        assert_eq!(object_id(&classes("single single-post postid-15")), Some(15));
        assert_eq!(object_id(&classes("archive tax-product_cat term-shoes term-12")), Some(12));
    }

    #[test]
    fn reads_the_body_class_title_and_builder() {
        let html = r#"<html><head><title>About &#8211; Site</title></head><body class="page-template-default page page-id-2 elementor-default elementor-kit-5 elementor-page elementor-page-2" data-x="1"><div data-elementor-type="wp-page">"#;
        let c = body_classes(html);
        assert_eq!(c.first().map(String::as_str), Some("page-template-default"));
        assert_eq!(title(html), "About – Site");
        assert_eq!(builder_of(&c, html).as_deref(), Some("elementor"));
        assert_eq!(builder_of(&classes("single"), "<div class=\"wp-block-group\">").as_deref(), Some("gutenberg"));
    }

    fn route(path: &str, template: &str, role: Role) -> Route {
        Route {
            url: format!("http://localhost{path}"),
            path: path.into(),
            template: template.into(),
            role,
            status: 200,
            title: String::new(),
            name: None,
            object_id: None,
            builder: None,
            sources: vec![],
            visual: true,
            body_classes: vec![],
            snapshot: None,
            html: String::new(),
        }
    }

    #[test]
    fn examples_that_arent_posts_become_pages_and_one_template_per_type_is_kept() {
        let r = finish(
            "http://localhost/".into(),
            vec![
                route("/hello/", "single-post", Role::Example),
                route("/about/", "page", Role::Page),
                route("/second/", "single-post", Role::Example),
                route("/category/news/", "category", Role::Example),
                route("/", "front-page", Role::Page),
            ],
            vec![],
            vec![],
        );
        let paths: Vec<(&str, Role)> = r.routes.iter().map(|x| (x.path.as_str(), x.role)).collect();
        assert_eq!(
            paths,
            [("/", Role::Page), ("/about/", Role::Page), ("/category/news/", Role::Page), ("/hello/", Role::Example), ("/second/", Role::Example)]
        );
        assert_eq!(r.warnings.len(), 2, "{:?}", r.warnings);
        assert!(r.warnings[0].contains("rebuilt as a page"));
        assert!(r.warnings[1].contains("second example"));
        assert_eq!(r.templates.get("single-post"), Some(&2));
        assert!(r.routes.iter().all(|x| x.visual));
    }

    #[test]
    fn knows_page_sitemaps() {
        assert_eq!(snapshot_name("/"), "front-page.html");
        assert_eq!(snapshot_name("/about-us/team/"), "about-us-team.html");
        assert_eq!(heading("About Us – Demo Shop"), "About Us");
        assert_eq!(heading("Demo Shop"), "Demo Shop");
        assert!(is_page_sitemap("http://x/wp-sitemap-posts-page-1.xml"));
        assert!(is_page_sitemap("http://x/page-sitemap.xml"));
        assert!(!is_page_sitemap("http://x/wp-sitemap-posts-post-1.xml"));
        assert!(!is_page_sitemap("http://x/post-sitemap.xml"));
    }
}
