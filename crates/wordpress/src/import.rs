//! Offline Build WP v1 / legacy JSON import. Validation precedes all project writes.
//! The retained source is sanitised, self-contained, and can be reapplied after study.

use build_wp_evidence::ToolError;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ITEMS: usize = 100_000;
const MAX_NODES: usize = 500_000;
const SETTINGS: &[&str] = &[
    "title",
    "description",
    "show_on_front",
    "page_on_front",
    "page_for_posts",
    "posts_per_page",
    "permalink_structure",
    "category_base",
    "tag_base",
    "timezone_string",
    "date_format",
    "time_format",
    "start_of_week",
    "comment_moderation",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportSummary {
    pub posts: usize,
    pub pages: usize,
    pub media: usize,
    pub terms: usize,
    pub users: usize,
    pub acf_fields: usize,
    pub warnings: Vec<String>,
}

struct Prepared {
    source: Value,
    files: BTreeMap<String, Value>,
    summary: ImportSummary,
    uploads: BTreeSet<String>,
}

fn bad(message: &str) -> ToolError {
    ToolError::invalid(message)
        .with_remediation("Export again using Build WP Site Exporter v1, or correct the indicated JSON shape. No project data was changed.")
}

fn io_error() -> ToolError {
    ToolError::invalid("Couldn't stage or save the import.")
        .with_remediation("Check free disk space, folder permissions and that no other process is importing into this project. Retry with the retained source.")
}

fn sensitive(key: &str) -> bool {
    let k = key.to_ascii_lowercase().replace(['_', '-', '.', ' '], "");
    [
        "password",
        "passwd",
        "secret",
        "token",
        "session",
        "cookie",
        "credential",
        "privatekey",
        "apikey",
        "authkey",
        "salt",
        "activationkey",
        "nonce",
        "smtp",
        "authorization",
    ]
    .iter()
    .any(|s| k.contains(s))
        || k == "userpass"
        || k == "pass"
}

fn identifier(s: &str) -> Result<&str, ToolError> {
    if s.is_empty() || s.len() > 80 || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return Err(bad("A post type, taxonomy or REST base is not a safe identifier."));
    }
    Ok(s)
}

fn id(v: &Value) -> Result<u64, ToolError> {
    v.as_u64().filter(|n| *n > 0 && *n <= 9_007_199_254_740_991).ok_or_else(|| bad("Every record needs a positive, safe integer id."))
}

fn text(v: &Value) -> Result<String, ToolError> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Object(o) => o
            .get("raw")
            .or_else(|| o.get("rendered"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| bad("A title/content value must be text or a raw/rendered text object.")),
        _ => Err(bad("A title/content value has the wrong type.")),
    }
}

fn object(v: &Value) -> Result<&Map<String, Value>, ToolError> {
    v.as_object().ok_or_else(|| bad("Expected a JSON object."))
}

fn list<'a>(v: &'a Value, key: &str) -> Result<&'a [Value], ToolError> {
    match v.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) if a.len() <= MAX_ITEMS => Ok(a),
        _ => Err(bad("A record collection must be an array of at most 100,000 records.")),
    }
}

/// A relative uploads file, never a URL, drive, traversal, percent-encoded separator or symlink.
fn upload_path(s: &str) -> Result<String, ToolError> {
    if s.is_empty()
        || s.len() > 1024
        || s.contains(['\\', ':', '\0', '?', '#', '%'])
        || s.starts_with('/')
        || s.split('/').any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(bad("An uploads path contains traversal, encoded separators or an absolute path."));
    }
    Ok(s.to_string())
}

