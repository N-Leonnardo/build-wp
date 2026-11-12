//! The coverage ledger (`inventory.json`): every file under the WordPress root, listed before any
//! is read, each with its role and status (`listed`, `read`, `mapped` or `skipped` with a reason).
//! The rewrite isn't finished while a custom text file is still only `listed`.

use crate::root::slash_path;
use build_wp_evidence::{ErrorCode, ToolError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The most files a root may hold before the walk stops (a backup folder of millions).
pub const MAX_FILES: usize = 1_000_000;
/// The stack this ledger's rewrite targets.
pub const ACTIVE_TARGET: &str = "react-node-mongodb";
/// Where the ledger lives in the output folder.
pub const FILE_NAME: &str = "inventory.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Core,
    Config,
    Theme,
    Plugin,
    MuPlugin,
    Upload,
    Content,
    Language,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Listed,
    Read,
    Mapped,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Relative to the WordPress root, forward slashes.
    pub path: String,
    pub role: Role,
    pub status: Status,
    /// Why a file was skipped: `binary`, `symlink`, `vendored`, `vcs` or `large`.
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreApi {
    pub name: String,
    pub detail: String,
    pub source: String,
    #[serde(default)]
    pub line: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub wordpress_root: String,
    pub output_root: String,
    #[serde(default)]
    pub wp_version: Option<String>,
    pub active_target: String,
    /// `unknown` until the content is exported (`exported`) or a dump is found (`present`).
    pub database_content: String,
    pub files: Vec<FileEntry>,
    #[serde(default)]
    pub core_apis: Vec<CoreApi>,
    #[serde(default)]
    pub gaps: Vec<String>,
}

const TEXT_EXT: &[&str] = &[
    "php", "js", "jsx", "mjs", "cjs", "ts", "tsx", "css", "scss", "sass", "less", "json", "html", "htm", "xml", "txt", "md", "pot", "po", "svg", "sql", "yml",
    "yaml", "twig", "ini", "inc", "phtml", "htaccess", "csv", "map", "lock", "neon", "dist", "conf",
];

/// The role a root-relative path plays.
pub fn role_of(rel: &str) -> Role {
    let lower = rel.to_ascii_lowercase();
    let top_file = !rel.contains('/');
    if lower.starts_with("wp-admin/") || lower.starts_with("wp-includes/") {
        return Role::Core;
    }
    if top_file && matches!(lower.as_str(), "wp-config.php" | "wp-config-sample.php" | ".htaccess" | ".user.ini" | "php.ini") {
        return Role::Config;
    }
    if top_file
        && (lower == "index.php"
            || lower == "xmlrpc.php"
            || lower == "license.txt"
            || lower == "readme.html"
            || (lower.starts_with("wp-") && lower.ends_with(".php")))
    {
        return Role::Core;
    }
    if lower.ends_with(".sql") || lower.ends_with(".sql.gz") {
        return Role::Content;
    }
    if let Some(rest) = lower.strip_prefix("wp-content/") {
        if rest.starts_with("themes/") {
            return Role::Theme;
        }
        if rest.starts_with("plugins/") {
            return Role::Plugin;
        }
        if rest.starts_with("mu-plugins/") {
            return Role::MuPlugin;
        }
        if rest.starts_with("uploads/") {
            return Role::Upload;
        }
        if rest.starts_with("languages/") {
            return Role::Language;
        }
        if !rest.contains('/') && crate::root::DROP_INS.contains(&rest) {
            return Role::Plugin;
        }
    }
    Role::Other
}

/// Whether the role's text files must be read (custom code).
pub fn is_custom(role: Role) -> bool {
    matches!(role, Role::Theme | Role::Plugin | Role::MuPlugin)
}

/// Whether a path is a third-party tree or minified copy.
pub fn is_vendored(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    l.contains("/node_modules/") || l.contains("/vendor/") || l.contains("/bower_components/") || l.ends_with(".min.js") || l.ends_with(".min.css")
}

/// Whether the file is text: a known extension, or no extension and no NUL in its start.
pub fn is_text(path: &Path) -> bool {
    match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()) {
        Some(e) => TEXT_EXT.contains(&e.as_str()),
        None => {
            use std::io::Read as _;
            let Ok(mut f) = std::fs::File::open(path) else { return false };
            let mut buf = [0u8; 4096];
            let n = f.read(&mut buf).unwrap_or(0);
            n > 0 && !buf[..n].contains(&0) && std::str::from_utf8(&buf[..n]).is_ok()
        }
    }
}

