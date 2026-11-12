//! The core map: what the custom code (themes, plugins, must-use plugins, drop-ins) registers and
//! calls in WordPress. It tells the builder which features and data exist (post types,
//! taxonomies, menus, sidebars, shortcodes, REST routes, AJAX actions, scripts and styles, rewrite
//! rules, page templates, blocks); appearance comes from the rendered pages, never from porting
//! templates.

use crate::inventory::{CoreApi, Ledger, Status, is_custom};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The biggest custom file read; larger ones are marked skipped (`large`).
pub const MAX_FILE: u64 = 4 * 1024 * 1024;
/// Most entries kept for one API name (WooCommerce alone adds thousands of hooks).
pub const MAX_PER_NAME: usize = 400;

/// What the core map found, also written to `.build-wp/core-map.json`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CoreMap {
    pub wp_version: Option<String>,
    /// Template files present in each theme (front-page.php, single-event.php…).
    pub theme_templates: BTreeMap<String, Vec<String>>,
    /// `Template Name:` page templates: file → name.
    pub page_templates: BTreeMap<String, String>,
    pub apis: Vec<CoreApi>,
    /// API name → how many calls were found (before the per-name cap).
    pub counts: BTreeMap<String, usize>,
    pub files_read: usize,
    pub files_skipped_large: usize,
}

/// The well-known template hierarchy files.
const TEMPLATE_FILES: &[&str] = &[
    "front-page",
    "home",
    "index",
    "single",
    "singular",
    "page",
    "archive",
    "search",
    "404",
    "header",
    "footer",
    "sidebar",
    "functions",
    "category",
    "tag",
    "taxonomy",
    "author",
    "date",
    "attachment",
    "comments",
    "searchform",
];

struct Rule {
    name: &'static str,
    re: Option<&'static regex::Regex>,
}