fn clean(v: &mut Value, depth: usize, nodes: &mut usize, removed: &mut bool, uploads: &mut BTreeSet<String>) -> Result<(), ToolError> {
    *nodes += 1;
    if depth > 40 || *nodes > MAX_NODES {
        return Err(bad("The export exceeds the 40-level / 500,000-value safety bound."));
    }
    match v {
        Value::Object(o) => {
            let before = o.len();
            o.retain(|k, _| !sensitive(k));
            *removed |= before != o.len();
            // Legacy ACF sometimes contains an entire WP_Post represented as an object.
            if o.contains_key("ID") && o.contains_key("post_title") {
                let post_id = id(o.get("ID").unwrap_or(&Value::Null))?;
                let title = text(o.get("post_title").unwrap_or(&Value::Null))?;
                *o = Map::from_iter([("id".into(), json!(post_id)), ("title".into(), json!(title)), ("post_title".into(), json!(title))]);
            }
            for value in o.values_mut() {
                clean(value, depth + 1, nodes, removed, uploads)?;
            }
        }
        Value::Array(a) => {
            for value in a {
                clean(value, depth + 1, nodes, removed, uploads)?;
            }
        }
        Value::String(s) if s.contains("/wp-content/uploads/") => {
            static UPLOAD: std::sync::LazyLock<Option<regex::Regex>> =
                std::sync::LazyLock::new(|| regex::Regex::new(r#"(?:(?:https?:)?//[^\s\"'<>]+)?/wp-content/uploads/([^\s\"'<>?#)]+)"#).ok());
            let re = UPLOAD.as_ref().ok_or_else(|| bad("The uploads path matcher is unavailable."))?;
            for captures in re.captures_iter(s) {
                let relative = upload_path(captures.get(1).map(|m| m.as_str()).unwrap_or_default())?;
                uploads.insert(relative);
            }
            *s = re.replace_all(s, "/wp-content/uploads/$1").into_owned();
        }
        _ => {}
    }
    Ok(())
}

fn title_map(v: &Value, path: &str, map: &mut Map<String, Value>) {
    match v {
        Value::Object(o) => {
            for (key, value) in o {
                let pointer = format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
                let name = key.to_ascii_lowercase();
                if ["title", "headline", "name"].iter().any(|s| name.contains(s)) {
                    map.entry(pointer.clone()).or_insert_with(|| value.clone());
                }
                title_map(value, &pointer, map);
            }
        }
        Value::Array(a) => {
            for (n, value) in a.iter().enumerate() {
                title_map(value, &format!("{path}/{n}"), map);
            }
        }
        _ => {}
    }
}

fn fields_count(v: &Value) -> usize {
    match v {
        Value::Object(o) => usize::from(o.contains_key("name") && o.contains_key("type")) + o.values().map(fields_count).sum::<usize>(),
        Value::Array(a) => a.iter().map(fields_count).sum(),
        _ => 0,
    }
}

fn normalise_post(mut item: Value) -> Result<Value, ToolError> {
    let o = item.as_object_mut().ok_or_else(|| bad("Each post must be an object."))?;
    id(o.get("id").unwrap_or(&Value::Null))?;
    let kind = o.get("type").and_then(Value::as_str).ok_or_else(|| bad("Each post needs a string type."))?;
    identifier(kind)?;
    let canonical = text(o.get("post_title").or_else(|| o.get("title")).ok_or_else(|| bad("A post is missing its canonical title."))?)?;
    o.insert("post_title".into(), json!(canonical));
    o.insert("title".into(), json!({"raw": canonical, "rendered": canonical}));
    for (from, to) in [("url", "link"), ("parent_id", "parent")] {
        if !o.contains_key(to)
            && let Some(v) = o.get(from).cloned()
        {
            o.insert(to.into(), v);
        }
    }
    for key in ["slug", "status", "link", "template", "date", "modified", "comment_status"] {
        if o.get(key).is_some_and(|v| !v.is_string()) {
            return Err(bad("A post text property has the wrong type."));
        }
    }
    for key in ["author", "parent", "featured_media", "menu_order"] {
        if o.get(key).is_some_and(|v| v.as_u64().is_none()) {
            return Err(bad("A post relationship/order must be a nonnegative integer."));
        }
    }
    for key in ["acf", "acf_raw", "meta", "title_map"] {
        if o.get(key).is_some_and(|v| !v.is_object() && v != &json!([])) {
            return Err(bad("ACF, metadata and title maps must be objects."));
        }
        if o.get(key) == Some(&json!([])) {
            o.insert(key.into(), json!({}));
        }
    }
    if o.get("terms") == Some(&json!([])) {
        o.insert("terms".into(), json!({}));
    }
    for key in ["content", "excerpt"] {
        if let Some(v) = o.get(key) {
            text(v)?;
        }
        if let Some(Value::Object(value)) = o.get(key) {
            for name in ["raw", "rendered"] {
                if value.get(name).is_some_and(|v| !v.is_string()) {
                    return Err(bad("A raw/rendered content property must be text."));
                }
            }
        }
    }
    let mut titles = o.get("title_map").and_then(Value::as_object).cloned().unwrap_or_default();
    title_map(o.get("acf").unwrap_or(&Value::Null), "/acf", &mut titles);
    o.insert("title_map".into(), Value::Object(titles));
    if !o.contains_key("featured_media") {
        let featured = o.get("featured_image").and_then(|v| v.get("id")).cloned().unwrap_or(json!(0));
        if featured.as_u64().is_none() {
            return Err(bad("A featured image id has the wrong type."));
        }
        o.insert("featured_media".into(), featured);
    }
    Ok(item)
}

fn prepare(path: &Path) -> Result<Prepared, ToolError> {
    let bytes = build_wp_platform::fs::read_file_capped(path, MAX_BYTES).map_err(|_| bad("Cannot read the JSON export, or it exceeds 64 MiB."))?;
    let mut source: Value = serde_json::from_slice(&bytes).map_err(|_| bad("The export is not valid bounded JSON."))?;
    object(&source)?;
    let legacy = source.get("format").is_none() && source.get("version").is_none();
    if !legacy && (source.get("format").and_then(Value::as_str) != Some("build-wp") || source.get("version").and_then(Value::as_u64) != Some(1)) {
        return Err(bad("Unsupported export contract; expected format build-wp, version 1."));
    }
    object(source.get("site").ok_or_else(|| bad("The export needs a site object."))?)?;
    if source.get("posts").is_none() {
        return Err(bad("The export needs a posts array."));
    }
    let mut total = 0usize;
    for key in ["posts", "media", "terms", "users", "acf_fields"] {
        total = total.saturating_add(list(&source, key)?.len());
    }
    if total > MAX_ITEMS {
        return Err(bad("The export exceeds 100,000 records."));
    }
    let mut uploads = BTreeSet::new();
    let mut removed = false;
    clean(&mut source, 0, &mut 0, &mut removed, &mut uploads)?;
    let mut summary = ImportSummary::default();
    if legacy {
        summary.warnings.push("Legacy export: missing collections and ACF definitions cannot be recovered; re-export using plugin v1.".into());
    }
    if removed {
        summary.warnings.push("Secret-like keys were removed from the imported source and normalized data.".into());
    }
    // Drop unknown top-level sections, especially legacy arbitrary options and user records.
    if let Some(o) = source.as_object_mut() {
        o.retain(|k, _| {
            ["site", "posts", "media", "terms", "users", "types", "taxonomies", "settings", "menus", "acf_fields", "warnings"].contains(&k.as_str())
        });
        o.insert("format".into(), json!("build-wp"));
        o.insert("version".into(), json!(1));
    }
    let mut files = BTreeMap::new();
    let mut types = match source.get("types") {
        None => Map::new(),
        Some(v) => object(v)?.clone(),
    };
    let mut taxes = match source.get("taxonomies") {
        None => Map::new(),
        Some(v) => object(v)?.clone(),
    };
    for (key, value) in types.iter().chain(taxes.iter()) {
        identifier(key)?;
        object(value)?;
        if let Some(base) = value.get("rest_base") {
            identifier(base.as_str().ok_or_else(|| bad("REST base must be text."))?)?;
        }
        for field in ["taxonomies", "types"] {
            if let Some(v) = value.get(field) {
                for item in v.as_array().ok_or_else(|| bad("Type/taxonomy relationships must be arrays."))? {
                    identifier(item.as_str().ok_or_else(|| bad("A type/taxonomy relationship must be text."))?)?;
                }
            }
        }
    }
    let mut posts: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut terms: BTreeMap<String, BTreeMap<u64, Value>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::new();
    let mut postmeta = Map::new();
    let mut media = list(&source, "media")?.to_vec();
    for entry in list(&source, "posts")? {
        let mut item = normalise_post(entry.clone())?;
        let number = id(&item["id"])?;
        if !seen.insert(number) {
            return Err(bad("Duplicate post id in export."));
        }
        let kind = item["type"].as_str().unwrap_or_default().to_string();
        if kind == "attachment" {
            media.push(item);
            continue;
        }
        if kind == "page" {
            summary.pages += 1;
        } else {
            summary.posts += 1;
        }
        let mut post_taxes = BTreeSet::new();
        if let Some(relationships) = item.get("terms").cloned() {
            for (tax, entries) in object(&relationships)? {
                identifier(tax)?;
                let entries = entries.as_array().ok_or_else(|| bad("Post terms must be arrays of ids or term objects."))?;
                let mut ids = Vec::new();
                for term in entries {
                    let term_id = if term.is_object() { id(&term["id"])? } else { id(term)? };
                    ids.push(json!(term_id));
                    if term.is_object() {
                        terms.entry(tax.clone()).or_default().insert(term_id, term.clone());
                    }
                }
                let base = taxes.get(tax).and_then(|v| v.get("rest_base")).and_then(Value::as_str).unwrap_or(tax);
                // Never let a custom taxonomy named title/content/acf overwrite canonical fields.
                if [
                    "id",
                    "type",
                    "title",
                    "post_title",
                    "content",
                    "excerpt",
                    "acf",
                    "acf_raw",
                    "title_map",
                    "meta",
                    "status",
                    "slug",
                    "link",
                    "author",
                    "parent",
                    "terms",
                    "date",
                    "modified",
                    "featured_media",
                    "menu_order",
                    "template",
                ]
                .contains(&base)
                {
                    return Err(bad("A taxonomy REST base conflicts with a canonical post property."));
                }
                item[base] = Value::Array(ids);
                post_taxes.insert(tax.clone());
                let definition = taxes.entry(tax.clone()).or_insert_with(|| json!({"name": tax, "rest_base": tax, "types": []}));
                if definition.get("types").is_none() {
                    definition["types"] = json!([]);
                }
                let type_list = definition.get_mut("types").and_then(Value::as_array_mut).ok_or_else(|| bad("A taxonomy's types must be an array."))?;
                if !type_list.contains(&json!(kind)) {
                    type_list.push(json!(kind));
                }
            }
        }
        let definition = types.entry(kind.clone()).or_insert_with(|| json!({"name": kind, "hierarchical": kind == "page", "taxonomies": []}));
        let taxlist = definition.get_mut("taxonomies");
        if let Some(taxlist) = taxlist {
            let array = taxlist.as_array_mut().ok_or_else(|| bad("A type's taxonomies must be an array."))?;
            for tax in post_taxes {
                if !array.contains(&json!(tax)) {
                    array.push(json!(tax));
                }
            }
        } else {
            definition["taxonomies"] = json!(post_taxes);
        }
        let status = item.get("status").and_then(Value::as_str).unwrap_or("draft");
        if !["publish", "draft", "pending", "private", "future", "trash"].contains(&status) {
            summary.warnings.push("A custom post status is retained in JSON; the current server seed maps unsupported statuses to draft.".into());
        }
        // Existing seed copies public meta into fields. Reserve one namespace for lossless data.
        let mut meta = item.get("meta").and_then(Value::as_object).cloned().unwrap_or_default();
        meta.insert(
            "build_wp_import".into(),
            json!({"post_title": item["post_title"], "title_map": item["title_map"], "acf_raw": item.get("acf_raw"), "terms": item.get("terms")}),
        );
        postmeta.insert(number.to_string(), Value::Object(meta));
        normalized.push(item.clone());
        posts.entry(kind).or_default().push(item);
    }
    for term in list(&source, "terms")? {
        object(term)?;
        let number = id(&term["id"])?;
        let tax = identifier(term.get("taxonomy").and_then(Value::as_str).ok_or_else(|| bad("Each term needs a taxonomy."))?)?;
        text(term.get("name").ok_or_else(|| bad("Each term needs a name."))?)?;
        if terms.entry(tax.into()).or_default().insert(number, term.clone()).is_some_and(|old| old != *term) {
            return Err(bad("Conflicting duplicate taxonomy term."));
        }
        taxes.entry(tax).or_insert_with(|| json!({"name": tax, "rest_base": tax, "types": []}));
    }
    for entries in terms.values() {
        for term in entries.values() {
            text(term.get("name").ok_or_else(|| bad("Each term needs a name."))?)?;
            for key in ["slug", "description", "link"] {
                if term.get(key).is_some_and(|v| !v.is_string()) {
                    return Err(bad("A taxonomy term text property has the wrong type."));
                }
            }
            if term.get("parent").is_some_and(|v| v.as_u64().is_none()) {
                return Err(bad("A term parent must be a nonnegative integer."));
            }
            for key in ["acf", "acf_raw"] {
                if term.get(key).is_some_and(|v| !v.is_object() && v != &json!([])) {
                    return Err(bad("Term ACF must be an object."));
                }
            }
        }
    }
    for (kind, items) in &mut posts {
        items.sort_by_key(|v| v["id"].as_u64());
        files.insert(format!("posts/{kind}.json"), json!(items));
    }
    for kind in types.keys() {
        files.entry(format!("posts/{kind}.json")).or_insert(json!([]));
    }
    for (tax, entries) in &terms {
        summary.terms += entries.len();
        files.insert(format!("terms/{tax}.json"), json!(entries.values().collect::<Vec<_>>()));
    }
    for tax in taxes.keys() {
        files.entry(format!("terms/{tax}.json")).or_insert(json!([]));
    }
    let mut seen_media = BTreeSet::new();
    for item in &mut media {
        object(item)?;
        if !seen_media.insert(id(&item["id"])?) {
            return Err(bad("Duplicate media id."));
        }
        if item.get("source_url").is_none() {
            item["source_url"] = item.get("url").cloned().unwrap_or(json!(""));
        }
        if item.get("mime_type").is_none() {
            item["mime_type"] = item.get("mime").cloned().unwrap_or(json!(""));
        }
        for key in ["source_url", "mime_type", "alt_text"] {
            if item.get(key).is_some_and(|v| !v.is_string()) {
                return Err(bad("A media text property has the wrong type."));
            }
        }
        if item.get("media_details") == Some(&json!([])) {
            // PHP encodes an attachment without metadata as an empty list.
            item["media_details"] = json!({});
        }
        // SVG plugins store the uploads-relative file with one leading slash.
        if let Some(file) = item.pointer_mut("/media_details/file")
            && let Some(relative) = file.as_str().and_then(|s| s.strip_prefix('/')).map(str::to_string)
        {
            *file = json!(relative);
        }
        if let Some(details) = item.get("media_details") {
            object(details)?;
            if let Some(file) = details.get("file") {
                uploads.insert(upload_path(file.as_str().ok_or_else(|| bad("Media file must be text."))?)?);
            }
            if let Some(sizes) = details.get("sizes") {
                if !sizes.is_object() && sizes != &json!([]) {
                    return Err(bad("Media sizes must be an object."));
                }
                for size in sizes.as_object().into_iter().flatten().map(|(_, v)| v) {
                    object(size)?;
                    for key in ["source_url", "file"] {
                        if size.get(key).is_some_and(|v| !v.is_string()) {
                            return Err(bad("A media size path must be text."));
                        }
                    }
                }
            }
        }
        if let Some(title) = item.get("post_title").or_else(|| item.get("title")) {
            item["title"] = json!(text(title)?);
        }
        if item["source_url"].as_str().unwrap_or_default().is_empty() {
            summary.warnings.push("A media record has no source URL and will be skipped by the seed; re-export its attachment.".into());
        }
    }
    media.sort_by_key(|v| v["id"].as_u64());
    summary.media = media.len();
    let mut authors = Vec::new();
    let mut seen_users = BTreeSet::new();
    for user in list(&source, "users")? {
        object(user)?;
        let number = id(&user["id"])?;
        if !seen_users.insert(number) {
            return Err(bad("Duplicate author id."));
        }
        let name = text(user.get("name").ok_or_else(|| bad("Each author needs a display name."))?)?;
        let slug = user.get("slug").and_then(Value::as_str).unwrap_or_default();
        authors.push(json!({"id": number, "name": name, "slug": slug, "acf": user.get("acf"), "acf_raw": user.get("acf_raw")}));
    }
    authors.sort_by_key(|v| v["id"].as_u64());
    summary.users = authors.len();
    let mut settings = Map::new();
    if let Some(v) = source.get("settings") {
        for (key, value) in object(v)? {
            if SETTINGS.contains(&key.as_str()) {
                if !value.is_string() && !value.is_number() && !value.is_boolean() && !value.is_null() {
                    return Err(bad("A setting has the wrong type."));
                }
                settings.insert(key.clone(), value.clone());
            }
        }
    }
    let groups = list(&source, "acf_fields")?;
    for group in groups {
        object(group)?;
        if let Some(fields) = group.get("fields")
            && !fields.is_array()
        {
            return Err(bad("ACF group fields must be an array."));
        }
    }
    summary.acf_fields = fields_count(&json!(groups));
    let menus = source.get("menus").cloned().unwrap_or_else(|| json!({"menus": [], "items": [], "locations": {}}));
    object(&menus)?;
    list(&menus, "menus")?;
    list(&menus, "items")?;
    if let Some(locations) = menus.get("locations") {
        object(locations)?;
    }
    for menu in list(&menus, "menus")? {
        object(menu)?;
        id(&menu["id"])?;
        text(menu.get("name").ok_or_else(|| bad("A menu needs a name."))?)?;
    }
    for menu in list(&menus, "items")? {
        object(menu)?;
        id(&menu["id"])?;
        if let Some(title) = menu.get("title") {
            text(title)?;
        }
        if let Some(url) = menu.get("url")
            && !url.is_string()
        {
            return Err(bad("A menu URL must be text."));
        }
        if let Some(ids) = menu.get("menus") {
            for menu_id in ids.as_array().ok_or_else(|| bad("Menu memberships must be an array."))? {
                id(menu_id)?;
            }
        }
    }
    if total.saturating_add(list(&menus, "menus")?.len()).saturating_add(list(&menus, "items")?.len()) > MAX_ITEMS {
        return Err(bad("The export, including menus, exceeds 100,000 records."));
    }
    summary.warnings.extend([
        "Import is offline. Copy wp-content/uploads into the WordPress root and pass root when applying; missing media remains a local URL, never silently downloaded.".into(),
        "Authors are attribution only; WordPress logins are not migrated. Create new accounts in the admin portal.".into(),
        "Raw ACF, title maps and relationships are retained; plugin runtime behavior, comments and option-page ACF require explicit migration.".into(),
    ]);
    if groups
        .iter()
        .any(|g| g.get("location").and_then(Value::as_array).is_some_and(|ors| ors.iter().any(|rules| rules.as_array().is_none_or(|a| a.len() != 1))))
    {
        summary.warnings.push("Conditional/compound ACF locations are retained in acf-fields.json but cannot be represented by the current admin schema; map those fields manually.".into());
    }
    if types.keys().any(|kind| crate::content::SKIP_TYPES.contains(&kind.as_str())) {
        summary.warnings.push("Some exported internal/plugin post types are retained in JSON but the current schema/seed skips them. Add explicit schema support before loading those types.".into());
    }
    if source.get("posts").and_then(Value::as_array).is_some_and(|a| a.iter().any(|p| p.get("attachments").is_some())) {
        summary.warnings.push("Legacy per-post attachment lists do not carry full media metadata; re-export v1 to recover all media.".into());
    }
    files.insert("site.json".into(), source["site"].clone());
    files.insert("types.json".into(), json!(types));
    files.insert("taxonomies.json".into(), json!(taxes));
    files.insert("settings.json".into(), json!(settings));
    files.insert("db/options.json".into(), json!(settings));
    files.insert("db/postmeta.json".into(), json!(postmeta));
    files.insert("media.json".into(), json!(media));
    files.insert("authors.json".into(), json!(authors));
    files.insert("acf-fields.json".into(), json!(groups));
    files.insert("menus.json".into(), menus);
    source["posts"] = json!(normalized);
    source["media"] = files["media.json"].clone();
    source["users"] = files["authors.json"].clone();
    source["settings"] = json!(settings);
    source["types"] = json!(types);
    source["taxonomies"] = json!(taxes);
    // Keep a small, explicit site identity rather than retaining unknown site option blobs.
    if let Some(site) = source.get_mut("site").and_then(Value::as_object_mut) {
        site.retain(|key, _| ["name", "description", "url", "language", "generated_at"].contains(&key.as_str()));
        if site.values().any(|v| !v.is_string()) {
            return Err(bad("Site identity properties must be text."));
        }
    }
    files.insert("site.json".into(), source["site"].clone());
    // Do not retain arbitrary user-controlled warning text (could contain credentials).
    source["warnings"] = json!([]);
    summary.warnings.sort();
    summary.warnings.dedup();
    Ok(Prepared { source, files, summary, uploads })
}

/// Validate without writing or accessing the network.
pub fn preview(path: &Path) -> Result<ImportSummary, ToolError> {
    Ok(prepare(path)?.summary)
}

fn no_symlinks(path: &Path) -> Result<(), ToolError> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(bad("A project path contains parent traversal."));
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(bad("Import paths must not traverse symlinks.")),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(io_error()),
        }
    }
    Ok(())
}