fn is_wxr(path: &Path) -> bool {
    use std::io::Read as _;
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")) {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = vec![0u8; 16 * 1024];
    let n = f.read(&mut buf).unwrap_or(0);
    String::from_utf8_lossy(&buf[..n]).contains("wp:wxr_version")
}

/// Walk the root and build a fresh ledger, merged with `previous` (statuses already reached are
/// kept for files still present). Symlinks are recorded, never followed.
pub fn build(root: &Path, output: &Path, wp_version: Option<String>, previous: Option<&Ledger>, cancel: &dyn Fn() -> bool) -> Result<Ledger, ToolError> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancel() {
            return Err(ToolError::cancelled());
        }
        let entries = std::fs::read_dir(&dir).map_err(|e| ToolError::io(dir.display(), e))?;
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path == output || path.starts_with(output) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            let rel = path.strip_prefix(root).map(slash_path).unwrap_or_default();
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if files.len() >= MAX_FILES {
                return Err(ToolError::new(ErrorCode::OverLimit, format!("{} holds more than {MAX_FILES} files.", root.display()))
                    .with_remediation("Move backups and caches out of the WordPress folder, then try again."));
            }
            let mut role = role_of(&rel);
            if role == Role::Other && is_wxr(&path) {
                role = Role::Content;
            }
            let (status, reason) = if meta.file_type().is_symlink() {
                (Status::Skipped, "symlink")
            } else if rel.split('/').any(|p| matches!(p, ".git" | ".svn" | ".hg")) {
                (Status::Skipped, "vcs")
            } else if role == Role::Core {
                (Status::Listed, "")
            } else if !is_text(&path) {
                (Status::Skipped, "binary")
            } else if is_vendored(&rel) {
                (Status::Skipped, "vendored")
            } else {
                (Status::Listed, "")
            };
            files.push(FileEntry { path: rel, role, status, reason: reason.into() });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut ledger = Ledger {
        wordpress_root: root.display().to_string(),
        output_root: output.display().to_string(),
        wp_version,
        active_target: ACTIVE_TARGET.into(),
        database_content: "unknown".into(),
        files,
        core_apis: Vec::new(),
        gaps: Vec::new(),
    };
    if let Some(prev) = previous {
        let before: BTreeMap<&str, &FileEntry> = prev.files.iter().map(|f| (f.path.as_str(), f)).collect();
        for f in &mut ledger.files {
            if let Some(p) = before.get(f.path.as_str())
                && f.status == Status::Listed
                && matches!(p.status, Status::Read | Status::Mapped)
            {
                f.status = p.status;
            }
        }
        ledger.core_apis = prev.core_apis.clone();
        if prev.database_content != "unknown" {
            ledger.database_content = prev.database_content.clone();
        }
    }
    if ledger.database_content == "unknown" && ledger.files.iter().any(|f| f.role == Role::Content) {
        ledger.database_content = "present".into();
    }
    ledger.refresh_gaps();
    Ok(ledger)
}

/// What each count of the ledger is, for reports.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub listed: usize,
    pub custom_read: usize,
    pub custom_skipped: usize,
    pub custom_unread: usize,
    pub core_mapped: usize,
    pub core_unmapped: usize,
    pub by_role: BTreeMap<String, usize>,
    pub gaps: usize,
}

impl Ledger {
    pub fn counts(&self) -> Counts {
        let mut c = Counts { listed: self.files.len(), gaps: self.gaps.len(), ..Counts::default() };
        for f in &self.files {
            let role = serde_json::to_value(f.role).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            *c.by_role.entry(role).or_default() += 1;
            if is_custom(f.role) {
                match f.status {
                    Status::Read => c.custom_read += 1,
                    Status::Skipped => c.custom_skipped += 1,
                    _ => c.custom_unread += 1,
                }
            }
            if f.role == Role::Core {
                if f.status == Status::Mapped || f.status == Status::Read { c.core_mapped += 1 } else { c.core_unmapped += 1 }
            }
        }
        c
    }

    /// The gaps that follow from the ledger itself.
    pub fn refresh_gaps(&mut self) {
        self.gaps.retain(|g| !g.starts_with("ledger:"));
        if self.database_content == "unknown" {
            self.gaps.push(
                "ledger: posts, pages, menus and options live in MySQL and aren't in the file tree; export them (wp_content_export) or add a SQL dump or WXR export."
                    .into(),
            );
        }
        let unread = self.files.iter().filter(|f| is_custom(f.role) && f.status == Status::Listed).count();
        if unread > 0 {
            self.gaps.push(format!("ledger: {unread} custom text files are listed but not read yet (run wp_core_map)."));
        }
    }

