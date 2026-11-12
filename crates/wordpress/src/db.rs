//! The MySQL fallback: what the REST API doesn't expose (post meta such as page-builder layouts and
//! custom fields, options, menus without a login, form definitions), read through the `mysql`
//! command-line client. The login comes from wp-config.php and goes to the client in a private
//! temporary options file, never on the command line; queries are fixed text with only the
//! checked table prefix put in.

use crate::config::{DbLogin, WpConfig};
use build_wp_evidence::{ErrorCode, ToolError};
use build_wp_platform::Process;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Most bytes one query may print.
const MAX_OUTPUT: usize = 512 * 1024 * 1024;

/// Where the `mysql` client may be when it isn't on PATH (MAMP, Homebrew, MySQL's installer,
/// XAMPP, Laragon).
const USUAL_CLIENTS: &[&str] = &[
    "/Applications/MAMP/Library/bin/mysql",
    "/Applications/MAMP/Library/bin/mysql80/bin/mysql",
    "/opt/homebrew/bin/mysql",
    "/opt/homebrew/opt/mysql-client/bin/mysql",
    "/usr/local/opt/mysql-client/bin/mysql",
    "/usr/local/mysql/bin/mysql",
    "/Applications/XAMPP/xamppfiles/bin/mysql",
    "/opt/lampp/bin/mysql",
    r"C:\xampp\mysql\bin\mysql.exe",
    r"C:\laragon\bin\mysql\mysql-8.0.30-winx64\bin\mysql.exe",
];

/// The `mysql` (or `mariadb`) client on this computer.
pub fn find_client() -> Option<PathBuf> {
    build_wp_platform::which("mysql")
        .or_else(|| build_wp_platform::which("mariadb"))
        .or_else(|| USUAL_CLIENTS.iter().map(PathBuf::from).find(|p| p.is_file()))
        .or_else(local_by_flywheel_client)
}

/// Local (by Flywheel) keeps its MySQL under its "lightning services" folder.
fn local_by_flywheel_client() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)?;
    let services = [
        home.join("Library/Application Support/Local/lightning-services"),
        home.join(".config/Local/lightning-services"),
        home.join("AppData/Roaming/Local/lightning-services"),
    ];
    for dir in services {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("mysql") || name.starts_with("mariadb")) {
                continue;
            }
            for platform in ["darwin-arm64", "darwin", "linux", "win64"] {
                let bin = e.path().join("bin").join(platform).join("bin");
                for exe in ["mysql", "mysql.exe"] {
                    if bin.join(exe).is_file() {
                        return Some(bin.join(exe));
                    }
                }
            }
        }
    }
    None
}

/// An open connection description: the client, its private options file, the database.
pub struct Db {
    program: PathBuf,
    defaults: PathBuf,
    database: String,
    prefix: String,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db").field("program", &self.program).field("database", &self.database).finish_non_exhaustive()
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.defaults);
    }
}

