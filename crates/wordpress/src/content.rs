//! The content export: everything the rebuilt site shows, read from the running site's REST API
//! into `content/` in the output folder, where the generated server's seed script loads it into
//! MongoDB. An Application Password adds what's private (drafts, menus, settings, widgets, form
//! definitions); the optional MySQL fallback adds what REST never exposes. The site's own address
//! is removed from every value, so links and images point at the rebuilt site.

use crate::site::Client;
use build_wp_evidence::{ErrorCode, ToolError};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Post types that aren't site content.
pub const SKIP_TYPES: &[&str] = &[
    "attachment",
    "nav_menu_item",
    "wp_block",
    "wp_template",
    "wp_template_part",
    "wp_navigation",
    "wp_global_styles",
    "wp_font_family",
    "wp_font_face",
    "revision",
    "custom_css",
    "customize_changeset",
    "oembed_cache",
    "user_request",
    "wp_pattern",
    "elementor_library",
    "e-landing-page",
    "shop_order",
    "shop_coupon",
    "shop_order_refund",
    "wpcf7_contact_form",
    "wpforms",
    "acf-field-group",
    "acf-field",
    "product_variation",
];

/// Taxonomies that aren't site content.
const SKIP_TAXONOMIES: &[&str] = &[
    "nav_menu",
    "wp_pattern_category",
    "wp_theme",
    "wp_template_part_area",
    "link_category",
    "post_format",
    "product_type",
    "product_visibility",
    "product_shipping_class",
];

/// Which items are exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Every item of every type (posts, pages, custom types).
    All,
    /// Only these items, by post type and id: the example posts each template is built from.
    /// Pages are left out (they're rebuilt as React pages); terms, menus, forms and settings
    /// still come along.
    Examples(Vec<(String, u64)>),
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Most items read from one collection.
    pub max_items: usize,
    pub scope: Scope,
    /// Copy the media files from wp-content/uploads into the server's uploads folder.
    pub copy_uploads: bool,
    /// The WordPress root (for copying uploads and the database fallback).
    pub root: Option<PathBuf>,
    /// Use the MySQL fallback.
    pub use_db: bool,
    /// Overrides wp-config's DB_HOST for the fallback.
    pub db_host: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options { max_items: 100_000, scope: Scope::All, copy_uploads: true, root: None, use_db: false, db_host: None }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub authenticated: bool,
    pub counts: BTreeMap<String, usize>,
    pub files: Vec<String>,
    pub gaps: Vec<String>,
    pub plugins_detected: Vec<String>,
    pub uploads_copied: usize,
    pub uploads_missing: usize,
    pub db: Option<BTreeMap<String, usize>>,
}

/// Plugins recognised by the REST namespaces they add.
pub fn plugins_from_namespaces(namespaces: &[String]) -> Vec<String> {
    let known = [
        ("wc/", "woocommerce"),
        ("contact-form-7/", "contact-form-7"),
        ("gf/", "gravity-forms"),
        ("wpforms/", "wpforms"),
        ("elementor/", "elementor"),
        ("acf/", "advanced-custom-fields"),
        ("yoast/", "yoast-seo"),
        ("rankmath/", "rank-math"),
        ("jetpack/", "jetpack"),
        ("pmpro/", "paid-memberships-pro"),
        ("mepr/", "memberpress"),
        ("wp-members/", "wp-members"),
        ("um/", "ultimate-member"),
        ("ninja-forms", "ninja-forms"),
        ("frm/", "formidable"),
        ("forminator/", "forminator"),
        ("wpml/", "wpml"),
        ("pll/", "polylang"),
        ("tribe/events", "the-events-calendar"),
        ("divi/", "divi"),
        ("et/", "divi"),
        ("bricks/", "bricks"),
        ("fl-builder", "beaver-builder"),
    ];
    let mut out: Vec<String> = known.iter().filter(|(ns, _)| namespaces.iter().any(|n| n.starts_with(ns))).map(|(_, p)| (*p).to_string()).collect();
    out.sort();
    out.dedup();
    out
}

/// Replace the site's absolute addresses with root-relative ones in every string.
pub struct Rebase {
    needles: Vec<(String, String)>,
}