    /// Mark these root-relative paths read.
    pub fn mark_read<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        let set: std::collections::BTreeSet<&str> = paths.into_iter().collect();
        for f in &mut self.files {
            if set.contains(f.path.as_str()) && f.status == Status::Listed {
                f.status = Status::Read;
            }
        }
    }

    /// Mark every core file mapped (the core map recorded the version and the APIs custom code calls).
    pub fn mark_core_mapped(&mut self) {
        for f in &mut self.files {
            if f.role == Role::Core && f.status == Status::Listed {
                f.status = if f.path == "wp-includes/version.php" { Status::Read } else { Status::Mapped };
            }
        }
    }

    pub fn load(path: &Path) -> Option<Ledger> {
        let bytes = build_wp_platform::fs::read_file_capped(path, 512 * 1024 * 1024).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save(&self, path: &Path) -> Result<(), ToolError> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| ToolError::internal(e.to_string()))?;
        build_wp_platform::fs::write_atomic(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::tests::fake_site;

    #[test]
    fn lists_every_file_with_its_role_and_status() {
        let tmp = tempfile::tempdir().unwrap();
        let site = tmp.path().join("site");
        fake_site(&site);
        let out = site.join("rebuild");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("ignored.txt"), "inside the output").unwrap();
        let l = build(&site, &out, Some("6.6.1".into()), None, &|| false).unwrap();
        let find = |p: &str| l.files.iter().find(|f| f.path == p).unwrap();
        assert!(l.files.iter().all(|f| !f.path.starts_with("rebuild/")), "the output folder isn't part of the site");
        assert_eq!(find("wp-admin/index.php").role, Role::Core);
        assert_eq!(find("wp-login.php").role, Role::Core);
        assert_eq!(find("wp-config.php").role, Role::Config);
        assert_eq!(find("wp-content/themes/base/functions.php").status, Status::Listed);
        assert_eq!(
            (find("wp-content/themes/base/assets/logo.png").status, find("wp-content/themes/base/assets/logo.png").reason.as_str()),
            (Status::Skipped, "binary")
        );
        assert_eq!(find("wp-content/themes/base/node_modules/x/index.js").reason, "vendored");
        assert_eq!(find("wp-content/plugins/forms/js/app.min.js").reason, "vendored");
        assert_eq!(find("wp-content/object-cache.php").role, Role::Plugin);
        assert_eq!(find("wp-content/uploads/2024/05/photo.jpg").role, Role::Upload);
        assert_eq!(find("backup.sql").role, Role::Content);
        assert_eq!(l.database_content, "present");
        let c = l.counts();
        assert!(c.custom_unread > 0 && c.core_unmapped == 4, "{c:?}");
    }

    #[cfg(unix)]
    #[test]
    fn records_symlinks_without_following_them() {
        let tmp = tempfile::tempdir().unwrap();
        fake_site(tmp.path());
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("wp-content/linked")).unwrap();
        let l = build(tmp.path(), &tmp.path().join("out"), None, None, &|| false).unwrap();
        let link = l.files.iter().find(|f| f.path == "wp-content/linked").unwrap();
        assert_eq!((link.status, link.reason.as_str()), (Status::Skipped, "symlink"));
        assert!(!l.files.iter().any(|f| f.path.contains("secret.txt")));
    }

    #[test]
    fn a_rebuilt_ledger_keeps_what_was_read() {
        let tmp = tempfile::tempdir().unwrap();
        fake_site(tmp.path());
        let out = tmp.path().join("out");
        let mut first = build(tmp.path(), &out, None, None, &|| false).unwrap();
        first.mark_read(["wp-content/themes/base/functions.php"]);
        first.mark_core_mapped();
        let again = build(tmp.path(), &out, None, Some(&first), &|| false).unwrap();
        assert_eq!(again.files.iter().find(|f| f.path == "wp-content/themes/base/functions.php").unwrap().status, Status::Read);
        assert_eq!(again.files.iter().find(|f| f.path == "wp-includes/version.php").unwrap().status, Status::Read);
        assert_eq!(again.counts().core_unmapped, 0);
    }
}