fn write_json(path: &Path, value: &Value) -> Result<(), ToolError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| io_error())?;
    }
    let data = serde_json::to_vec_pretty(value).map_err(|_| io_error())?;
    std::fs::write(path, data).map_err(|_| io_error())
}

fn copy_tree(from: &Path, to: &Path, depth: usize, entries: &mut usize, bytes: &mut u64) -> Result<(), ToolError> {
    if !from.exists() {
        return Ok(());
    }
    if depth > 12 {
        return Err(bad("Existing content has too many directory levels to stage safely."));
    }
    std::fs::create_dir_all(to).map_err(|_| io_error())?;
    for entry in std::fs::read_dir(from).map_err(|_| io_error())? {
        let entry = entry.map_err(|_| io_error())?;
        *entries += 1;
        if *entries > 10000 {
            return Err(bad("Existing content exceeds the 10,000-file staging bound."));
        }
        let meta = entry.file_type().map_err(|_| io_error())?;
        if meta.is_symlink() {
            return Err(bad("Existing content contains a symlink; import refused."));
        }
        if meta.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()), depth + 1, entries, bytes)?;
        } else if meta.is_file() {
            *bytes = bytes.saturating_add(entry.metadata().map_err(|_| io_error())?.len());
            if *bytes > 128 * 1024 * 1024 {
                return Err(bad("Existing content exceeds the 128 MiB staging bound."));
            }
            std::fs::copy(entry.path(), to.join(entry.file_name())).map_err(|_| io_error())?;
        } else {
            return Err(bad("Existing content contains a non-file entry."));
        }
    }
    Ok(())
}

