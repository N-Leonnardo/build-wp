//! Every route the running site answers, each labelled with the template WordPress rendered it
//! with. The label comes from the `<body>` classes WordPress prints (`single-product`,
//! `page-template-landing`, `tax-product_cat`…), so it holds whatever theme or page builder made
//! the page. Routes come from the sitemaps, the REST API (every viewable post, term and author)
//! and probes (front page, search, a missing page, a second archive page).

use crate::site::{Client, SiteUrl};
use build_wp_evidence::ToolError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Where the routes live in the output folder.
pub const FILE_NAME: &str = "routes.json";
/// Routes compared screenshot by screenshot for each template that isn't a page.
pub const SAMPLES_PER_TEMPLATE: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Route {
    /// The full address on the original site.
    pub url: String,
    /// Relative to the install, with its query (`/about/`, `/?s=x`).
    pub path: String,
    /// The template label (`front-page`, `page`, `page-template-landing`, `single-post`,
    /// `archive-product`, `taxonomy-product_cat`, `category`, `search`, `404`…).
    pub template: String,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub title: String,
    /// The post or term id WordPress printed in the body classes.
    #[serde(default)]
    pub object_id: Option<u64>,
    /// A page builder that laid the page out (`elementor`, `divi`, `wpbakery`, `beaver`, `oxygen`, `bricks`).
    #[serde(default)]
    pub builder: Option<String>,
    /// Where the route came from: `sitemap`, `rest`, `probe`.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Compared screenshot by screenshot (every page, plus samples of each other template).
    #[serde(default)]
    pub visual: bool,
    #[serde(default)]
    pub body_classes: Vec<String>,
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
        .map(|m| m.as_str().replace("&#8211;", "–").replace("&#8217;", "’").replace("&amp;", "&").replace("&#038;", "&").trim().to_string())
        .unwrap_or_default()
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

/// Path → (full address, where it was found).
type Candidates = BTreeMap<String, (String, BTreeSet<String>)>;

/// Where the routes come from, before they're fetched.
fn candidates(client: &Client, max_urls: usize, cancel: &dyn Fn() -> bool) -> (Candidates, Vec<String>, bool) {
    let site = &client.site;
    let mut out: Candidates = BTreeMap::new();
    let add = |url: &str, source: &str, out: &mut Candidates| {
        if let Some((url, path)) = normalise(site, url) {
            out.entry(path).or_insert_with(|| (url, BTreeSet::new())).1.insert(source.to_string());
        }
    };
    add(&site.home(), "probe", &mut out);
    let maps = crate::sitemap::discover(client, max_urls, cancel);
    for u in &maps.urls {
        add(u, "sitemap", &mut out);
    }
    let mut limited = maps.limited;
    // Every viewable post of every type, every used term, every author, from the REST API.
    if client.rest_root.is_some() {
        let types = client.get_json(&client.rest("wp/v2/types", &[])).map(|(v, _)| v).unwrap_or(Value::Null);
        for (slug, t) in types.as_object().into_iter().flatten() {
            if crate::content::SKIP_TYPES.contains(&slug.as_str()) {
                continue;
            }
            let Some(base) = t.get("rest_base").and_then(Value::as_str) else { continue };
            let ns = t.get("rest_namespace").and_then(Value::as_str).unwrap_or("wp/v2");
            // A type's archive isn't in WordPress's sitemaps.
            match t.get("has_archive") {
                Some(Value::String(a)) if !a.is_empty() => add(&site.at(&format!("/{}/", a.trim_matches('/'))), "probe", &mut out),
                Some(Value::Bool(true)) => add(&site.at(&format!("/{slug}/")), "probe", &mut out),
                _ => {}
            }
            let route = format!("{ns}/{base}");
            if let Ok(items) = client.collect(&route, &[("_fields", "link".into())], max_urls, cancel) {
                for link in items.iter().filter_map(|i| i.get("link").and_then(Value::as_str)) {
                    add(link, "rest", &mut out);
                }
            }
        }
        let taxes = client.get_json(&client.rest("wp/v2/taxonomies", &[])).map(|(v, _)| v).unwrap_or(Value::Null);
        for t in taxes.as_object().into_iter().flat_map(|m| m.values()) {
            let Some(base) = t.get("rest_base").and_then(Value::as_str) else { continue };
            let ns = t.get("rest_namespace").and_then(Value::as_str).unwrap_or("wp/v2");
            if let Ok(items) = client.collect(&format!("{ns}/{base}"), &[("_fields", "link,count".into()), ("hide_empty", "true".into())], max_urls, cancel) {
                for link in items.iter().filter_map(|i| i.get("link").and_then(Value::as_str)) {
                    add(link, "rest", &mut out);
                }
            }
        }
        if let Ok(users) = client.collect("wp/v2/users", &[("_fields", "link".into())], 500, cancel) {
            for link in users.iter().filter_map(|i| i.get("link").and_then(Value::as_str)) {
                add(link, "rest", &mut out);
            }
        }
    }
    add(&site.at("/?s=build-wp"), "probe", &mut out);
    add(&site.at("/build-wp-missing-page-probe/"), "probe", &mut out);
    if out.len() > max_urls {
        limited = true;
        let keep: BTreeSet<String> = out.keys().take(max_urls).cloned().collect();
        out.retain(|k, _| keep.contains(k));
    }
    (out, maps.sitemaps, limited)
}

/// List and label every route. `workers` pages are fetched at a time; `progress` hears how far.
pub fn list(
    client: &Client,
    max_urls: usize,
    workers: usize,
    cancel: &(dyn Fn() -> bool + Sync),
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Routes, ToolError> {
    let (found, sitemaps, limited) = candidates(client, max_urls, cancel);
    let total = found.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(workers.clamp(1, 16)).build().map_err(|e| ToolError::internal(e.to_string()))?;
    let jobs: Vec<(String, String, BTreeSet<String>)> = found.into_iter().map(|(path, (url, sources))| (path, url, sources)).collect();
    let results: Vec<Result<Route, (String, String)>> = pool.install(|| {
        use rayon::prelude::*;
        jobs.into_par_iter()
            .map(|(path, url, sources)| {
                if cancel() {
                    return Err((url, "stopped".into()));
                }
                let r = client.get(&url);
                let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                progress(n, total);
                let f = r.map_err(|e| (url.clone(), e.message))?;
                let classes = body_classes(&f.body);
                if classes.is_empty() && f.status != 404 {
                    return Err((url, format!("answered {} without a WordPress <body class>", f.status)));
                }
                // A redirect to another address is that address's route, listed on its own.
                if f.final_url.trim_end_matches('/') != url.trim_end_matches('/') && f.status != 404 && client.site.owns(&f.final_url) {
                    return Err((url, format!("redirects to {}", f.final_url)));
                }
                let template = if classes.is_empty() { "404".to_string() } else { template_of(&classes) };
                Ok(Route {
                    title: title(&f.body),
                    object_id: object_id(&classes),
                    builder: builder_of(&classes, &f.body),
                    status: f.status,
                    url,
                    path,
                    template,
                    sources: sources.into_iter().collect(),
                    visual: false,
                    body_classes: classes,
                })
            })
            .collect()
    });
    if cancel() {
        return Err(ToolError::cancelled());
    }
    let mut routes = Routes { site: client.site.home(), limited, sitemaps, ..Routes::default() };
    for r in results {
        match r {
            Ok(route) => routes.routes.push(route),
            Err(f) => routes.failed.push(f),
        }
    }
    // A 404 probe is one route, whatever its address.
    let mut seen_404 = false;
    routes.routes.retain(|r| {
        if r.template != "404" {
            return true;
        }
        let keep = !seen_404;
        seen_404 = true;
        keep
    });
    routes.routes.sort_by(|a, b| a.path.cmp(&b.path));
    pick_visual(&mut routes.routes);
    for r in &routes.routes {
        *routes.templates.entry(r.template.clone()).or_default() += 1;
    }
    Ok(routes)
}

/// Every page (front page, pages, page templates) is compared screenshot by screenshot; each other
/// template, a few of its routes (the shortest addresses first).
pub fn pick_visual(routes: &mut [Route]) {
    let mut per: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in routes.iter().enumerate() {
        per.entry(r.template.clone()).or_default().push(i);
    }
    for (template, mut idx) in per {
        let page = template == "front-page" || template == "page" || template.starts_with("page-template-");
        idx.sort_by_key(|&i| (routes[i].path.len(), routes[i].path.clone()));
        for (n, i) in idx.into_iter().enumerate() {
            routes[i].visual = page || n < SAMPLES_PER_TEMPLATE;
        }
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

    #[test]
    fn every_page_and_a_few_of_each_other_template_are_compared() {
        let mut rs: Vec<Route> = (0..6)
            .map(|i| Route {
                url: String::new(),
                path: format!("/post-{i}/"),
                template: "single-post".into(),
                status: 200,
                title: String::new(),
                object_id: None,
                builder: None,
                sources: vec![],
                visual: false,
                body_classes: vec![],
            })
            .chain((0..5).map(|i| Route {
                url: String::new(),
                path: format!("/page-{i}/"),
                template: "page".into(),
                status: 200,
                title: String::new(),
                object_id: None,
                builder: None,
                sources: vec![],
                visual: false,
                body_classes: vec![],
            }))
            .collect();
        pick_visual(&mut rs);
        assert_eq!(rs.iter().filter(|r| r.template == "single-post" && r.visual).count(), SAMPLES_PER_TEMPLATE);
        assert!(rs.iter().filter(|r| r.template == "page").all(|r| r.visual));
    }
}
