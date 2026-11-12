//! The WordPress folder: proof it is one (`wp-config.php` and `wp-content/`), its version, its
//! themes and plugins, and finding one near the app when the person hasn't chosen yet.

use crate::config::WpConfig;
use build_wp_evidence::{ErrorCode, ToolError};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The most of a file read for its header comment (WordPress reads 8 KiB).
const HEADER_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Theme {
    /// The theme's folder name (WordPress calls it the stylesheet).
    pub slug: String,
    pub name: String,
    /// The parent theme's folder, for a child theme.
    pub template: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plugin {
    /// `folder/main-file.php`, or `file.php` for a single-file plugin (WordPress's own id).
    pub file: String,
    pub name: String,
    pub version: Option<String>,
}

/// A checked WordPress folder.
#[derive(Debug, Clone, Serialize)]
pub struct WpRoot {
    pub root: PathBuf,
    pub config_path: PathBuf,
    pub wp_version: Option<String>,
    pub themes: Vec<Theme>,
    pub plugins: Vec<Plugin>,
    pub mu_plugins: Vec<String>,
    /// Root drop-ins in wp-content (object-cache.php, advanced-cache.php…).
    pub drop_ins: Vec<String>,
}

/// Check that `path` is a WordPress root and describe it.
pub fn check(path: &Path) -> Result<WpRoot, ToolError> {
    let root = path.canonicalize().map_err(|e| {
        ToolError::new(ErrorCode::NotFound, format!("Couldn't open {}: {e}", path.display()))
            .with_remediation("Choose the WordPress folder: the one with wp-config.php and wp-content/.")
    })?;
    if !root.join("wp-content").is_dir() {
        return Err(ToolError::new(ErrorCode::NotFound, format!("{} has no wp-content folder, so it isn't a WordPress root.", root.display()))
            .with_remediation("Choose the WordPress folder: the one with wp-config.php and wp-content/ (not a theme or plugin folder)."));
    }
    let config_path = crate::config::locate(&root).ok_or_else(|| {
        ToolError::new(ErrorCode::NotFound, format!("{} has no wp-config.php (there or one folder up).", root.display()))
            .with_remediation("Choose the WordPress folder: the one with wp-config.php and wp-content/.")
    })?;
    Ok(WpRoot {
        wp_version: wp_version(&root),
        themes: themes(&root),
        plugins: plugins(&root),
        mu_plugins: names_in(&root.join("wp-content/mu-plugins"), |p| p.extension().is_some_and(|e| e == "php") || p.is_dir()),
        drop_ins: DROP_INS.iter().filter(|d| root.join("wp-content").join(d).is_file()).map(|d| (*d).to_string()).collect(),
        config_path,
        root,
    })
}

/// The files WordPress loads from wp-content itself when present.
pub const DROP_INS: &[&str] = &[
    "advanced-cache.php",
    "object-cache.php",
    "db.php",
    "db-error.php",
    "install.php",
    "maintenance.php",
    "php-error.php",
    "fatal-error-handler.php",
    "sunrise.php",
    "blog-deleted.php",
    "blog-inactive.php",
    "blog-suspended.php",
];

/// `$wp_version` from wp-includes/version.php.
pub fn wp_version(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("wp-includes/version.php")).ok()?;
    pattern!(r#"\$wp_version\s*=\s*['"]([^'"]+)['"]"#)?.captures(&text)?.get(1).map(|m| m.as_str().to_string())
}

/// A WordPress file header field (`Theme Name:`, `Plugin Name:`, `Template Name:`…).
pub fn header(text: &str, key: &str) -> Option<String> {
    let head = text.get(..text.len().min(HEADER_BYTES)).unwrap_or(text);
    for line in head.lines() {
        let l = line.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '/' | '*' | '#' | '@'));
        if let Some((k, v)) = l.split_once(':')
            && k.trim().eq_ignore_ascii_case(key)
        {
            let v = v.trim().trim_end_matches("*/").trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn read_head(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0; HEADER_BYTES];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Every theme under wp-content/themes with a style.css header.
pub fn themes(root: &Path) -> Vec<Theme> {
    let mut out = Vec::new();
    for dir in dirs_in(&root.join("wp-content/themes")) {
        let Some(text) = read_head(&dir.join("style.css")) else { continue };
        let Some(name) = header(&text, "Theme Name") else { continue };
        let slug = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(Theme { slug, name, template: header(&text, "Template"), version: header(&text, "Version") });
    }
    out
}

/// Every plugin under wp-content/plugins: a folder's PHP file (one level deep) or a lone PHP file
/// with a `Plugin Name:` header.
pub fn plugins(root: &Path) -> Vec<Plugin> {
    let base = root.join("wp-content/plugins");
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&base) else { return out };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let candidates: Vec<PathBuf> = if path.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_php(p)).collect();
            files.sort();
            files
        } else if is_php(&path) {
            vec![path.clone()]
        } else {
            continue;
        };
        for file in candidates {
            let Some(text) = read_head(&file) else { continue };
            if let Some(name) = header(&text, "Plugin Name") {
                let rel = file.strip_prefix(&base).map(slash_path).unwrap_or_default();
                out.push(Plugin { file: rel, name, version: header(&text, "Version") });
                break;
            }
        }
    }
    out
}

fn is_php(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("php"))
}

fn dirs_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

fn names_in(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| keep(p))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