fn rules() -> Vec<Rule> {
    vec![
        Rule { name: "add_action", re: pattern!(r#"\badd_action\s*\(\s*['"]([^'"]{1,120})['"]"#) },
        Rule { name: "add_filter", re: pattern!(r#"\badd_filter\s*\(\s*['"]([^'"]{1,120})['"]"#) },
        Rule { name: "register_post_type", re: pattern!(r#"\bregister_post_type\s*\(\s*['"]([a-z0-9_-]{1,40})['"]"#) },
        Rule { name: "register_taxonomy", re: pattern!(r#"\bregister_taxonomy\s*\(\s*['"]([a-z0-9_-]{1,40})['"]"#) },
        Rule { name: "register_sidebar", re: pattern!(r#"(?s)\bregister_sidebar\s*\(.{0,400}?['"]id['"]\s*=>\s*['"]([^'"]{1,80})['"]"#) },
        Rule { name: "add_shortcode", re: pattern!(r#"\badd_shortcode\s*\(\s*['"]([^'"]{1,80})['"]"#) },
        Rule { name: "register_rest_route", re: pattern!(r#"\bregister_rest_route\s*\(\s*['"]([^'"]{1,80})['"]\s*,\s*['"]([^'"]{1,160})['"]"#) },
        Rule { name: "wp_ajax", re: pattern!(r#"['"](wp_ajax_(?:nopriv_)?[A-Za-z0-9_-]{1,80})['"]"#) },
        Rule { name: "wp_enqueue_script", re: pattern!(r#"\bwp_(?:enqueue|register)_script\s*\(\s*['"]([^'"]{1,80})['"]"#) },
        Rule { name: "wp_enqueue_style", re: pattern!(r#"\bwp_(?:enqueue|register)_style\s*\(\s*['"]([^'"]{1,80})['"]"#) },
        Rule { name: "add_rewrite_rule", re: pattern!(r#"\badd_rewrite_rule\s*\(\s*['"]([^'"]{1,200})['"]"#) },
        Rule { name: "register_block_type", re: pattern!(r#"\bregister_block_type\s*\(\s*['"]([^'"]{1,120})['"]"#) },
        Rule { name: "WP_Query", re: pattern!(r#"\bnew\s+WP_Query\s*\(\s*(?:array\s*\(|\[)\s*['"]post_type['"]\s*=>\s*['"]([a-z0-9_-]{1,40})['"]"#) },
        Rule { name: "register_meta", re: pattern!(r#"\bregister_(?:post_)?meta\s*\(\s*['"][a-z0-9_-]+['"]\s*,\s*['"]([^'"]{1,80})['"]"#) },
        Rule { name: "acf_add_local_field_group", re: pattern!(r#"(?s)\bacf_add_local_field_group\s*\(.{0,200}?['"]title['"]\s*=>\s*['"]([^'"]{1,120})['"]"#) },
    ]
}

fn nav_menus(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(call) = pattern!(r"(?s)\bregister_nav_menus?\s*\((.{0,800}?)\)\s*;") else { return out };
    let Some(key) = pattern!(r#"['"]([A-Za-z0-9_-]{1,60})['"]\s*=>"#) else { return out };
    for c in call.captures_iter(text) {
        if let Some(args) = c.get(1) {
            out.extend(key.captures_iter(args.as_str()).filter_map(|k| k.get(1)).map(|m| m.as_str().to_string()));
        }
    }
    out
}

fn line_of(text: &str, offset: usize) -> usize {
    text.get(..offset).map(|t| t.matches('\n').count() + 1).unwrap_or(0)
}

/// Read every custom text file in the ledger, collect the calls, and mark the files read (and
/// core mapped). `cancel` stops between files.
pub fn build(root: &Path, ledger: &mut Ledger, cancel: &dyn Fn() -> bool) -> Result<CoreMap, build_wp_evidence::ToolError> {
    let mut map = CoreMap { wp_version: crate::root::wp_version(root), ..CoreMap::default() };
    let rules = rules();
    let mut read = Vec::new();
    let mut large = Vec::new();
    let mut seen: std::collections::BTreeSet<(String, String, String)> = Default::default();
    let candidates: Vec<String> = ledger.files.iter().filter(|f| is_custom(f.role) && f.status != Status::Skipped).map(|f| f.path.clone()).collect();
    for rel in candidates {
        if cancel() {
            return Err(build_wp_evidence::ToolError::cancelled());
        }
        let path = root.join(&rel);
        let text = match build_wp_platform::fs::read_file_capped(&path, MAX_FILE) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) if e.code == build_wp_evidence::ErrorCode::OverLimit => {
                large.push(rel);
                continue;
            }
            Err(_) => continue,
        };
        read.push(rel.clone());
        let is_php = rel.ends_with(".php") || rel.ends_with(".inc");
        if let Some(theme_rel) = rel.strip_prefix("wp-content/themes/")
            && let Some((theme, file)) = theme_rel.split_once('/')
            && !file.contains('/')
            && let Some(stem) = file.strip_suffix(".php")
            && (TEMPLATE_FILES.contains(&stem)
                || TEMPLATE_FILES.iter().any(|t| stem.starts_with(&format!("{t}-")))
                || stem.starts_with("page-")
                || stem.starts_with("single-"))
        {
            map.theme_templates.entry(theme.to_string()).or_default().push(file.to_string());
        }
        if !is_php {
            continue;
        }
        if rel.starts_with("wp-content/themes/")
            && let Some(name) = crate::root::header(&text, "Template Name")
        {
            map.page_templates.insert(rel.clone(), name);
        }
        let mut push = |name: &str, detail: String, offset: usize, map: &mut CoreMap| {
            *map.counts.entry(name.to_string()).or_default() += 1;
            let key = (name.to_string(), detail.clone(), rel.clone());
            if map.counts.get(name).copied().unwrap_or(0) <= MAX_PER_NAME && seen.insert(key) {
                map.apis.push(CoreApi { name: name.into(), detail, source: rel.clone(), line: line_of(&text, offset) });
            }
        };
        for rule in &rules {
            let Some(re) = rule.re else { continue };
            for c in re.captures_iter(&text) {
                let (Some(whole), Some(first)) = (c.get(0), c.get(1)) else { continue };
                let detail = match c.get(2) {
                    Some(second) => format!("{}{}", first.as_str(), second.as_str()),
                    None => first.as_str().to_string(),
                };
                push(rule.name, detail, whole.start(), &mut map);
            }
        }
        for menu in nav_menus(&text) {
            push("register_nav_menus", menu, 0, &mut map);
        }
    }
    for t in map.theme_templates.values_mut() {
        t.sort();
        t.dedup();
    }
    map.files_read = read.len();
    map.files_skipped_large = large.len();
    ledger.mark_read(read.iter().map(String::as_str));
    for f in &mut ledger.files {
        if large.contains(&f.path) {
            f.status = Status::Skipped;
            f.reason = "large".into();
        }
    }
    ledger.mark_core_mapped();
    ledger.wp_version = map.wp_version.clone();
    ledger.core_apis = map.apis.clone();
    ledger.refresh_gaps();
    Ok(map)
}

impl CoreMap {
    /// The detail values of one API name (post type slugs, shortcode tags…).
    pub fn details(&self, name: &str) -> Vec<&str> {
        let mut v: Vec<&str> = self.apis.iter().filter(|a| a.name == name).map(|a| a.detail.as_str()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// A short view for the tool result and the builder's brief.
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "wp_version": self.wp_version,
            "post_types": self.details("register_post_type"),
            "taxonomies": self.details("register_taxonomy"),
            "nav_menus": self.details("register_nav_menus"),
            "sidebars": self.details("register_sidebar"),
            "shortcodes": self.details("add_shortcode"),
            "rest_routes": self.details("register_rest_route"),
            "ajax_actions": self.details("wp_ajax"),
            "blocks": self.details("register_block_type"),
            "rewrite_rules": self.details("add_rewrite_rule"),
            "field_groups": self.details("acf_add_local_field_group"),
            "page_templates": self.page_templates,
            "theme_templates": self.theme_templates,
            "counts": self.counts,
            "files_read": self.files_read,
            "files_skipped_large": self.files_skipped_large,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::tests::fake_site;

    #[test]
    fn maps_what_the_custom_code_registers_and_marks_it_read() {
        let tmp = tempfile::tempdir().unwrap();
        fake_site(tmp.path());
        let mut ledger = crate::inventory::build(tmp.path(), &tmp.path().join("out"), None, None, &|| false).unwrap();
        let map = build(tmp.path(), &mut ledger, &|| false).unwrap();
        assert_eq!(map.details("register_post_type"), ["event"]);
        assert_eq!(map.details("register_taxonomy"), ["venue"]);
        assert_eq!(map.details("add_shortcode"), ["gallery_x"]);
        assert_eq!(map.details("register_nav_menus"), ["footer", "primary"]);
        assert_eq!(map.details("register_rest_route"), ["base/v1/events"]);
        assert_eq!(map.details("wp_ajax"), ["wp_ajax_nopriv_subscribe", "wp_ajax_send"]);
        assert_eq!(map.details("wp_enqueue_style"), ["base-style"]);
        assert_eq!(map.page_templates.get("wp-content/themes/base/page-landing.php").map(String::as_str), Some("Landing"));
        assert!(map.theme_templates.get("base").is_some_and(|t| t.contains(&"single.php".to_string())));
        assert_eq!(map.wp_version.as_deref(), Some("6.6.1"));
        let api = map.apis.iter().find(|a| a.name == "add_shortcode").unwrap();
        assert_eq!((api.source.as_str(), api.line), ("wp-content/themes/base/functions.php", 4));
        let c = ledger.counts();
        assert_eq!((c.custom_unread, c.core_unmapped), (0, 0), "{c:?}");
        assert!(ledger.gaps.iter().all(|g| !g.contains("not read yet")));
    }
}