impl Rebase {
    pub fn new(site: &crate::site::SiteUrl) -> Rebase {
        let mut needles = Vec::new();
        for scheme in ["https://", "http://", "//"] {
            let full = format!("{scheme}{}{}", site.authority, site.base);
            needles.push((full.replace('/', "\\/"), String::new()));
            needles.push((full, String::new()));
        }
        // Longest first, so `https://` wins over `//`.
        needles.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
        Rebase { needles }
    }

    pub fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for (from, to) in &self.needles {
            if out.contains(from.as_str()) {
                out = out.replace(from.as_str(), to);
            }
        }
        out
    }

    pub fn value(&self, v: &mut Value) {
        match v {
            Value::String(s) => {
                if self.needles.iter().any(|(n, _)| s.contains(n.as_str())) {
                    *s = self.text(s);
                    if s.is_empty() {
                        s.push('/');
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| self.value(x)),
            Value::Object(o) => o.values_mut().for_each(|x| self.value(x)),
            _ => {}
        }
    }
}

/// Remove what the rebuilt site never needs from a REST item (`_links`, `guid`, private fields).
fn tidy(mut v: Value) -> Value {
    if let Value::Object(o) = &mut v {
        for k in ["_links", "_embedded", "guid", "password", "permalink_template", "generated_slug", "author_email", "author_ip", "author_user_agent"] {
            o.remove(k);
        }
    }
    v
}

/// Contact Form 7 form tags (`[email* your-email]`) as fields.
pub fn cf7_fields(form: &str) -> Vec<Value> {
    let Some(tag) = pattern!(r#"\[([a-z_]+)(\*?)\s+([A-Za-z0-9_-]+)([^\]]*)\]"#) else { return Vec::new() };
    let Some(quoted) = pattern!(r#""([^"]*)""#) else { return Vec::new() };
    tag.captures_iter(form)
        .filter_map(|c| {
            let kind = c.get(1)?.as_str();
            if matches!(kind, "submit" | "response" | "recaptcha" | "hidden" | "group") {
                return None;
            }
            let name = c.get(3)?.as_str();
            let rest = c.get(4).map_or("", |m| m.as_str());
            let options: Vec<String> = quoted.captures_iter(rest).filter_map(|q| q.get(1)).map(|m| m.as_str().to_string()).collect();
            Some(json!({
                "name": name,
                "type": match kind { "tel" => "tel", "email" => "email", "url" => "url", "number" => "number", "date" => "date", "textarea" => "textarea", "select" => "select", "checkbox" => "checkbox", "radio" => "radio", "acceptance" => "acceptance", "file" => "file", _ => "text" },
                "label": humanise(name),
                "required": c.get(2).is_some_and(|m| m.as_str() == "*") || kind == "acceptance",
                "options": options,
            }))
        })
        .collect()
}

fn humanise(name: &str) -> String {
    let words: Vec<String> = name.trim_start_matches("your-").split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w.to_string()).collect();
    let mut s = words.join(" ");
    if let Some(first) = s.get(..1) {
        s = format!("{}{}", first.to_uppercase(), s.get(1..).unwrap_or_default());
    }
    s
}

/// Gravity Forms fields as fields.
fn gravity_fields(fields: &Value) -> Vec<Value> {
    fields
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let id = f.get("id")?;
            let kind = f.get("type").and_then(Value::as_str).unwrap_or("text");
            if matches!(kind, "html" | "section" | "page" | "captcha") {
                return None;
            }
            let options: Vec<String> = f.get("choices").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("value").and_then(Value::as_str)).map(str::to_string).collect();
            Some(json!({
                "name": format!("input_{id}"),
                "type": match kind { "phone" => "tel", "website" => "url", "email" => "email", "number" => "number", "date" => "date", "textarea" => "textarea", "select" => "select", "checkbox" => "checkbox", "radio" => "radio", "consent" => "acceptance", "fileupload" => "file", _ => "text" },
                "label": f.get("label").and_then(Value::as_str).unwrap_or_default(),
                "required": f.get("isRequired").and_then(Value::as_bool).unwrap_or(false),
                "options": options,
            }))
        })
        .collect()
}