/// A relative path with forward slashes.
pub fn slash_path(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// WordPress folders at or under `start` (at most `depth` levels down), and its parent's: where
/// the app was put next to a site. Hidden folders and dependency trees are skipped.
pub fn find_near(start: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = 0usize;
    fn visit(dir: &Path, depth: usize, found: &mut Vec<PathBuf>, seen: &mut usize) {
        *seen += 1;
        if *seen > 5_000 || found.len() >= 20 {
            return;
        }
        if dir.join("wp-content").is_dir() && crate::config::locate(dir).is_some() {
            found.push(dir.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        for d in dirs_in(dir) {
            let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') || name.ends_with(".app") || matches!(name.as_str(), "node_modules" | "vendor" | "target" | "Library" | "Applications") {
                continue;
            }
            visit(&d, depth - 1, found, seen);
        }
    }
    visit(start, depth, &mut found, &mut seen);
    if found.is_empty()
        && let Some(parent) = start.parent()
    {
        visit(parent, 1.min(depth), &mut found, &mut seen);
    }
    found.sort();
    found.dedup();
    found
}

/// The theme WordPress shows: named in wp-config or the database when known, else the only
/// theme, else a child theme when exactly one exists.
pub fn likely_active_theme<'a>(themes: &'a [Theme], named: Option<&str>) -> Option<&'a Theme> {
    if let Some(n) = named {
        return themes.iter().find(|t| t.slug == n);
    }
    if themes.len() == 1 {
        return themes.first();
    }
    let children: Vec<&Theme> = themes.iter().filter(|t| t.template.is_some()).collect();
    if children.len() == 1 { children.first().copied() } else { None }
}

/// The config's public view, for showing what was found.
pub fn config_summary(root: &Path) -> Result<serde_json::Value, ToolError> {
    Ok(WpConfig::load(root)?.public_view())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small WordPress tree: core stubs, a parent and child theme, two plugins, a drop-in.
    pub fn fake_site(dir: &Path) {
        let w = |rel: &str, text: &str| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w(
            "wp-config.php",
            "<?php\ndefine('DB_NAME','site');\ndefine('DB_USER','admin');\ndefine('DB_PASSWORD','supersecretpw');\ndefine('AUTH_KEY','keykeykeykey');\n$table_prefix='wp_';\n",
        );
        w("wp-includes/version.php", "<?php\n$wp_version = '6.6.1';\n");
        w("wp-admin/index.php", "<?php // admin");
        w("index.php", "<?php // front");
        w("wp-login.php", "<?php // login");
        w("wp-content/themes/base/style.css", "/*\nTheme Name: Base\nVersion: 1.2\n*/\nbody{color:red}");
        w(
            "wp-content/themes/base/functions.php",
            "<?php\nadd_action('init', 'base_init');\nfunction base_init(){ register_post_type('event', ['public'=>true]); register_taxonomy('venue', 'event'); }\nadd_shortcode('gallery_x', 'cb');\nregister_nav_menus(['primary' => 'Primary', 'footer' => 'Footer']);\nwp_enqueue_style('base-style', get_stylesheet_uri());\nadd_action('wp_ajax_nopriv_subscribe', 'sub');\nadd_action('rest_api_init', function(){ register_rest_route('base/v1', '/events', []); });\n",
        );
        w("wp-content/themes/base/page-landing.php", "<?php\n/*\nTemplate Name: Landing\n*/\n");
        w("wp-content/themes/base/single.php", "<?php the_content();");
        w("wp-content/themes/base/assets/logo.png", "\u{89}PNG\r\n\u{1a}\n\0\0");
        w("wp-content/themes/base/node_modules/x/index.js", "module.exports=1");
        w("wp-content/themes/base-child/style.css", "/*\n Theme Name: Base Child\n Template: base\n*/");
        w("wp-content/plugins/forms/forms.php", "<?php\n/**\n * Plugin Name: Forms\n * Version: 3.0\n */\nadd_action('wp_ajax_send', 'x');");
        w("wp-content/plugins/forms/js/app.min.js", "!function(){}();");
        w("wp-content/plugins/hello.php", "<?php\n/*\nPlugin Name: Hello\n*/");
        w("wp-content/object-cache.php", "<?php // cache drop-in");
        w("wp-content/uploads/2024/05/photo.jpg", "\u{ff}\u{d8}\u{ff}\0");
        w("wp-content/languages/de_DE.mo", "\0\0");
        w("backup.sql", "INSERT INTO wp_posts VALUES (1);");
    }

    #[test]
    fn checks_a_root_and_lists_themes_and_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        fake_site(tmp.path());
        let r = check(tmp.path()).unwrap();
        assert_eq!(r.wp_version.as_deref(), Some("6.6.1"));
        assert_eq!(r.themes.len(), 2);
        assert_eq!(r.themes.iter().find(|t| t.slug == "base-child").and_then(|t| t.template.as_deref()), Some("base"));
        let files: Vec<&str> = r.plugins.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files, ["forms/forms.php", "hello.php"]);
        assert_eq!(r.drop_ins, ["object-cache.php"]);
        assert_eq!(likely_active_theme(&r.themes, None).map(|t| t.slug.as_str()), Some("base-child"));
        assert!(check(&tmp.path().join("wp-content")).is_err(), "wp-content alone isn't a root");
    }

    #[test]
    fn finds_a_site_next_to_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        fake_site(&tmp.path().join("my-site"));
        std::fs::create_dir_all(tmp.path().join("build-wp")).unwrap();
        let found = find_near(&tmp.path().join("build-wp"), 2);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("my-site"));
    }

    #[test]
    fn reads_header_fields() {
        assert_eq!(header("<?php\n/**\n * Plugin Name:   Shop  \n */", "plugin name").as_deref(), Some("Shop"));
        assert_eq!(header("/* Template Name: Wide */", "Template Name").as_deref(), Some("Wide"));
    }
}
