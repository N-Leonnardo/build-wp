//! `wp-config.php`: its constants and table prefix, read in memory. Secret values (passwords,
//! keys, salts, tokens) never leave this module except as the list used to prove an output folder
//! doesn't contain them, and as the database login for the optional fallback.

use build_wp_evidence::{ErrorCode, ToolError};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The biggest wp-config.php we read.
const MAX_CONFIG: u64 = 2 * 1024 * 1024;

/// What `wp-config.php` defines.
#[derive(Clone, Default)]
pub struct WpConfig {
    /// Every `define('NAME', value)`: string literals unquoted, anything else as written.
    pub constants: BTreeMap<String, String>,
    pub table_prefix: String,
    pub path: PathBuf,
}

impl std::fmt::Debug for WpConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WpConfig").field("constants", &self.constants.keys().collect::<Vec<_>>()).field("table_prefix", &self.table_prefix).finish()
    }
}

/// The database login from `wp-config.php`.
#[derive(Clone)]
pub struct DbLogin {
    pub name: String,
    pub user: String,
    pub password: String,
    /// `localhost`, `127.0.0.1:3306`, `localhost:/path/to/mysql.sock`…
    pub host: String,
}

impl std::fmt::Debug for DbLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DbLogin").field("name", &self.name).field("host", &self.host).finish_non_exhaustive()
    }
}

/// Whether a constant's value is a secret: never shown, logged or written.
pub fn is_secret(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n == "DB_USER" || ["PASSWORD", "PASS", "SECRET", "TOKEN", "SALT", "KEY", "AUTH", "CREDENTIAL", "PRIVATE"].iter().any(|w| n.contains(w))
}

/// Unquote a PHP string literal ('…' or "…"), undoing the common escapes.
fn unquote(raw: &str) -> String {
    let raw = raw.trim();
    let quote = match raw.chars().next() {
        Some(q @ ('\'' | '"')) if raw.len() >= 2 && raw.ends_with(q) => q,
        _ => return raw.to_string(),
    };
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(n) if n == quote || n == '\\' => out.push(n),
            Some('n') if quote == '"' => out.push('\n'),
            Some('t') if quote == '"' => out.push('\t'),
            Some(n) => {
                out.push('\\');
                out.push(n);
            }
            None => out.push('\\'),
        }
    }
    out
}

impl WpConfig {
    /// Parse the text of a wp-config.php.
    pub fn parse(text: &str) -> WpConfig {
        let text = match pattern!(r"(?s:/\*.*?\*/)|(?m:^[ \t]*(?://|#)[^\n]*)") {
            Some(re) => re.replace_all(text, "").into_owned(),
            None => text.to_string(),
        };
        let mut constants = BTreeMap::new();
        let define = pattern!(
            r#"(?is)\bdefine\s*\(\s*(?:'([A-Za-z0-9_]+)'|"([A-Za-z0-9_]+)")\s*,\s*('(?:[^'\\]|\\.)*'|"(?:[^"\\]|\\.)*"|[^;]*?)\s*(?:,\s*(?:true|false)\s*)?\)\s*;"#
        );
        for c in define.into_iter().flat_map(|re| re.captures_iter(&text)) {
            let Some(name) = c.get(1).or_else(|| c.get(2)) else { continue };
            let value = c.get(3).map(|m| unquote(m.as_str())).unwrap_or_default();
            constants.entry(name.as_str().to_string()).or_insert(value);
        }
        let table_prefix = pattern!(r#"\$table_prefix\s*=\s*(?:'([^']*)'|"([^"]*)")"#)
            .and_then(|re| re.captures(&text))
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "wp_".into());
        WpConfig { constants, table_prefix, path: PathBuf::new() }
    }

    /// Find and read the root's wp-config.php. WordPress also accepts it one folder up, when that
    /// folder isn't itself another WordPress install.
    pub fn load(root: &Path) -> Result<WpConfig, ToolError> {
        let path = locate(root).ok_or_else(|| {
            ToolError::new(ErrorCode::NotFound, format!("No wp-config.php in {} or the folder above it.", root.display()))
                .with_remediation("Choose the WordPress folder: the one with wp-config.php and wp-content/.")
        })?;
        let bytes = build_wp_platform::fs::read_file_capped(&path, MAX_CONFIG)?;
        let mut config = WpConfig::parse(&String::from_utf8_lossy(&bytes));
        config.path = path;
        Ok(config)
    }

    /// The constant's value, when it isn't a secret.
    pub fn public(&self, name: &str) -> Option<&str> {
        if is_secret(name) { None } else { self.constants.get(name).map(String::as_str) }
    }

    /// Names with their values, secrets replaced by `"(hidden)"`; safe to show and store.
    pub fn public_view(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in &self.constants {
            let shown = if is_secret(k) || (k == "DB_HOST" && v.contains('@')) { "(hidden)".to_string() } else { v.clone() };
            m.insert(k.clone(), Value::String(shown));
        }
        json!({"constants": m, "table_prefix": self.table_prefix})
    }

