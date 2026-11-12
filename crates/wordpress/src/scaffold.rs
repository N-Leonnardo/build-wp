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

/// What [`write_pages`] wrote.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PagesWritten {
    /// Path → component file, for every page.
    pub pages: Vec<(String, String)>,
    /// Template → component file, for every example post's template.
    pub templates: Vec<(String, String)>,
    /// Component files written now (the others were already there and are kept).
    pub written: Vec<String>,
}

/// A JavaScript string literal (JSON's quoting is valid JavaScript).
fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// One line of a `//` comment: no line breaks.
fn comment(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

/// A component name from words (`/about-us/team/` → `AboutUsTeam`), unique among `taken`.
pub fn component_name(words: &str, fallback: &str, taken: &mut std::collections::BTreeSet<String>) -> String {
    let mut name: String = words
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase()).unwrap_or_default()
        })
        .collect();
    if name.is_empty() {
        name = fallback.to_string();
    }
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name = format!("Page{name}");
    }
    name.truncate(60);
    let base = name.clone();
    let mut n = 2;
    while !taken.insert(name.clone()) {
        name = format!("{base}{n}");
        n += 1;
    }
    name
}

fn page_stub(route: &crate::routes::Route, name: &str) -> String {
    let heading = route.display_name();
    let source = format!(
        "// {} — rebuilt from {} (WordPress template: {}).\n// Match how the original renders: its HTML is in {} and its screenshots in .build-wp/capture/.\n",
        comment(&heading),
        comment(&route.url),
        comment(&route.template),
        comment(route.snapshot.as_deref().unwrap_or(".build-wp/pages/")),
    );
    if route.template == "home" {
        // The posts page: its list comes from the database.
        return format!(
            "import {{ useEffect, useState }} from 'react';\nimport {{ api }} from '../../shared/api.js';\nimport Layout from '../components/Layout.jsx';\nimport Pagination from '../components/Pagination.jsx';\nimport PostList from '../components/PostList.jsx';\n\n{source}// It lists the posts, which come from the database (the API), a page at a time.\nexport default function {name}({{ page = 1 }}) {{\n  const [result, setResult] = useState(null);\n  useEffect(() => {{\n    api(`/api/content?type=post&page=${{page}}`).then(setResult).catch(() => setResult({{ items: [] }}));\n  }}, [page]);\n  return (\n    <Layout>\n      <header className=\"page-header\">\n        <h1 className=\"page-title\">{{{}}}</h1>\n      </header>\n      <PostList items={{result?.items ?? []}} />\n      <Pagination pagination={{result?.pagination}} />\n    </Layout>\n  );\n}}\n",
            js(&heading)
        );
    }
    format!(
        "import Layout from '../components/Layout.jsx';\n\n{source}export default function {name}() {{\n  return (\n    <Layout>\n      <article className=\"page type-page status-publish\">\n        <header className=\"entry-header\">\n          <h1 className=\"entry-title\">{{{}}}</h1>\n        </header>\n        <div className=\"entry-content\" />\n      </article>\n    </Layout>\n  );\n}}\n",
        js(&heading)
    )
}

fn template_stub(route: &crate::routes::Route, name: &str) -> String {
    format!(
        "import Single from './Single.jsx';\n\n// The {} template: every post of this type is shown with it, its content coming from the\n// database (the API). Rebuilt from the example {} — match how it renders: its HTML is in\n// {} and its screenshots in .build-wp/capture/.\nexport default function {name}(props) {{\n  return <Single {{...props}} />;\n}}\n",
        comment(&route.template),
        comment(&route.url),
        comment(route.snapshot.as_deref().unwrap_or(".build-wp/pages/")),
    )
}