fn schema_field(f: &Value) -> Option<Value> {
    let name = f.get("name")?.as_str().filter(|n| !n.is_empty())?;
    let kind = match f.get("type").and_then(Value::as_str).unwrap_or("text") {
        "wysiwyg" => "richtext",
        "true_false" => "boolean",
        "post_object" | "relationship" | "taxonomy" | "user" | "page_link" => "relation",
        "flexible_content" | "clone" | "google_map" => "json",
        "date_picker" | "date_time_picker" => "date",
        "color_picker" => "color",
        "button_group" => "radio",
        "range" => "number",
        other => other,
    };
    let mut out = json!({"name": name, "label": f.get("label").and_then(Value::as_str).unwrap_or(name), "type": kind,
        "required": f.get("required").is_some_and(|v| v == &json!(true) || v == &json!(1))});
    if let Some(children) = f.get("sub_fields").and_then(Value::as_array) {
        out["fields"] = json!(children.iter().filter_map(schema_field).collect::<Vec<_>>());
    }
    if let Some(choices) = f.get("choices").and_then(Value::as_object) {
        out["options"] = json!(choices.keys().collect::<Vec<_>>());
    }
    Some(out)
}

fn add_acf_schema(schema: &mut Value, groups: &Value) {
    for group in groups.as_array().into_iter().flatten() {
        let fields: Vec<Value> = group.get("fields").and_then(Value::as_array).into_iter().flatten().filter_map(schema_field).collect();
        for rules in group.get("location").and_then(Value::as_array).into_iter().flatten() {
            let Some(rules) = rules.as_array().filter(|r| r.len() == 1) else { continue };
            for rule in rules {
                if rule.get("operator").and_then(Value::as_str) != Some("==") {
                    continue;
                }
                let value = rule.get("value").and_then(Value::as_str).unwrap_or_default();
                match rule.get("param").and_then(Value::as_str) {
                    Some("post_type") => {
                        for kind in schema.get_mut("types").and_then(Value::as_array_mut).into_iter().flatten() {
                            if kind.get("slug").and_then(Value::as_str) == Some(value)
                                && let Some(existing) = kind.get_mut("fields").and_then(Value::as_array_mut)
                            {
                                for field in &fields {
                                    existing.retain(|f| f.get("name") != field.get("name"));
                                    existing.push(field.clone());
                                }
                            }
                        }
                    }
                    Some("page_template") => {
                        let key = value.trim_end_matches(".php").replace('/', "");
                        schema["pageTemplates"][key] = json!({"label": value, "fields": fields});
                    }
                    _ => {}
                }
            }
        }
    }
    schema["importContract"] = json!({"format": "build-wp", "version": 1});
}