/// A path under wp-content/uploads from one of the site's media addresses, refused when it would
/// leave the folder.
pub fn upload_rel(site: &crate::site::SiteUrl, url: &str) -> Option<PathBuf> {
    let path = if url.starts_with('/') { url.to_string() } else { site.path_of(url)? };
    let rest = path.split(['?', '#']).next()?.strip_prefix("/wp-content/uploads/")?;
    let rel = PathBuf::from(rest);
    rel.components().all(|c| matches!(c, Component::Normal(_))).then_some(rel).filter(|r| !r.as_os_str().is_empty())
}

/// What one export writes, kept as it goes.
struct Writer<'a> {
    dir: &'a Path,
    rebase: Rebase,
    report: Report,
}

impl Writer<'_> {
    fn save(&mut self, name: &str, mut v: Value) -> Result<(), ToolError> {
        self.rebase.value(&mut v);
        let text = serde_json::to_vec_pretty(&v).map_err(|e| ToolError::internal(e.to_string()))?;
        build_wp_platform::write_atomic(&self.dir.join(name), &text)?;
        self.report.files.push(name.to_string());
        Ok(())
    }

    fn count(&mut self, key: &str, n: usize) {
        self.report.counts.insert(key.to_string(), n);
    }

    fn gap(&mut self, g: impl Into<String>) {
        self.report.gaps.push(g.into());
    }
}