/// Write a React page for every page in `routes` (kept when already there), a template for the
/// first example of each post template, and the two lists the client loads them from
/// (`client/src/site/pages/index.js` and `client/src/site/templates/site.js`, always rewritten).
pub fn write_pages(out: &Path, routes: &crate::routes::Routes) -> Result<PagesWritten, ToolError> {
    let mut result = PagesWritten::default();
    let mut taken = std::collections::BTreeSet::new();
    let mut entries = Vec::new();
    for route in routes.pages() {
        let words = if route.path.trim_matches('/').is_empty() { "front page" } else { route.path.as_str() };
        let name = component_name(words, "Page", &mut taken);
        let file = format!("client/src/site/pages/{name}.jsx");
        if !out.join(&file).exists() {
            build_wp_platform::fs::write_atomic(&out.join(&file), page_stub(route, &name).as_bytes())?;
            result.written.push(file.clone());
        }
        entries.push(format!(
            "  {{ path: {}, title: {}, documentTitle: {}, template: {}, bodyClass: {}, paged: {}, load: () => import('./{name}.jsx') }},",
            js(&route.path),
            js(&route.display_name()),
            js(&route.title),
            js(&route.template),
            js(&route.body_classes.join(" ")),
            route.template == "home",
        ));
        result.pages.push((route.path.clone(), file));
    }
    let pages_js = format!(
        "// Written by Build WP from .build-wp/routes.json: every page of the original site, each its own\n// React page loaded when it's visited. Edit the pages themselves; this list is rewritten.\nexport const pages = [\n{}\n];\n",
        entries.join("\n")
    );
    build_wp_platform::fs::write_atomic(&out.join("client/src/site/pages/index.js"), pages_js.as_bytes())?;

    let mut seen = std::collections::BTreeSet::new();
    let mut template_entries = Vec::new();
    let mut taken_templates = std::collections::BTreeSet::from(["Single".to_string(), "Page".to_string(), "Archive".to_string(), "Index".to_string()]);
    for route in routes.examples() {
        if !seen.insert(route.template.clone()) {
            continue;
        }
        let name = component_name(&route.template, "Template", &mut taken_templates);
        let file = format!("client/src/site/templates/{name}.jsx");
        if !out.join(&file).exists() {
            build_wp_platform::fs::write_atomic(&out.join(&file), template_stub(route, &name).as_bytes())?;
            result.written.push(file.clone());
        }
        template_entries.push(format!("  {}: lazy(() => import('./{name}.jsx')),", js(&route.template)));
        result.templates.push((route.template.clone(), file));
    }
    let site_js = format!(
        "import {{ lazy }} from 'react';\n\n// Written by Build WP from the example posts: the template each post type is shown with.\n// Edit the templates themselves; this list is rewritten.\nexport const siteTemplates = {{\n{}\n}};\n",
        template_entries.join("\n")
    );
    build_wp_platform::fs::write_atomic(&out.join("client/src/site/templates/site.js"), site_js.as_bytes())?;
    Ok(result)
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
            "client/src/admin/pages/Comments.jsx",
            "client/src/site/staticPages.js",
            "client/src/site/pages/index.js",
            "client/src/site/templates/site.js",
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

    fn route(path: &str, template: &str, role: crate::routes::Role, title: &str) -> crate::routes::Route {
        crate::routes::Route {
            url: format!("http://localhost:8089{path}"),
            path: path.into(),
            template: template.into(),
            role,
            status: 200,
            title: title.into(),
            name: None,
            object_id: Some(1),
            builder: None,
            sources: vec![],
            visual: true,
            body_classes: vec!["page".into(), "page-id-1".into()],
            snapshot: Some(format!(".build-wp/pages/{}", crate::routes::snapshot_name(path))),
            html: String::new(),
        }
    }

    #[test]
    fn writes_a_react_page_per_page_and_a_template_per_example() {
        use crate::routes::Role;
        let tmp = tempfile::tempdir().unwrap();
        let routes = crate::routes::finish(
            "http://localhost:8089/".into(),
            vec![
                route("/", "front-page", Role::Page, "Demo Shop – Just a demo"),
                route("/about-us/", "page", Role::Page, "About \"Us\" {x} – Demo Shop"),
                route("/about-us/team/", "page", Role::Page, "Team – Demo Shop"),
                route("/blog/", "home", Role::Page, "Blog – Demo Shop"),
                route("/hello-world/", "single-post", Role::Example, "Hello world! – Demo Shop"),
                route("/event/launch/", "single-event", Role::Example, "Launch – Demo Shop"),
            ],
            vec![],
            vec![],
        );
        let w = write_pages(tmp.path(), &routes).unwrap();
        let files: Vec<&str> = w.pages.iter().map(|(_, f)| f.as_str()).collect();
        assert_eq!(
            files,
            [
                "client/src/site/pages/FrontPage.jsx",
                "client/src/site/pages/AboutUs.jsx",
                "client/src/site/pages/AboutUsTeam.jsx",
                "client/src/site/pages/Blog.jsx"
            ]
        );
        let templates: Vec<&str> = w.templates.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(templates, ["single-event", "single-post"]);
        let about = std::fs::read_to_string(tmp.path().join("client/src/site/pages/AboutUs.jsx")).unwrap();
        assert!(about.contains(r#"{"About \"Us\" {x}"}"#), "the title is a string, never JSX: {about}");
        assert!(about.contains(".build-wp/pages/about-us.html"));
        let blog = std::fs::read_to_string(tmp.path().join("client/src/site/pages/Blog.jsx")).unwrap();
        assert!(blog.contains("/api/content?type=post"), "the posts page lists posts from the database");
        let index = std::fs::read_to_string(tmp.path().join("client/src/site/pages/index.js")).unwrap();
        assert!(index.contains(r#"path: "/about-us/team/""#) && index.contains("import('./AboutUsTeam.jsx')") && index.contains("paged: true"), "{index}");
        let site = std::fs::read_to_string(tmp.path().join("client/src/site/templates/site.js")).unwrap();
        assert!(site.contains(r#""single-post": lazy(() => import('./SinglePost.jsx'))"#), "{site}");
        // A page the builder has changed is kept; the lists are rewritten.
        std::fs::write(tmp.path().join("client/src/site/pages/AboutUs.jsx"), "changed").unwrap();
        let again = write_pages(tmp.path(), &routes).unwrap();
        assert!(again.written.is_empty());
        assert_eq!(std::fs::read_to_string(tmp.path().join("client/src/site/pages/AboutUs.jsx")).unwrap(), "changed");
    }
}