/// Apply a fully validated import. Existing unrelated content is staged and retained. Directory
/// swaps rollback on ordinary I/O errors; crashes during a swap may leave a recoverable stage.
pub fn apply(path: &Path, output: &Path, root: Option<&Path>) -> Result<ImportSummary, ToolError> {
    let mut prepared = prepare(path)?;
    no_symlinks(output)?;
    let output = crate::output::check(output, root)?;
    no_symlinks(&output)?;
    for name in ["content", ".build-wp", "server", "server/uploads"] {
        no_symlinks(&output.join(name))?;
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(&output).map_err(|_| io_error())?;
    let stage = output.join(format!(".build-wp-import-stage-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir(&stage).map_err(|_| io_error())?;
    let result = (|| {
        let staged = stage.join("content");
        std::fs::create_dir(&staged).map_err(|_| io_error())?;
        copy_tree(&output.join("content"), &staged, 0, &mut 0, &mut 0)?;
        for (name, value) in &prepared.files {
            write_json(&staged.join(name), value)?;
        }
        let routes = crate::routes::Routes::load(&output.join(".build-wp/routes.json"));
        let mut schema = crate::schema::build(&staged, routes.as_ref(), root)?;
        add_acf_schema(&mut schema, prepared.files.get("acf-fields.json").unwrap_or(&Value::Null));
        write_json(&staged.join("schema.json"), &schema)?;
        write_json(&stage.join("import.json"), &prepared.source)?;
        // Resolve all media paths before committing; no network and no symlink escapes.
        let mut copies = Vec::new();
        let mut missing = 0usize;
        for relative in &prepared.uploads {
            let dest = output.join("server/uploads").join(relative);
            no_symlinks(&dest)?;
            if dest.is_file() {
                continue;
            }
            let Some(root) = root else {
                missing += 1;
                continue;
            };
            let src = root.join("wp-content/uploads").join(relative);
            no_symlinks(&src)?;
            if !src.is_file() {
                missing += 1;
                continue;
            }
            let temp = stage.join("uploads").join(relative);
            if let Some(parent) = temp.parent() {
                std::fs::create_dir_all(parent).map_err(|_| io_error())?;
            }
            std::fs::copy(src, &temp).map_err(|_| io_error())?;
            copies.push((temp, dest));
        }
        if missing > 0 {
            prepared
                .summary
                .warnings
                .push(format!("{missing} referenced uploads are absent locally. Copy wp-content/uploads and reapply the retained import."));
        }
        std::fs::create_dir_all(output.join(".build-wp")).map_err(|_| io_error())?;
        let content = output.join("content");
        let backup = stage.join("previous-content");
        let retained = output.join(".build-wp/import.json");
        let previous_source = stage.join("previous-import.json");
        no_symlinks(&retained)?;
        if content.exists() {
            std::fs::rename(&content, &backup).map_err(|_| io_error())?;
        }
        if let Err(e) = std::fs::rename(&staged, &content) {
            if backup.exists() {
                let _ = std::fs::rename(&backup, &content);
            }
            let _ = e;
            return Err(io_error());
        }
        let mut copied = Vec::new();
        let mut source_installed = false;
        let commit = (|| {
            if retained.exists() {
                std::fs::rename(&retained, &previous_source).map_err(|_| io_error())?;
            }
            std::fs::rename(stage.join("import.json"), &retained).map_err(|_| io_error())?;
            source_installed = true;
            for (temp, dest) in &copies {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|_| io_error())?;
                }
                // create_new avoids overwriting an upload another process just created.
                let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|_| io_error())?;
                copied.push(dest.clone());
                let mut input = std::fs::File::open(temp).map_err(|_| io_error())?;
                std::io::copy(&mut input, &mut out).map_err(|_| io_error())?;
            }
            Ok(())
        })();
        if commit.is_err() {
            for path in copied {
                let _ = std::fs::remove_file(path);
            }
            let _ = std::fs::remove_dir_all(&content);
            if backup.exists() {
                let _ = std::fs::rename(&backup, &content);
            }
            if source_installed {
                let _ = std::fs::remove_file(&retained);
            }
            if previous_source.exists() {
                let _ = std::fs::rename(&previous_source, &retained);
            }
            return commit;
        }
        Ok(())
    })();
    // Never delete the only backup when rollback itself failed (e.g. permissions changed).
    if result.is_ok() || !stage.join("previous-content").exists() && !stage.join("previous-import.json").exists() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    result?;
    Ok(prepared.summary)
}

/// Restore the explicit import after a later REST/example-only study overwrites content files.
/// Call after content export AND schema generation, before scaffold/seed.
pub fn reapply(output: &Path, root: Option<&Path>) -> Result<Option<ImportSummary>, ToolError> {
    let path = output.join(".build-wp/import.json");
    if !path.exists() {
        return Ok(None);
    }
    apply(&path, output, root).map(Some)
}