/// An option value for a MySQL options file, quoted.
fn quoted(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// The `[client]` options for a login; `host` may override wp-config's (a database in Docker
/// that publishes its port, say).
pub fn options_file(login: &DbLogin, host: Option<&str>) -> String {
    let host = host.unwrap_or(&login.host);
    let mut lines = vec!["[client]".to_string(), format!("user={}", quoted(&login.user)), format!("password={}", quoted(&login.password))];
    let (h, rest) = match host.rsplit_once(':') {
        Some((h, r)) if !h.contains(']') || h.ends_with(']') => (h, Some(r)),
        _ => (host, None),
    };
    match rest {
        Some(r) if r.parse::<u16>().is_ok() => {
            // `localhost` with a port means TCP; the client would try its socket otherwise.
            let h = if h.eq_ignore_ascii_case("localhost") { "127.0.0.1" } else { h };
            lines.push(format!("host={}", quoted(h)));
            lines.push(format!("port={r}"));
            lines.push("protocol=TCP".into());
        }
        Some(socket) if socket.contains('/') || socket.contains('\\') => {
            lines.push(format!("host={}", quoted(h)));
            lines.push(format!("socket={}", quoted(socket)));
        }
        _ => lines.push(format!("host={}", quoted(host))),
    }
    lines.push(String::new());
    lines.join("\n")
}

impl Db {
    /// Prepare a connection from wp-config.php; `host` overrides its DB_HOST.
    pub fn open(config: &WpConfig, host: Option<&str>) -> Result<Db, ToolError> {
        let login = config.db().ok_or_else(|| {
            ToolError::new(ErrorCode::BadSettings, "wp-config.php doesn't give the database login as plain values.")
                .with_remediation("The database fallback is optional; the REST API export works without it.")
        })?;
        let prefix = config
            .safe_prefix()
            .ok_or_else(|| ToolError::new(ErrorCode::BadSettings, "The table prefix in wp-config.php isn't letters, digits and _ only."))?;
        let program = find_client().ok_or_else(|| {
            ToolError::new(ErrorCode::EngineMissing, "No mysql command-line client was found.").with_remediation(
                "Install the MySQL client (Homebrew: brew install mysql-client), or skip the database fallback; the REST API export works without it.",
            )
        })?;
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let defaults = std::env::temp_dir().join(format!("build-wp-db-{}-{n}.cnf", std::process::id()));
        build_wp_platform::write_atomic_private(&defaults, options_file(&login, host).as_bytes())?;
        Ok(Db { program, defaults, database: login.name, prefix: prefix.to_string() })
    }

    /// A table's full name.
    pub fn table(&self, name: &str) -> String {
        format!("`{}{name}`", self.prefix)
    }

    /// Run one fixed query; rows of columns, `None` for NULL.
    pub fn query(&self, sql: &str, cancel: impl Fn() -> bool + Send + Sync + 'static) -> Result<Vec<Vec<Option<String>>>, ToolError> {
        let out = Process::new(&self.program)
            .arg(format!("--defaults-extra-file={}", self.defaults.display()))
            .args(["--batch", "--skip-column-names", "--default-character-set=utf8mb4", "-e", sql])
            .arg(&self.database)
            .timeout(Duration::from_secs(120))
            .stdout_cap(MAX_OUTPUT)
            .cancel_when(cancel)
            .label("mysql")
            .remediation("Check that the WordPress database is running and reachable from this computer.")
            .run_checked()?;
        if out.stdout_truncated {
            return Err(ToolError::new(ErrorCode::Truncated, "The database answer was larger than 512 MB."));
        }
        Ok(parse_batch(&out.stdout_text()))
    }

    /// Check the login works.
    pub fn ping(&self) -> Result<(), ToolError> {
        self.query("SELECT 1", || false).map(|_| ())
    }
}

/// Rows of `mysql --batch` output (tab-separated, backslash escapes, `NULL`).
pub fn parse_batch(text: &str) -> Vec<Vec<Option<String>>> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|line| {
            line.split('\t')
                .map(|cell| {
                    if cell == "NULL" {
                        return None;
                    }
                    let mut out = String::with_capacity(cell.len());
                    let mut chars = cell.chars();
                    while let Some(c) = chars.next() {
                        if c != '\\' {
                            out.push(c);
                            continue;
                        }
                        match chars.next() {
                            Some('n') => out.push('\n'),
                            Some('t') => out.push('\t'),
                            Some('r') => out.push('\r'),
                            Some('0') => out.push('\0'),
                            Some(o) => out.push(o),
                            None => out.push('\\'),
                        }
                    }
                    Some(out)
                })
                .collect()
        })
        .collect()
}

