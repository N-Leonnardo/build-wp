//! `schema.json`: what the rebuilt site holds, for the generated server and the admin portal.
//! Post types (with their address pattern and custom fields), taxonomies, page templates and
//! their editable fields, forms, roles, menu locations and which features the site uses. Built
//! from the exported content, the routes and, when present, ACF's local JSON field groups.

use crate::routes::Routes;
use build_wp_evidence::ToolError;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// Where the schema lives (in the output folder's `content/`).
pub const FILE_NAME: &str = "schema.json";

fn read(dir: &Path, name: &str) -> Value {
    std::fs::read(dir.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr).and_then(|x| x.as_str().map(str::to_string).or_else(|| x.as_i64().map(|n| n.to_string())))
}

/// The admin field type for an ACF field type.
fn acf_type(t: &str) -> &'static str {
    match t {
        "textarea" => "textarea",
        "wysiwyg" => "richtext",
        "number" | "range" => "number",
        "email" => "email",
        "url" => "url",
        "image" => "image",
        "file" => "file",
        "gallery" => "gallery",
        "select" => "select",
        "checkbox" => "checkbox",
        "radio" | "button_group" => "radio",
        "true_false" => "boolean",
        "date_picker" | "date_time_picker" => "date",
        "color_picker" => "color",
        "link" => "link",
        "post_object" | "relationship" | "page_link" | "taxonomy" | "user" => "relation",
        "repeater" => "repeater",
        "group" => "group",
        "flexible_content" | "clone" | "google_map" => "json",
        _ => "text",
    }
}

fn acf_field(f: &Value) -> Option<Value> {
    let name = f.get("name").and_then(Value::as_str).filter(|n| !n.is_empty())?;
    let kind = acf_type(f.get("type").and_then(Value::as_str).unwrap_or("text"));
    let mut out = json!({"name": name, "label": f.get("label").and_then(Value::as_str).unwrap_or(name), "type": kind});
    if let Some(choices) = f.get("choices").and_then(Value::as_object) {
        out["options"] = json!(choices.keys().collect::<Vec<_>>());
    }
    if f.get("required").and_then(|r| r.as_bool().or_else(|| r.as_i64().map(|n| n != 0))).unwrap_or(false) {
        out["required"] = json!(true);
    }
    if let Some(subs) = f.get("sub_fields").and_then(Value::as_array) {
        out["fields"] = Value::Array(subs.iter().filter_map(acf_field).collect());
    }
    Some(out)
}

/// ACF local JSON field groups under the root's themes and plugins: (post type or page template,
/// fields).
pub fn acf_groups(root: &Path) -> Vec<(String, String, Vec<Value>)> {
    let mut out = Vec::new();
    let mut dirs = Vec::new();
    for base in ["wp-content/themes", "wp-content/plugins"] {
        for e in std::fs::read_dir(root.join(base)).into_iter().flatten().flatten() {
            let d = e.path().join("acf-json");
            if d.is_dir() {
                dirs.push(d);
            }
        }
    }
    for d in dirs {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.extension().is_some_and(|x| x == "json") {
                continue;
            }
            let Ok(bytes) = build_wp_platform::fs::read_file_capped(&p, 8 * 1024 * 1024) else { continue };
            let Ok(group) = serde_json::from_slice::<Value>(&bytes) else { continue };
            let fields: Vec<Value> = group.get("fields").and_then(Value::as_array).into_iter().flatten().filter_map(acf_field).collect();
            for rule in group.get("location").and_then(Value::as_array).into_iter().flatten().flat_map(|or| or.as_array().into_iter().flatten()) {
                let param = rule.get("param").and_then(Value::as_str).unwrap_or_default();
                let op = rule.get("operator").and_then(Value::as_str).unwrap_or("==");
                let value = rule.get("value").and_then(Value::as_str).unwrap_or_default();
                if op == "==" && matches!(param, "post_type" | "page_template") && !value.is_empty() {
                    out.push((param.to_string(), value.to_string(), fields.clone()));
                }
            }
        }
    }
    out
}

/// Meta WordPress itself registers on every post (not the site's own fields).
const CORE_META: &[&str] = &["footnotes"];

