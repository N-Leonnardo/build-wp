//! The output folder's layout: the generated app (`client/`, `server/`, `docker-compose.yml`), the
//! exported content the seed loads (`content/`), the ledger (`inventory.json`) and what Build WP
//! studied (`.build-wp/`).

use build_wp_evidence::ToolError;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Layout {
        Layout { root: root.into() }
    }

    /// The exported content the seed script loads (and `schema.json`).
    pub fn content(&self) -> PathBuf {
        self.root.join("content")
    }

    /// Media files the server serves under `/wp-content/uploads/`.
    pub fn uploads(&self) -> PathBuf {
        self.root.join("server").join("uploads")
    }

    /// What Build WP studied: routes, core map, captures.
    pub fn study(&self) -> PathBuf {
        self.root.join(".build-wp")
    }

    pub fn ledger(&self) -> PathBuf {
        self.root.join(crate::inventory::FILE_NAME)
    }

    pub fn routes(&self) -> PathBuf {
        self.study().join(crate::routes::FILE_NAME)
    }

    pub fn core_map(&self) -> PathBuf {
        self.study().join("core-map.json")
    }

    pub fn schema(&self) -> PathBuf {
        self.content().join(crate::schema::FILE_NAME)
    }
}

/// A folder name from a site's name or address: lower-case letters, digits and `-`.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_matches('-').chars().take(60).collect::<String>();
    if s.is_empty() { "site".into() } else { s }
}

/// Where a rebuild goes unless the person picks a folder: `build-wp/output/<site>` next to the
/// WordPress folder (the app and the site usually sit side by side).
pub fn default_output(wp_root: &Path, site: &str) -> PathBuf {
    let parent = wp_root.parent().unwrap_or(wp_root);
    parent.join("build-wp").join("output").join(slug(site))
}

/// Check an output folder against the WordPress root: never the root itself, never a folder the
/// root sits in (the ledger would list the rebuild as part of the site).
pub fn check(output: &Path, wp_root: Option<&Path>) -> Result<PathBuf, ToolError> {
    if output.as_os_str().is_empty() || output.is_relative() {
        return Err(ToolError::invalid("The output folder must be an absolute path.").with_remediation("Choose a folder for the rebuilt site."));
    }
    let out = canonical_or_self(output);
    if let Some(root) = wp_root {
        let root = canonical_or_self(root);
        if out == root || root.starts_with(&out) {
            return Err(ToolError::invalid(format!("{} holds the WordPress site itself.", out.display()))
                .with_remediation("Choose an empty folder outside the WordPress folder (or one inside it, which is left out of the study)."));
        }
    }
    Ok(out)
}

/// The canonical path, or the path as given when it doesn't exist yet (its existing ancestor is
/// canonicalised so comparisons hold on macOS's /private/var).
fn canonical_or_self(p: &Path) -> PathBuf {
    if let Ok(c) = p.canonicalize() {
        return c;
    }
    let mut missing = Vec::new();
    let mut cur = p.to_path_buf();
    while !cur.exists() {
        let Some(name) = cur.file_name().map(|n| n.to_os_string()) else { return p.to_path_buf() };
        missing.push(name);
        if !cur.pop() {
            return p.to_path_buf();
        }
    }
    let mut base = cur.canonicalize().unwrap_or(cur);
    for m in missing.into_iter().rev() {
        base.push(m);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_defaults() {
        assert_eq!(slug("My Shop — Home!"), "my-shop-home");
        assert_eq!(slug("http://localhost:8080"), "http-localhost-8080");
        assert_eq!(slug("***"), "site");
        assert_eq!(default_output(Path::new("/x/sites/shop"), "Shop"), PathBuf::from("/x/sites/build-wp/output/shop"));
    }

    #[test]
    fn refuses_the_site_itself_or_a_folder_holding_it() {
        let tmp = tempfile::tempdir().unwrap();
        let site = tmp.path().join("site");
        std::fs::create_dir_all(&site).unwrap();
        assert!(check(&site, Some(&site)).is_err());
        assert!(check(tmp.path(), Some(&site)).is_err());
        assert!(check(&site.join("rebuild"), Some(&site)).is_ok());
        assert!(check(&tmp.path().join("out/new"), Some(&site)).is_ok());
        assert!(check(Path::new("relative"), None).is_err());
    }
}