/// Options worth having: site identity, reading and permalink settings, the active theme and
/// plugins, widgets, Customizer settings and WooCommerce's shop page.
const OPTIONS: &[&str] = &[
    "blogname",
    "blogdescription",
    "siteurl",
    "home",
    "permalink_structure",
    "category_base",
    "tag_base",
    "show_on_front",
    "page_on_front",
    "page_for_posts",
    "posts_per_page",
    "template",
    "stylesheet",
    "active_plugins",
    "sidebars_widgets",
    "site_icon",
    "site_logo",
    "date_format",
    "time_format",
    "start_of_week",
    "WPLANG",
    "timezone_string",
    "gmt_offset",
    "default_comment_status",
    "comment_moderation",
    "comment_registration",
    "users_can_register",
    "default_role",
    "woocommerce_shop_page_id",
    "woocommerce_currency",
    "woocommerce_permalinks",
    "nav_menu_options",
];

/// Private meta keys worth having (builders, templates, WooCommerce prices, Contact Form 7's form).
const PRIVATE_META: &[&str] = &[
    "_elementor_data",
    "_elementor_page_settings",
    "_elementor_edit_mode",
    "_elementor_template_type",
    "_wp_page_template",
    "_thumbnail_id",
    "_price",
    "_regular_price",
    "_sale_price",
    "_sku",
    "_stock_status",
    "_product_image_gallery",
    "_product_attributes",
    "_et_pb_use_builder",
    "_et_pb_page_layout",
    "_wpb_vc_js_status",
    "_form",
    "_menu_item_type",
    "_menu_item_object",
    "_menu_item_object_id",
    "_menu_item_url",
    "_menu_item_menu_item_parent",
    "_menu_item_target",
    "_menu_item_classes",
    "_wp_attached_file",
];

/// Post types whose meta isn't site content (orders, revisions, caches).
const NOT_CONTENT: &[&str] = &[
    "revision",
    "shop_order",
    "shop_order_refund",
    "shop_order_placehold",
    "shop_subscription",
    "customize_changeset",
    "oembed_cache",
    "user_request",
    "scheduled-action",
    "wc_order_status",
    "edd_payment",
    "flamingo_inbound",
    "flamingo_contact",
];

fn sql_list(items: &[&str]) -> String {
    items.iter().map(|s| format!("'{}'", s.replace('\'', "''"))).collect::<Vec<_>>().join(",")
}