/// A field guessed from a value seen on items (REST `acf` / `meta`, or the database's meta).
fn guess_field(name: &str, v: &Value) -> Value {
    let kind = match v {
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Array(a) if a.iter().all(Value::is_number) => "relation",
        Value::Array(_) => "json",
        Value::Object(o) if o.contains_key("url") && o.contains_key("title") && o.contains_key("target") => "link",
        Value::Object(o) if o.contains_key("url") && (o.contains_key("sizes") || o.contains_key("mime_type")) => "image",
        Value::Object(_) => "json",
        Value::String(s) if s.contains('<') && s.contains('>') => "richtext",
        Value::String(s) if s.contains('\n') => "textarea",
        Value::String(s) if s.starts_with("http") || s.starts_with('/') && s.len() > 1 && !s.contains(' ') => "url",
        _ => "text",
    };
    json!({"name": name, "label": name.replace(['_', '-'], " "), "type": kind})
}

/// The address prefix of a type's items (`/product/`), and whether one prefix fits them all.
fn path_prefix(items: &[Value]) -> (String, bool) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for i in items {
        let (Some(link), Some(slug)) = (i.get("link").and_then(Value::as_str), i.get("slug").and_then(Value::as_str)) else { continue };
        let path = link.split(['?', '#']).next().unwrap_or_default();
        let trimmed = path.trim_end_matches('/');
        if let Some(prefix) = trimmed.strip_suffix(slug).filter(|p| p.ends_with('/')) {
            *counts.entry(prefix.to_string()).or_default() += 1;
        }
    }
    let total: usize = counts.values().sum();
    match counts.into_iter().max_by_key(|(_, n)| *n) {
        Some((p, n)) => (p, n == total),
        None => ("/".into(), false),
    }
}

/// WordPress's permalink structure, inferred from post addresses when the setting isn't known.
pub fn infer_structure(post_paths: &[&str]) -> String {
    let first = post_paths.iter().find(|p| !p.is_empty()).copied().unwrap_or("/%postname%/");
    let Some(dated) = pattern!(r"^/(?:(.+?)/)?\d{4}/\d{2}(/\d{2})?/[^/]+/?$") else { return "/%postname%/".into() };
    if first.starts_with("/?p=") {
        return String::new();
    }
    if let Some(c) = dated.captures(first) {
        let prefix = c.get(1).map(|m| format!("/{}", m.as_str())).unwrap_or_default();
        let day = if c.get(2).is_some() { "%day%/" } else { "" };
        return format!("{prefix}/%year%/%monthnum%/{day}%postname%/");
    }
    if let Some(n) = pattern!(r"^/(.+?)/\d+/?$").and_then(|re| re.captures(first)).and_then(|c| c.get(1)) {
        return format!("/{}/%post_id%", n.as_str());
    }
    let trailing = if first.ends_with('/') { "/" } else { "" };
    let segments: Vec<&str> = first.trim_matches('/').split('/').collect();
    if segments.len() > 1 {
        format!("/{}/%postname%{trailing}", segments.get(..segments.len() - 1).unwrap_or_default().join("/"))
    } else {
        format!("/%postname%{trailing}")
    }
}

