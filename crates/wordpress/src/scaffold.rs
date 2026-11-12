//! The React + Node + MongoDB skeleton every rebuild starts from: the server (Express, Mongoose,
//! the resolver that maps an address to its template and content, the admin API with logins and
//! roles, forms, comments, members), the site client (React Router with one lazily loaded
//! template per WordPress template), the admin portal, the seed script that loads `content/`,
//! and Docker. The builder fills in the templates, components and styles; the contract between
//! client and server stays as written here.

use build_wp_evidence::ToolError;
use serde::Serialize;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/scaffold_files.rs"));

/// Values put into the skeleton's text files.
#[derive(Debug, Clone)]
pub struct Vars {
    pub site_title: String,
    pub site_slug: String,
    pub original_url: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Written {
    pub written: Vec<String>,
    /// Files already there, left as they are (the builder may have changed them).
    pub kept: Vec<String>,
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn is_text(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or_default();
    matches!(ext, "js" | "jsx" | "mjs" | "cjs" | "json" | "html" | "css" | "md" | "yml" | "yaml" | "conf" | "example" | "gitignore" | "dockerignore" | "txt")
        || path.ends_with("Dockerfile")
}

/// Fill in the placeholders of one text file.
fn fill(path: &str, text: &str, vars: &Vars) -> String {
    let title = if path.ends_with(".html") || path.ends_with(".md") { escape_html(&vars.site_title) } else { vars.site_slug.clone() };
    text.replace("__SITE_SLUG__", &vars.site_slug).replace("__SITE_TITLE__", &title).replace("__ORIGINAL_URL__", &vars.original_url)
}

/// Write the skeleton into `out`. Existing files are kept unless `force`.
pub fn write(out: &Path, vars: &Vars, force: bool) -> Result<Written, ToolError> {
    let mut result = Written::default();
    for (rel, bytes) in FILES {
        let dest = out.join(rel);
        if dest.exists() && !force {
            result.kept.push((*rel).to_string());
            continue;
        }
        let data: Vec<u8> = if is_text(rel) {
            match std::str::from_utf8(bytes) {
                Ok(text) => fill(rel, text, vars).into_bytes(),
                Err(_) => bytes.to_vec(),
            }
        } else {
            bytes.to_vec()
        };
        build_wp_platform::fs::write_atomic(&dest, &data)?;
        result.written.push((*rel).to_string());
    }
    Ok(result)
}

/// Every file the skeleton has.
pub fn files() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(p, _)| *p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        Vars { site_title: "Tom & Jerry's <Shop>".into(), site_slug: "tom-jerry".into(), original_url: "http://localhost:8080/".into() }
    }

    #[test]
    fn the_skeleton_has_its_parts() {
        let all: Vec<&str> = files().collect();
        for must in [
            "docker-compose.yml",
            ".env.example",
            "package.json",
            "server/package.json",
            "server/src/app.js",
            "server/src/lib/resolve.js",
            "server/scripts/seed.js",
            "client/package.json",
            "client/index.html",
            "client/admin/index.html",
            "client/src/site/templates/index.js",
            "client/src/admin/App.jsx",
        ] {
            assert!(all.contains(&must), "{must} missing from {all:?}");
        }
    }

    #[test]
    fn writes_fills_and_keeps_existing_files() {
        let tmp = tempfile::tempdir().unwrap();
        let first = write(tmp.path(), &vars(), false).unwrap();
        assert!(first.kept.is_empty() && !first.written.is_empty());
        let html = std::fs::read_to_string(tmp.path().join("client/index.html")).unwrap();
        assert!(html.contains("Tom &amp; Jerry&#39;s &lt;Shop&gt;") && !html.contains("__SITE_TITLE__"), "{html}");
        let pkg = std::fs::read_to_string(tmp.path().join("package.json")).unwrap();
        assert!(pkg.contains("\"tom-jerry\""), "{pkg}");
        std::fs::write(tmp.path().join("client/index.html"), "changed by the builder").unwrap();
        let again = write(tmp.path(), &vars(), false).unwrap();
        assert!(again.written.is_empty() && again.kept.contains(&"client/index.html".to_string()));
        assert_eq!(std::fs::read_to_string(tmp.path().join("client/index.html")).unwrap(), "changed by the builder");
        let env = std::fs::read_to_string(tmp.path().join(".env.example")).unwrap();
        for line in env.lines().filter(|l| l.contains("SECRET") || l.contains("PASSWORD")) {
            assert!(line.trim_end().ends_with('='), "secrets start empty: {line}");
        }
    }
}