/// Export what REST doesn't give into `dir` (`options.json`, `postmeta.json`, `menus.json`,
/// `forms.json`). Returns the counts written.
pub fn export(db: &Db, dir: &Path, cancel: impl Fn() -> bool + Send + Sync + Clone + 'static) -> Result<BTreeMap<String, usize>, ToolError> {
    let mut counts = BTreeMap::new();
    let write = |name: &str, v: &Value| -> Result<(), ToolError> {
        let text = serde_json::to_vec_pretty(v).map_err(|e| ToolError::internal(e.to_string()))?;
        build_wp_platform::write_atomic(&dir.join(name), &text)
    };

    let options = db.query(
        &format!(
            "SELECT option_name, option_value FROM {} WHERE option_name IN ({}) OR option_name LIKE 'theme\\_mods\\_%' OR option_name LIKE 'widget\\_%'",
            db.table("options"),
            sql_list(OPTIONS)
        ),
        cancel.clone(),
    )?;
    let mut o = Map::new();
    for row in &options {
        if let [Some(k), v] = row.as_slice() {
            o.insert(k.clone(), v.clone().map(Value::String).unwrap_or(Value::Null));
        }
    }
    counts.insert("options".into(), o.len());
    write("options.json", &Value::Object(o))?;

    let meta = db.query(
        &format!(
            "SELECT m.post_id, m.meta_key, m.meta_value FROM {} m JOIN {} p ON p.ID = m.post_id WHERE p.post_type NOT IN ({}) AND (m.meta_key NOT LIKE '\\_%' OR m.meta_key IN ({}))",
            db.table("postmeta"),
            db.table("posts"),
            sql_list(NOT_CONTENT),
            sql_list(PRIVATE_META)
        ),
        cancel.clone(),
    )?;
    let mut by_post: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for row in &meta {
        if let [Some(id), Some(k), v] = row.as_slice() {
            let entry = by_post.entry(id.clone()).or_default();
            let v = v.clone().map(Value::String).unwrap_or(Value::Null);
            match entry.get_mut(k) {
                Some(Value::Array(list)) => list.push(v),
                Some(old) => {
                    let first = old.take();
                    *old = Value::Array(vec![first, v]);
                }
                None => {
                    entry.insert(k.clone(), v);
                }
            }
        }
    }
    counts.insert("postmeta_rows".into(), meta.len());
    write("postmeta.json", &serde_json::to_value(&by_post).unwrap_or(Value::Null))?;

    let menus = db.query(
        &format!(
            "SELECT t.term_id, t.name, t.slug FROM {} t JOIN {} tt ON tt.term_id = t.term_id WHERE tt.taxonomy = 'nav_menu'",
            db.table("terms"),
            db.table("term_taxonomy")
        ),
        cancel.clone(),
    )?;
    let items = db.query(
        &format!(
            "SELECT p.ID, p.post_title, p.menu_order, tt.term_id FROM {} p JOIN {} tr ON tr.object_id = p.ID JOIN {} tt ON tt.term_taxonomy_id = tr.term_taxonomy_id WHERE p.post_type = 'nav_menu_item' AND tt.taxonomy = 'nav_menu' AND p.post_status = 'publish'",
            db.table("posts"),
            db.table("term_relationships"),
            db.table("term_taxonomy")
        ),
        cancel.clone(),
    )?;
    let cell = |r: &[Option<String>], i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    let menus: Vec<Value> = menus.iter().map(|r| json!({"id": cell(r, 0), "name": cell(r, 1), "slug": cell(r, 2)})).collect();
    let items: Vec<Value> = items.iter().map(|r| json!({"id": cell(r, 0), "title": cell(r, 1), "menu_order": cell(r, 2), "menu": cell(r, 3)})).collect();
    counts.insert("menus".into(), menus.len());
    counts.insert("menu_items".into(), items.len());
    write("menus.json", &json!({"menus": menus, "items": items, "note": "Each item's target, URL and parent are in postmeta.json under _menu_item_* keys."}))?;

    let forms = db.query(
        &format!(
            "SELECT ID, post_type, post_title, post_name, post_content FROM {} WHERE post_type IN ('wpforms', 'wpcf7_contact_form', 'frm_form', 'forminator_forms') AND post_status IN ('publish', 'private')",
            db.table("posts")
        ),
        cancel,
    )?;
    let forms: Vec<Value> =
        forms.iter().map(|r| json!({"id": cell(r, 0), "post_type": cell(r, 1), "title": cell(r, 2), "slug": cell(r, 3), "content": cell(r, 4)})).collect();
    counts.insert("forms".into(), forms.len());
    write("forms.json", &Value::Array(forms))?;
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(host: &str) -> DbLogin {
        DbLogin { name: "wp".into(), user: "root".into(), password: "pa\"ss".into(), host: host.into() }
    }

    #[test]
    fn writes_tcp_socket_and_plain_hosts() {
        let tcp = options_file(&login("localhost:10005"), None);
        assert!(tcp.contains("host=\"127.0.0.1\"") && tcp.contains("port=10005") && tcp.contains("protocol=TCP"), "{tcp}");
        assert!(tcp.contains(r#"password="pa\"ss""#), "{tcp}");
        let sock = options_file(&login("localhost:/tmp/mysql.sock"), None);
        assert!(sock.contains("socket=\"/tmp/mysql.sock\""), "{sock}");
        let plain = options_file(&login("db"), Some("127.0.0.1:3307"));
        assert!(plain.contains("port=3307"), "{plain}");
    }

    #[test]
    fn parses_batch_output() {
        let rows = parse_batch("1\tline\\none\tNULL\n2\ttab\\there\t\\\\x\n");
        assert_eq!(rows[0], vec![Some("1".into()), Some("line\none".into()), None]);
        assert_eq!(rows[1], vec![Some("2".into()), Some("tab\there".into()), Some("\\x".into())]);
    }
}