/// Build the schema from the export in `content` (and the routes, and ACF JSON under `root`).
pub fn build(content: &Path, routes: Option<&Routes>, root: Option<&Path>) -> Result<Value, ToolError> {
    let site = read(content, "site.json");
    let settings = read(content, "settings.json");
    let options = read(content, "db/options.json");
    let types = read(content, "types.json");
    let taxonomies = read(content, "taxonomies.json");
    let postmeta = read(content, "db/postmeta.json");
    let acf = root.map(acf_groups).unwrap_or_default();

    let mut out_types = Vec::new();
    let mut post_paths: Vec<String> = Vec::new();
    for (slug, t) in types.as_object().into_iter().flatten() {
        if crate::content::SKIP_TYPES.contains(&slug.as_str()) {
            continue;
        }
        let items = read(content, &format!("posts/{slug}.json"));
        let items = items.as_array().cloned().unwrap_or_default();
        if slug == "post" {
            post_paths = items.iter().filter_map(|i| i.get("link").and_then(Value::as_str).map(str::to_string)).take(20).collect();
        }
        let hierarchical = t.get("hierarchical").and_then(Value::as_bool).unwrap_or(false);
        let (prefix, uniform) = path_prefix(&items);
        // Fields: ACF JSON first, else what the items carry.
        let mut fields: BTreeMap<String, Value> = BTreeMap::new();
        for (param, value, fs) in &acf {
            if param == "post_type" && value == slug {
                for f in fs {
                    if let Some(n) = f.get("name").and_then(Value::as_str) {
                        fields.insert(n.to_string(), f.clone());
                    }
                }
            }
        }
        if fields.is_empty() {
            for i in items.iter().take(50) {
                for source in ["acf", "meta"] {
                    for (k, v) in i.get(source).and_then(Value::as_object).into_iter().flatten() {
                        if !k.starts_with('_')
                            && !CORE_META.contains(&k.as_str())
                            && !v.is_null()
                            && !fields.contains_key(k)
                            && !(v.is_array() && v.as_array().is_some_and(Vec::is_empty))
                        {
                            fields.insert(k.clone(), guess_field(k, v));
                        }
                    }
                }
                let id = i.get("id").map(|v| v.to_string()).unwrap_or_default();
                for (k, v) in postmeta.get(&id).and_then(Value::as_object).into_iter().flatten() {
                    if !k.starts_with('_') && !CORE_META.contains(&k.as_str()) && !fields.contains_key(k) {
                        fields.insert(k.clone(), guess_field(k, v));
                    }
                }
            }
        }
        if slug == "product" {
            for (n, kind) in [
                ("price", "number"),
                ("regular_price", "number"),
                ("sale_price", "number"),
                ("sku", "text"),
                ("stock_status", "text"),
                ("gallery", "gallery"),
                ("attributes", "json"),
            ] {
                fields.entry(n.to_string()).or_insert_with(|| json!({"name": n, "label": n.replace('_', " "), "type": kind}));
            }
        }
        let supports: Vec<&str> = {
            let first = items.first();
            let mut s = vec!["title"];
            for (key, feature) in [
                ("content", "editor"),
                ("excerpt", "excerpt"),
                ("featured_media", "thumbnail"),
                ("comment_status", "comments"),
                ("author", "author"),
                ("parent", "page-attributes"),
                ("template", "templates"),
            ] {
                if first.is_none_or(|f| f.get(key).is_some()) {
                    s.push(feature);
                }
            }
            s
        };
        let has_archive = match t.get("has_archive") {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => !s.is_empty(),
            _ => slug == "post",
        };
        let archive_path = match t.get("has_archive") {
            Some(Value::String(s)) if !s.is_empty() => format!("/{}/", s.trim_matches('/')),
            _ if slug == "post" => text(&settings, "/page_for_posts").filter(|p| p != "0").map(|_| String::new()).unwrap_or_else(|| "/".into()),
            _ if has_archive && uniform && prefix != "/" => prefix.clone(),
            _ => String::new(),
        };
        out_types.push(json!({
            "slug": slug,
            "label": t.get("name").and_then(Value::as_str).unwrap_or(slug),
            "singular": t.pointer("/labels/singular_name").and_then(Value::as_str).or_else(|| t.get("name").and_then(Value::as_str)).unwrap_or(slug),
            "hierarchical": hierarchical,
            "hasArchive": has_archive,
            "archivePath": archive_path,
            "pathPrefix": if hierarchical && slug == "page" { "/".to_string() } else { prefix },
            "uniformPaths": uniform,
            "taxonomies": t.get("taxonomies").cloned().unwrap_or_else(|| json!([])),
            "supports": supports,
            "fields": fields.into_values().collect::<Vec<_>>(),
            "count": items.len(),
        }));
    }

    let mut out_tax = Vec::new();
    for (slug, t) in taxonomies.as_object().into_iter().flatten() {
        let terms = read(content, &format!("terms/{slug}.json"));
        let terms = terms.as_array().cloned().unwrap_or_default();
        if terms.is_empty() && !content.join(format!("terms/{slug}.json")).is_file() {
            continue;
        }
        let (prefix, _) = path_prefix(&terms);
        out_tax.push(json!({
            "slug": slug,
            "label": t.get("name").and_then(Value::as_str).unwrap_or(slug),
            "singular": t.pointer("/labels/singular_name").and_then(Value::as_str).unwrap_or(slug),
            "hierarchical": t.get("hierarchical").and_then(Value::as_bool).unwrap_or(false),
            "types": t.get("types").cloned().unwrap_or_else(|| json!([])),
            "pathPrefix": prefix,
            "count": terms.len(),
        }));
    }

    // Page templates: every one the routes saw, plus what ACF attaches to them.
    let mut page_templates = Map::new();
    page_templates.insert("default".into(), json!({"label": "Default template", "fields": []}));
    let mut templates = Map::new();
    let mut builders: Vec<String> = Vec::new();
    if let Some(r) = routes {
        for (t, n) in &r.templates {
            templates.insert(t.clone(), json!(n));
            if let Some(name) = t.strip_prefix("page-template-") {
                page_templates.insert(name.to_string(), json!({"label": name.replace(['-', '_'], " "), "fields": []}));
            }
        }
        builders = r.routes.iter().filter_map(|x| x.builder.clone()).filter(|b| b != "gutenberg").collect();
        builders.sort();
        builders.dedup();
    }
    for (param, value, fs) in &acf {
        if param == "page_template" {
            let key = value.trim_end_matches(".php").replace('/', "");
            page_templates.insert(key, json!({"label": value, "fields": fs}));
        }
    }

    let plugins: Vec<String> =
        site.get("plugins_detected").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let forms = read(content, "forms.json");
    let comments = read(content, "comments.json");
    let members = ["paid-memberships-pro", "memberpress", "wp-members", "ultimate-member"].iter().any(|p| plugins.iter().any(|x| x == p))
        || text(&options, "/users_can_register").as_deref() == Some("1");
    let structure = text(&options, "/permalink_structure").unwrap_or_else(|| infer_structure(&post_paths.iter().map(String::as_str).collect::<Vec<_>>()));
    let front_id = text(&settings, "/page_on_front")
        .or_else(|| text(&options, "/page_on_front"))
        .or_else(|| routes.and_then(|r| r.of("front-page").find_map(|x| x.object_id)).map(|n| n.to_string()))
        .filter(|s| s != "0");
    let show_on_front = text(&settings, "/show_on_front")
        .or_else(|| text(&options, "/show_on_front"))
        .unwrap_or_else(|| if front_id.is_some() { "page".into() } else { "posts".into() });
    let menus = read(content, "menus.json");

    Ok(json!({
        "version": 1,
        "site": {
            "title": text(&settings, "/title").or_else(|| text(&site, "/name")).unwrap_or_default(),
            "tagline": text(&settings, "/description").or_else(|| text(&site, "/description")).unwrap_or_default(),
            "permalinkStructure": structure,
            "showOnFront": show_on_front,
            "pageOnFront": front_id,
            "pageForPosts": text(&settings, "/page_for_posts").or_else(|| text(&options, "/page_for_posts")).filter(|s| s != "0"),
            "postsPerPage": text(&settings, "/posts_per_page").or_else(|| text(&options, "/posts_per_page")).and_then(|s| s.parse::<u32>().ok()).unwrap_or(10),
            "categoryBase": text(&options, "/category_base").filter(|s| !s.is_empty()).unwrap_or_else(|| "category".into()),
            "tagBase": text(&options, "/tag_base").filter(|s| !s.is_empty()).unwrap_or_else(|| "tag".into()),
            "logo": text(&site, "/site_logo").filter(|s| !s.is_empty() && s != "0"),
            "icon": text(&site, "/site_icon_url").filter(|s| !s.is_empty()),
        },
        "types": out_types,
        "taxonomies": out_tax,
        "pageTemplates": page_templates,
        "templates": templates,
        "forms": forms.as_array().cloned().unwrap_or_default().into_iter().map(|f| json!({"id": f.get("id"), "slug": f.get("slug"), "title": f.get("title"), "plugin": f.get("plugin"), "fields": f.get("fields")})).collect::<Vec<_>>(),
        "roles": ["admin", "editor", "author", "member"],
        "menuLocations": menus.get("locations").cloned().unwrap_or(Value::Null),
        "features": {
            "comments": comments.as_array().is_some_and(|c| !c.is_empty()),
            "members": members,
            "catalog": plugins.iter().any(|p| p == "woocommerce"),
            "forms": forms.as_array().is_some_and(|f| !f.is_empty()),
            "builders": builders,
            "plugins": plugins,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_the_permalink_structure() {
        assert_eq!(infer_structure(&["/2024/05/hello/"]), "/%year%/%monthnum%/%postname%/");
        assert_eq!(infer_structure(&["/2024/05/21/hello/"]), "/%year%/%monthnum%/%day%/%postname%/");
        assert_eq!(infer_structure(&["/blog/2024/05/hello/"]), "/blog/%year%/%monthnum%/%postname%/");
        assert_eq!(infer_structure(&["/archives/12"]), "/archives/%post_id%");
        assert_eq!(infer_structure(&["/hello/"]), "/%postname%/");
        assert_eq!(infer_structure(&["/news/hello/"]), "/news/%postname%/");
        assert_eq!(infer_structure(&["/?p=4"]), "");
    }

    #[test]
    fn builds_types_fields_and_templates_from_an_export() {
        let tmp = tempfile::tempdir().unwrap();
        let c = tmp.path();
        let w = |name: &str, v: Value| {
            std::fs::create_dir_all(c.join(name).parent().unwrap()).unwrap();
            std::fs::write(c.join(name), serde_json::to_vec(&v).unwrap()).unwrap();
        };
        w("site.json", json!({"name": "Shop", "description": "Things", "plugins_detected": ["woocommerce", "contact-form-7"]}));
        w(
            "types.json",
            json!({
                "post": {"name": "Posts", "slug": "post", "hierarchical": false, "rest_base": "posts", "taxonomies": ["category", "post_tag"]},
                "page": {"name": "Pages", "slug": "page", "hierarchical": true, "rest_base": "pages", "taxonomies": []},
                "event": {"name": "Events", "slug": "event", "hierarchical": false, "has_archive": "events", "rest_base": "event", "taxonomies": ["venue"]},
                "attachment": {"name": "Media", "rest_base": "media"}
            }),
        );
        w("taxonomies.json", json!({"venue": {"name": "Venues", "slug": "venue", "hierarchical": true, "types": ["event"], "rest_base": "venue"}}));
        w("posts/post.json", json!([{"id": 1, "slug": "hello", "link": "/2024/05/hello/", "content": {}, "excerpt": {}, "featured_media": 0}]));
        w("posts/page.json", json!([{"id": 2, "slug": "about", "link": "/about/", "parent": 0, "template": ""}]));
        w(
            "posts/event.json",
            json!([
                {"id": 5, "slug": "launch", "link": "/event/launch/", "acf": {"starts": "2024-06-01", "venue_map": {"lat": 1}, "lead": "<p>x</p>"}},
                {"id": 6, "slug": "party", "link": "/event/party/", "acf": {"starts": "2024-07-01"}}
            ]),
        );
        w("terms/venue.json", json!([{"id": 9, "slug": "hall", "link": "/venue/hall/"}]));
        w("forms.json", json!([{"plugin": "contact-form-7", "id": 3, "title": "Contact", "fields": [{"name": "your-email", "type": "email"}]}]));
        w("comments.json", json!([{"id": 1}]));
        let routes = Routes { templates: [("front-page".to_string(), 1), ("page-template-landing".to_string(), 2)].into_iter().collect(), ..Routes::default() };
        let s = build(c, Some(&routes), None).unwrap();
        let types = s["types"].as_array().unwrap();
        assert_eq!(types.len(), 3, "attachment is skipped");
        let event = types.iter().find(|t| t["slug"] == "event").unwrap();
        assert_eq!(event["pathPrefix"], "/event/");
        assert_eq!(event["archivePath"], "/events/");
        let fields: Vec<&str> = event["fields"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
        assert_eq!(fields, ["lead", "starts", "venue_map"]);
        assert_eq!(event["fields"][0]["type"], "richtext");
        assert_eq!(s["site"]["permalinkStructure"], "/%year%/%monthnum%/%postname%/");
        assert_eq!(s["taxonomies"][0]["pathPrefix"], "/venue/");
        assert!(s["pageTemplates"].get("landing").is_some());
        assert_eq!(s["features"]["catalog"], true);
        assert_eq!(s["features"]["forms"], true);
        assert_eq!(s["features"]["comments"], true);
        assert_eq!(s["site"]["title"], "Shop");
    }
}