    /// Every secret value long enough to search for (outputs are checked for none of them). A
    /// value written as code (`getenv_docker('WORDPRESS_AUTH_KEY', 'a1b2…')`) gives the long
    /// string literals inside it that aren't environment variable names.
    pub fn secret_values(&self) -> Vec<String> {
        let mut out = Vec::new();
        for v in self.constants.iter().filter(|(k, _)| is_secret(k)).map(|(_, v)| v) {
            if !looks_like_code(v) {
                if v.chars().count() >= 6 {
                    out.push(v.clone());
                }
                continue;
            }
            let literals = pattern!(r#"'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)""#);
            for c in literals.into_iter().flat_map(|re| re.captures_iter(v)) {
                let Some(lit) = c.get(1).or_else(|| c.get(2)).map(|m| m.as_str()) else { continue };
                let env_name = lit.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_');
                if lit.chars().count() >= 16 && !env_name {
                    out.push(lit.to_string());
                }
            }
        }
        out
    }

    /// The database login, when wp-config.php gives one as plain strings.
    pub fn db(&self) -> Option<DbLogin> {
        let get = |k: &str| self.constants.get(k).filter(|v| !looks_like_code(v)).cloned();
        Some(DbLogin {
            name: get("DB_NAME")?,
            user: get("DB_USER")?,
            password: get("DB_PASSWORD").unwrap_or_default(),
            host: get("DB_HOST").unwrap_or_else(|| "localhost".into()),
        })
    }

    /// The table prefix, when it's safe to put in SQL (letters, digits and `_`).
    pub fn safe_prefix(&self) -> Option<&str> {
        let p = self.table_prefix.as_str();
        (!p.is_empty() && p.len() <= 64 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(p)
    }
}

/// A value that's a PHP expression (`getenv('X')`, a constant), not a literal.
fn looks_like_code(v: &str) -> bool {
    v.contains('(') && v.contains(')')
}

/// Where the root's wp-config.php is.
pub fn locate(root: &Path) -> Option<PathBuf> {
    let here = root.join("wp-config.php");
    if here.is_file() {
        return Some(here);
    }
    let parent = root.parent()?;
    let up = parent.join("wp-config.php");
    (up.is_file() && !parent.join("wp-settings.php").is_file()).then_some(up)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?php
// define('IGNORED', 'commented');
/* define('ALSO_IGNORED', 'x'); */
define( 'DB_NAME', 'local' );
define( 'DB_USER', 'root' );
define( 'DB_PASSWORD', 'p@ss\'word' );
define( 'DB_HOST', 'localhost:10005' );
define('AUTH_KEY',         'abcdefghijklmnop');
define("WP_HOME", "http://localhost:8080");
define( 'WP_DEBUG', false );
define( 'WP_ENVIRONMENT_TYPE', getenv('WP_ENV') );
$table_prefix = 'wpx_';
"#;

    #[test]
    fn reads_constants_and_prefix_and_hides_secrets() {
        let c = WpConfig::parse(SAMPLE);
        assert_eq!(c.constants.get("DB_NAME").map(String::as_str), Some("local"));
        assert_eq!(c.constants.get("DB_PASSWORD").map(String::as_str), Some("p@ss'word"));
        assert_eq!(c.constants.get("WP_HOME").map(String::as_str), Some("http://localhost:8080"));
        assert_eq!(c.constants.get("WP_DEBUG").map(String::as_str), Some("false"));
        assert!(!c.constants.contains_key("IGNORED") && !c.constants.contains_key("ALSO_IGNORED"));
        assert_eq!(c.table_prefix, "wpx_");
        assert_eq!(c.safe_prefix(), Some("wpx_"));
        let view = c.public_view().to_string();
        assert!(!view.contains("p@ss") && !view.contains("abcdefghijklmnop") && !view.contains("\"root\""), "{view}");
        assert!(view.contains("WP_HOME") && view.contains("localhost:8080"));
        let secrets = c.secret_values();
        assert!(secrets.contains(&"abcdefghijklmnop".to_string()) && secrets.contains(&"p@ss'word".to_string()));
        let db = c.db().unwrap();
        assert_eq!((db.name.as_str(), db.host.as_str()), ("local", "localhost:10005"));
        assert!(!format!("{db:?}").contains("p@ss"));
        assert!(!format!("{c:?}").contains("p@ss"));
    }

    #[test]
    fn a_hostile_prefix_is_never_used_in_sql() {
        let c = WpConfig::parse("<?php $table_prefix = 'wp_; DROP TABLE x; --';");
        assert_eq!(c.safe_prefix(), None);
    }

    #[test]
    fn secrets_written_as_code_are_still_found() {
        // The official Docker image's wp-config.php.
        let c = WpConfig::parse(
            "<?php\ndefine( 'AUTH_KEY', getenv_docker('WORDPRESS_AUTH_KEY', 'a1b2c3d4e5f6a7b8c9d0e1f2') );\ndefine( 'DB_PASSWORD', getenv_docker('WORDPRESS_DB_PASSWORD', 'example password') );\n",
        );
        let s = c.secret_values();
        assert!(s.contains(&"a1b2c3d4e5f6a7b8c9d0e1f2".to_string()), "{s:?}");
        assert!(!s.iter().any(|v| v.starts_with("WORDPRESS_")), "environment variable names aren't secrets");
        assert!(c.db().is_none(), "a login written as code isn't used");
    }
}