/// Export the site into `dir` (the output folder's `content/`); media files go to `uploads`.
pub fn export(
    client: &mut Client,
    dir: &Path,
    uploads: &Path,
    opts: &Options,
    cancel: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str),
) -> Result<Report, ToolError> {
    let (_, index) = match &client.rest_root {
        Some(r) => {
            let r = r.clone();
            client.get_json(&r).map(|(v, _)| (r, v))?
        }
        None => client.discover_rest()?,
    };
    let site = client.site.clone();
    let auth = client.authenticated();
    let mut w = Writer { dir, rebase: Rebase::new(&site), report: Report { authenticated: auth, ..Report::default() } };
    let max = opts.max_items;
    let namespaces: Vec<String> =
        index.get("namespaces").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    w.report.plugins_detected = plugins_from_namespaces(&namespaces);
    let mut site_info = Map::new();
    for k in ["name", "description", "url", "home", "gmt_offset", "timezone_string", "site_logo", "site_icon", "site_icon_url"] {
        if let Some(v) = index.get(k) {
            site_info.insert(k.into(), v.clone());
        }
    }
    site_info.insert("namespaces".into(), json!(namespaces));
    site_info.insert("plugins_detected".into(), json!(w.report.plugins_detected));
    site_info.insert("original_url".into(), json!(site.home()));
    w.save("site.json", Value::Object(site_info))?;
    let ctx = if auth { "edit" } else { "view" };
    let check = |cancel: &(dyn Fn() -> bool + Sync)| if cancel() { Err(ToolError::cancelled()) } else { Ok(()) };

    // Settings (only with a login).
    progress("settings");
    if auth {
        match client.get_json(&client.rest("wp/v2/settings", &[])) {
            Ok((v, _)) => w.save("settings.json", v)?,
            Err(e) => w.gap(format!("settings: {}", e.message)),
        }
    } else {
        w.gap("settings: the site's settings (front page, posts page, posts per page) need an Application Password; they're read from the pages instead.");
    }

    // Post types and taxonomies.
    progress("post types");
    let types = client
        .get_json(&client.rest("wp/v2/types", &[("context", ctx.into())]))
        .map(|(v, _)| v)
        .or_else(|_| client.get_json(&client.rest("wp/v2/types", &[])).map(|(v, _)| v))?;
    let taxonomies = client
        .get_json(&client.rest("wp/v2/taxonomies", &[("context", ctx.into())]))
        .map(|(v, _)| v)
        .or_else(|_| client.get_json(&client.rest("wp/v2/taxonomies", &[])).map(|(v, _)| v))?;
    w.save("types.json", types.clone())?;
    w.save("taxonomies.json", taxonomies.clone())?;

    // The items of every content type (or only the examples).
    let statuses = if auth { "publish,future,draft,pending,private" } else { "publish" };
    let mut total_items = 0;
    let mut exported_ids: Vec<u64> = Vec::new();
    let mut featured: Vec<u64> = Vec::new();
    for (slug, t) in types.as_object().into_iter().flatten() {
        check(cancel)?;
        if SKIP_TYPES.contains(&slug.as_str()) {
            continue;
        }
        let wanted: Option<Vec<u64>> = match &opts.scope {
            Scope::All => None,
            Scope::Examples(list) => Some(list.iter().filter(|(t, _)| t == slug).map(|(_, id)| *id).collect()),
        };
        if wanted.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let Some(base) = t.get("rest_base").and_then(Value::as_str) else { continue };
        let ns = t.get("rest_namespace").and_then(Value::as_str).unwrap_or("wp/v2");
        progress(&format!("{slug} items"));
        let items = match &wanted {
            Some(ids) => ids
                .iter()
                .map(|id| client.get_json(&client.rest(&format!("{ns}/{base}/{id}"), &[("context", ctx.into())])).map(|(v, _)| v))
                .collect::<Result<Vec<_>, _>>(),
            None => {
                let mut q = vec![("context", ctx.to_string()), ("orderby", "id".into()), ("order", "asc".into())];
                if auth {
                    q.push(("status", statuses.into()));
                }
                client.collect(&format!("{ns}/{base}"), &q, max, cancel).or_else(|e| {
                    if auth && e.code == ErrorCode::ProgramFailed {
                        client.collect(&format!("{ns}/{base}"), &[("context", ctx.into())], max, cancel)
                    } else {
                        Err(e)
                    }
                })
            }
        };
        match items {
            Ok(items) => {
                total_items += items.len();
                exported_ids.extend(items.iter().filter_map(|i| i.get("id").and_then(Value::as_u64)));
                featured.extend(items.iter().filter_map(|i| i.get("featured_media").and_then(Value::as_u64)).filter(|id| *id > 0));
                w.count(&format!("posts/{slug}"), items.len());
                w.save(&format!("posts/{slug}.json"), Value::Array(items.into_iter().map(tidy).collect()))?;
            }
            Err(e) => w.gap(format!("{slug}: {}", e.message)),
        }
    }
    w.count("items", total_items);
    let examples_only = matches!(opts.scope, Scope::Examples(_));
    let ids_list = |ids: &[u64]| ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");

    // Terms.
    for (slug, t) in taxonomies.as_object().into_iter().flatten() {
        check(cancel)?;
        if SKIP_TAXONOMIES.contains(&slug.as_str()) {
            continue;
        }
        let Some(base) = t.get("rest_base").and_then(Value::as_str) else { continue };
        let ns = t.get("rest_namespace").and_then(Value::as_str).unwrap_or("wp/v2");
        progress(&format!("{slug} terms"));
        match client.collect(&format!("{ns}/{base}"), &[("context", ctx.into())], max, cancel) {
            Ok(items) => {
                w.count(&format!("terms/{slug}"), items.len());
                w.save(&format!("terms/{slug}.json"), Value::Array(items.into_iter().map(tidy).collect()))?;
            }
            Err(e) => w.gap(format!("terms {slug}: {}", e.message)),
        }
    }

    // Media, and their files (for the examples: their featured images).
    progress("media");
    let media = if examples_only {
        if featured.is_empty() {
            Ok(Vec::new())
        } else {
            client.collect("wp/v2/media", &[("context", ctx.into()), ("include", ids_list(&featured))], max, cancel)
        }
    } else {
        client.collect("wp/v2/media", &[("context", ctx.into())], max, cancel)
    };
    let media = media.unwrap_or_else(|e| {
        w.gap(format!("media: {}", e.message));
        Vec::new()
    });
    w.count("media", media.len());
    if opts.copy_uploads
        && let Some(root) = &opts.root
    {
        let from = root.join("wp-content/uploads");
        let mut rels: Vec<PathBuf> = Vec::new();
        for m in &media {
            if let Some(u) = m.get("source_url").and_then(Value::as_str).and_then(|u| upload_rel(&site, u)) {
                rels.push(u);
            }
            for size in m.pointer("/media_details/sizes").and_then(Value::as_object).into_iter().flat_map(|s| s.values()) {
                if let Some(u) = size.get("source_url").and_then(Value::as_str).and_then(|u| upload_rel(&site, u)) {
                    rels.push(u);
                }
            }
        }
        rels.sort();
        rels.dedup();
        for rel in rels {
            check(cancel)?;
            let src = from.join(&rel);
            let dst = uploads.join(&rel);
            if dst.is_file() {
                w.report.uploads_copied += 1;
                continue;
            }
            let copied = src.is_file()
                && dst.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok())
                && std::fs::symlink_metadata(&src).is_ok_and(|m| m.file_type().is_file())
                && std::fs::copy(&src, &dst).is_ok();
            if copied {
                w.report.uploads_copied += 1;
            } else {
                w.report.uploads_missing += 1;
            }
        }
    }
    w.save("media.json", Value::Array(media.into_iter().map(tidy).collect()))?;

    // Menus (WordPress 5.9+, with a login).
    progress("menus");
    if auth {
        let menus = client.collect("wp/v2/menus", &[("context", "edit".into())], 1000, cancel);
        let items = client.collect("wp/v2/menu-items", &[("context", "edit".into())], max, cancel);
        let locations = client.get_json(&client.rest("wp/v2/menu-locations", &[("context", "edit".into())])).map(|(v, _)| v);
        match (menus, items) {
            (Ok(m), Ok(i)) => {
                w.count("menus", m.len());
                w.count("menu_items", i.len());
                w.save("menus.json", json!({"menus": m.into_iter().map(tidy).collect::<Vec<_>>(), "items": i.into_iter().map(tidy).collect::<Vec<_>>(), "locations": locations.unwrap_or(Value::Null)}))?;
            }
            (Err(e), _) | (_, Err(e)) => w.gap(format!("menus: {}", e.message)),
        }
        // Widgets and sidebars (WordPress 5.8+).
        let sidebars = client.collect("wp/v2/sidebars", &[("context", "edit".into())], 200, cancel);
        let widgets = client.collect("wp/v2/widgets", &[("context", "edit".into())], 5000, cancel);
        if let (Ok(s), Ok(wd)) = (sidebars, widgets) {
            w.count("widgets", wd.len());
            w.save("widgets.json", json!({"sidebars": s.into_iter().map(tidy).collect::<Vec<_>>(), "widgets": wd.into_iter().map(tidy).collect::<Vec<_>>()}))?;
        }
    } else {
        w.gap("menus: menus and widgets need an Application Password (or the database fallback); the header and footer links are read from the pages instead.");
    }

    // Comments (public ones; author emails are never exported), of the examples only when that's the scope.
    progress("comments");
    let mut comment_query = vec![("_fields", "id,post,parent,author_name,author_url,date,date_gmt,content,status,type,link".to_string())];
    if examples_only {
        comment_query.push(("post", ids_list(&exported_ids)));
    }
    let comments = if examples_only && exported_ids.is_empty() { Ok(Vec::new()) } else { client.collect("wp/v2/comments", &comment_query, max, cancel) };
    match comments {
        Ok(c) => {
            w.count("comments", c.len());
            w.save("comments.json", Value::Array(c))?;
        }
        Err(e) => w.gap(format!("comments: {}", e.message)),
    }

    // Authors (names only; the rebuilt site starts with its own users).
    match client.collect("wp/v2/users", &[("_fields", "id,name,slug,description,link,avatar_urls".into())], 2000, cancel) {
        Ok(u) => {
            w.count("authors", u.len());
            w.save("authors.json", Value::Array(u))?;
        }
        Err(e) => w.gap(format!("authors: {}", e.message)),
    }

    // Forms.
    progress("forms");
    let mut forms = Vec::new();
    if namespaces.iter().any(|n| n.starts_with("contact-form-7/")) {
        match client.collect("contact-form-7/v1/contact-forms", &[], 500, cancel) {
            Ok(list) => {
                for f in list {
                    let id = f.get("id").cloned().unwrap_or(Value::Null);
                    let detail = client.get_json(&client.rest(&format!("contact-form-7/v1/contact-forms/{id}"), &[])).map(|(v, _)| v).unwrap_or(Value::Null);
                    let template = detail.pointer("/properties/form").and_then(Value::as_str).unwrap_or_default();
                    forms.push(json!({"plugin": "contact-form-7", "id": id, "slug": f.get("slug"), "title": f.get("title"), "fields": cf7_fields(template), "template": template}));
                }
            }
            Err(e) => w.gap(format!("Contact Form 7 forms: {}", e.message)),
        }
    }
    if namespaces.iter().any(|n| n.starts_with("gf/")) {
        match client.get_json(&client.rest("gf/v2/forms", &[])) {
            Ok((list, _)) => {
                for (id, f) in list.as_object().into_iter().flatten() {
                    let detail = client.get_json(&client.rest(&format!("gf/v2/forms/{id}"), &[])).map(|(v, _)| v).unwrap_or(Value::Null);
                    forms.push(json!({"plugin": "gravity-forms", "id": id, "title": f.get("title"), "fields": gravity_fields(detail.get("fields").unwrap_or(&Value::Null))}));
                }
            }
            Err(e) => w.gap(format!("Gravity Forms: {}", e.message)),
        }
    }
    w.count("forms", forms.len());
    w.save("forms.json", Value::Array(forms))?;

    // WooCommerce's public Store API: prices, images, attributes and stock, as shown (whole exports only).
    if !examples_only && namespaces.iter().any(|n| n == "wc/store/v1" || n == "wc/store") {
        progress("products");
        let route = if namespaces.iter().any(|n| n == "wc/store/v1") { "wc/store/v1/products" } else { "wc/store/products" };
        match client.collect(route, &[], max, cancel) {
            Ok(p) => {
                w.count("store_products", p.len());
                w.save("store-products.json", Value::Array(p))?;
            }
            Err(e) => w.gap(format!("WooCommerce products: {}", e.message)),
        }
        match client.collect(&format!("{}/categories", route.trim_end_matches("/products")), &[], max, cancel) {
            Ok(c) => w.save("store-categories.json", Value::Array(c))?,
            Err(e) => w.gap(format!("WooCommerce categories: {}", e.message)),
        }
    }

    // The database fallback.
    if opts.use_db
        && let Some(root) = &opts.root
    {
        progress("database");
        let result = crate::config::WpConfig::load(root).and_then(|cfg| crate::db::Db::open(&cfg, opts.db_host.as_deref())).and_then(|db| {
            db.ping()?;
            crate::db::export(&db, &dir.join("db"), || false)
        });
        match result {
            Ok(counts) => {
                for f in ["db/options.json", "db/postmeta.json", "db/menus.json", "db/forms.json"] {
                    if let Ok(bytes) = std::fs::read(dir.join(f))
                        && let Ok(mut v) = serde_json::from_slice::<Value>(&bytes)
                    {
                        w.save(f, std::mem::take(&mut v))?;
                    }
                }
                w.report.db = Some(counts);
            }
            Err(e) => w.gap(format!("database fallback: {}", e.message)),
        }
    }

    let manifest = json!({
        "site": site.home(),
        "authenticated": auth,
        "counts": w.report.counts,
        "files": w.report.files,
        "gaps": w.report.gaps,
        "plugins_detected": w.report.plugins_detected,
        "uploads_copied": w.report.uploads_copied,
        "uploads_missing": w.report.uploads_missing,
        "exported_at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    });
    w.save("manifest.json", manifest)?;
    Ok(w.report)
}

/// Whether any of `secrets` appears in a file under `dir` (text files up to 64 MB). Returns the
/// relative paths that do; the values themselves are never returned.
pub fn files_containing(dir: &Path, secrets: &[String]) -> Vec<String> {
    let needles: Vec<&str> = secrets.iter().map(String::as_str).filter(|s| s.len() >= 6).collect();
    let mut hits = Vec::new();
    if needles.is_empty() {
        return hits;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            if meta.is_dir() {
                if p.file_name().is_some_and(|n| n == "node_modules" || n == ".git") {
                    continue;
                }
                stack.push(p);
            } else if meta.is_file()
                && meta.len() <= 64 * 1024 * 1024
                && let Ok(bytes) = std::fs::read(&p)
            {
                let text = String::from_utf8_lossy(&bytes);
                if needles.iter().any(|n| text.contains(n)) {
                    hits.push(p.strip_prefix(dir).map(crate::root::slash_path).unwrap_or_default());
                }
            }
        }
    }
    hits.sort();
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site::SiteUrl;

    #[test]
    fn rebases_every_form_of_the_site_address() {
        let site = SiteUrl::parse("http://localhost:8080").unwrap();
        let r = Rebase::new(&site);
        let mut v = json!({
            "link": "http://localhost:8080/about/",
            "home": "http://localhost:8080",
            "html": "<img src=\"http://localhost:8080/wp-content/uploads/a.jpg\"><a href=\"https://localhost:8080/x\">",
            "elementor": "{\"url\":\"http:\\/\\/localhost:8080\\/wp-content\\/uploads\\/b.png\"}",
            "other": "https://example.com/keep",
        });
        r.value(&mut v);
        assert_eq!(v["link"], "/about/");
        assert_eq!(v["home"], "/");
        assert_eq!(v["html"], "<img src=\"/wp-content/uploads/a.jpg\"><a href=\"/x\">");
        assert_eq!(v["elementor"], "{\"url\":\"\\/wp-content\\/uploads\\/b.png\"}");
        assert_eq!(v["other"], "https://example.com/keep");
    }

    #[test]
    fn upload_paths_never_leave_the_uploads_folder() {
        let site = SiteUrl::parse("http://localhost:8080").unwrap();
        assert_eq!(upload_rel(&site, "http://localhost:8080/wp-content/uploads/2024/05/a.jpg"), Some(PathBuf::from("2024/05/a.jpg")));
        assert_eq!(upload_rel(&site, "/wp-content/uploads/b.png?ver=2"), Some(PathBuf::from("b.png")));
        assert_eq!(upload_rel(&site, "http://localhost:8080/wp-content/uploads/../../wp-config.php"), None);
        assert_eq!(upload_rel(&site, "http://evil.example/wp-content/uploads/a.jpg"), None);
        assert_eq!(upload_rel(&site, "http://localhost:8080/wp-content/themes/x.png"), None);
    }

    #[test]
    fn reads_contact_form_7_tags() {
        let f = cf7_fields(
            r#"<label> Your name [text* your-name autocomplete:name] </label> [email* your-email] [select topic "Sales" "Support"] [textarea your-message] [acceptance terms] [submit "Send"]"#,
        );
        let names: Vec<&str> = f.iter().filter_map(|x| x["name"].as_str()).collect();
        assert_eq!(names, ["your-name", "your-email", "topic", "your-message", "terms"]);
        assert_eq!(f[0]["required"], true);
        assert_eq!(f[0]["label"], "Name");
        assert_eq!(f[2]["options"], json!(["Sales", "Support"]));
        assert_eq!(f[3]["type"], "textarea");
        assert_eq!(f[4]["required"], true);
    }

    #[test]
    fn knows_plugins_by_their_namespaces() {
        let ns: Vec<String> = ["wp/v2", "wc/store/v1", "contact-form-7/v1", "elementor/v1", "yoast/v1"].iter().map(|s| s.to_string()).collect();
        assert_eq!(plugins_from_namespaces(&ns), ["contact-form-7", "elementor", "woocommerce", "yoast-seo"]);
    }

    #[test]
    fn finds_secrets_left_in_an_output_folder() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("server")).unwrap();
        std::fs::write(tmp.path().join("server/.env"), "DB=supersecretpw").unwrap();
        std::fs::write(tmp.path().join("ok.txt"), "nothing here").unwrap();
        assert_eq!(files_containing(tmp.path(), &["supersecretpw".into()]), ["server/.env"]);
        assert!(files_containing(tmp.path(), &["short".into()]).is_empty());
    }
}
