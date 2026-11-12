//! The WordPress tools, registered next to the engine's own (`Engine::shared_with`). Ids follow
//! docs/tool-ids.md (`wp_<object>_<action>`). Paths are absolute; the output folder is where the
//! rebuilt app goes. The Application Password is never a parameter: the app puts it in the
//! session, the command line reads it from the environment.

use crate::content::{self, Options};
use crate::credentials::WpCredentials;
use crate::inventory::Ledger;
use crate::output::Layout;
use crate::routes::Routes;
use crate::site::{Client, SiteUrl};
use build_wp_engine::tool::{Ctx, Effects, Requires, ToolOutput, ToolSpec, Toolset, parse_params, schema_of};
use build_wp_evidence::{ErrorCode, ToolError};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn specs() -> Vec<ToolSpec> {
    let spec = |id, title, summary, beginner, effects, input_schema, run| ToolSpec {
        id,
        title,
        summary,
        beginner,
        toolset: Toolset::Wordpress,
        effects,
        requires: Requires::Nothing,
        input_schema,
        run,
    };
    let writes = Effects::WRITES_FILESYSTEM.union(Effects::MUTATES_SESSION);
    let fetches = writes.union(Effects::ACCESSES_NETWORK);
    vec![
        spec(
            "wp_root_check",
            "Check a WordPress folder",
            "Check that a folder is a WordPress root (wp-config.php and wp-content/) and list its version, themes, plugins, must-use plugins and drop-ins, with wp-config's constants (secret values hidden).",
            "Checks the WordPress folder and lists its themes and plugins.",
            Effects::READ_ONLY,
            schema_of::<RootParams>,
            root_check,
        ),
        spec(
            "wp_inventory_build",
            "List every WordPress file",
            "Walk the WordPress root and write the coverage ledger (inventory.json in the output folder): every file and symlink with its role (core, config, theme, plugin, mu-plugin, upload, content, language, other) and status (listed, read, mapped, skipped with a reason). Keeps statuses already reached.",
            "Lists every file of the WordPress site.",
            writes,
            schema_of::<RootOutputParams>,
            inventory_build,
        ),
        spec(
            "wp_core_map",
            "Map what the custom code uses",
            "Read every custom text file (themes, plugins, must-use plugins, drop-ins) and record what it registers and calls: post types, taxonomies, menus, sidebars, shortcodes, REST routes, AJAX actions, scripts and styles, rewrite rules, blocks, page templates. Marks those files read and core mapped in the ledger; writes .build-wp/core-map.json.",
            "Finds the features the theme and plugins add.",
            writes,
            schema_of::<RootOutputParams>,
            core_map,
        ),
        spec(
            "wp_site_probe",
            "Look at the running site",
            "Find the running site's REST API and report its namespaces, the plugins they reveal, its post types and taxonomies, and whether the Application Password (if one is set) is accepted.",
            "Checks that the site is running and what it offers.",
            Effects::READ_ONLY.union(Effects::ACCESSES_NETWORK),
            schema_of::<UrlParams>,
            site_probe,
        ),
        spec(
            "wp_routes_list",
            "List every page of the site",
            "List every address the running site answers (sitemaps, every viewable post, term and author from the REST API, the front page, search, a missing page) and label each with the template WordPress rendered it with, from its <body> classes. Marks every page and a few routes of each other template for screenshot comparison. Writes .build-wp/routes.json.",
            "Finds every page of the site and which template each uses.",
            fetches,
            schema_of::<RoutesParams>,
            routes_list,
        ),
        spec(
            "wp_content_export",
            "Export the site's content",
            "Export posts, pages, custom post types, terms, menus, media, comments, authors, forms, widgets and settings through the REST API into content/ in the output folder (the Application Password adds private items), copy the media files into server/uploads, and optionally read post meta, options, menus and forms from MySQL. The site's own address is removed from every value.",
            "Copies the site's posts, pages, media and menus for the rebuilt site.",
            fetches,
            schema_of::<ExportParams>,
            content_export,
        ),
        spec(
            "wp_schema_build",
            "Describe the content for the admin portal",
            "Write content/schema.json from the export, the routes and ACF's local JSON: post types with their address prefixes and custom fields, taxonomies, page templates and their editable fields, forms, roles, menu locations and the features the site uses. The generated server and admin portal read it.",
            "Describes the site's content types for the admin portal.",
            writes,
            schema_of::<SchemaParams>,
            schema_build,
        ),
        spec(
            "wp_scaffold_write",
            "Write the app skeleton",
            "Write the React + Node + MongoDB skeleton into the output folder: server (Express, Mongoose, address resolver, admin API with logins and roles, forms, comments, members, seed), site client (React Router, one lazily loaded template per WordPress template), admin portal, docker-compose.yml. Files already there are kept unless force is true.",
            "Writes the starting point of the rebuilt site.",
            writes,
            schema_of::<ScaffoldParams>,
            scaffold_write,
        ),
        spec(
            "wp_secrets_check",
            "Check the rebuild holds no WordPress secrets",
            "Search the output folder for every secret value in wp-config.php (database password, keys, salts) and list the files that contain one. The values themselves are never shown.",
            "Makes sure no WordPress password ended up in the rebuild.",
            Effects::READ_ONLY,
            schema_of::<RootOutputParams>,
            secrets_check,
        ),
    ]
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootParams {
    /// The WordPress folder (absolute path; the one with wp-config.php and wp-content/).
    pub root: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootOutputParams {
    /// The WordPress folder (absolute path).
    pub root: String,
    /// The folder the rebuilt site goes in (absolute path).
    pub output: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UrlParams {
    /// The address the WordPress site runs at, like http://localhost:8080.
    pub url: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutesParams {
    /// The address the WordPress site runs at.
    pub url: String,
    /// The folder the rebuilt site goes in (absolute path).
    pub output: String,
    /// Most addresses listed (default 5000).
    #[serde(default)]
    pub max_urls: Option<usize>,
    /// Pages fetched at a time (default 6, at most 16).
    #[serde(default)]
    pub workers: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportParams {
    /// The address the WordPress site runs at.
    pub url: String,
    /// The folder the rebuilt site goes in (absolute path).
    pub output: String,
    /// The WordPress folder, for copying media files and the database fallback.
    #[serde(default)]
    pub root: Option<String>,
    /// Copy the media files into server/uploads (default true; needs root).
    #[serde(default)]
    pub copy_uploads: Option<bool>,
    /// Also read post meta, options, menus and forms from MySQL with wp-config's login (needs root and the mysql client).
    #[serde(default)]
    pub use_db: bool,
    /// The database host to use instead of wp-config's DB_HOST (a database in Docker that publishes its port: 127.0.0.1:3306).
    #[serde(default)]
    pub db_host: Option<String>,
    /// Most items read from one collection (default 100000).
    #[serde(default)]
    pub max_items: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchemaParams {
    /// The folder the rebuilt site goes in (absolute path).
    pub output: String,
    /// The WordPress folder, for ACF's local JSON field groups.
    #[serde(default)]
    pub root: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaffoldParams {
    /// The folder the rebuilt site goes in (absolute path).
    pub output: String,
    /// The site's title (default: from the export, else the folder name).
    #[serde(default)]
    pub site_title: Option<String>,
    /// Replace files that are already there (default false: they're kept).
    #[serde(default)]
    pub force: bool,
}

fn root_path(s: &str) -> Result<PathBuf, ToolError> {
    let p = PathBuf::from(s);
    if !p.is_absolute() {
        return Err(ToolError::invalid("The WordPress folder must be an absolute path."));
    }
    crate::root::check(&p).map(|r| r.root)
}

fn output_path(s: &str, root: Option<&Path>) -> Result<Layout, ToolError> {
    crate::output::check(Path::new(s), root).map(Layout::new)
}

fn client_for(ctx: &Ctx<'_>, url: &str, timeout: Duration) -> Result<Client, ToolError> {
    let site = SiteUrl::parse(url)?;
    let creds = WpCredentials::for_session(ctx.session);
    Client::new(site, creds.as_deref(), timeout)
}

fn root_check(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: RootParams = parse_params(params)?;
    let root = root_path(&p.root)?;
    let found = crate::root::check(&root)?;
    let config = crate::config::WpConfig::load(&root)?;
    let active = crate::root::likely_active_theme(&found.themes, None).map(|t| t.slug.clone());
    Ok(ToolOutput::Value(json!({
        "root": found.root,
        "wp_version": found.wp_version,
        "themes": found.themes,
        "likely_active_theme": active,
        "plugins": found.plugins,
        "mu_plugins": found.mu_plugins,
        "drop_ins": found.drop_ins,
        "config": config.public_view(),
        "database_fallback_possible": config.db().is_some() && config.safe_prefix().is_some(),
        "mysql_client": crate::db::find_client().is_some(),
    })))
}

fn inventory_build(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: RootOutputParams = parse_params(params)?;
    let root = root_path(&p.root)?;
    let layout = output_path(&p.output, Some(&root))?;
    let previous = Ledger::load(&layout.ledger());
    ctx.report(None, "Listing every file…");
    let cancel = ctx.cancel.clone();
    let ledger = crate::inventory::build(&root, &layout.root, crate::root::wp_version(&root), previous.as_ref(), &move || cancel.is_cancelled())?;
    ledger.save(&layout.ledger())?;
    Ok(ToolOutput::Value(json!({"ledger": layout.ledger(), "counts": ledger.counts(), "database_content": ledger.database_content, "gaps": ledger.gaps})))
}

fn core_map(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: RootOutputParams = parse_params(params)?;
    let root = root_path(&p.root)?;
    let layout = output_path(&p.output, Some(&root))?;
    let cancel = ctx.cancel.clone();
    let is_cancelled = move || cancel.is_cancelled();
    let mut ledger = match Ledger::load(&layout.ledger()) {
        Some(l) => l,
        None => crate::inventory::build(&root, &layout.root, crate::root::wp_version(&root), None, &is_cancelled)?,
    };
    ctx.report(None, "Reading the theme and plugin code…");
    let map = crate::coremap::build(&root, &mut ledger, &is_cancelled)?;
    ledger.save(&layout.ledger())?;
    let text = serde_json::to_vec_pretty(&map).map_err(|e| ToolError::internal(e.to_string()))?;
    build_wp_platform::fs::write_atomic(&layout.core_map(), &text)?;
    Ok(ToolOutput::Value(json!({"core_map": layout.core_map(), "summary": map.summary(), "counts": ledger.counts()})))
}

fn site_probe(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: UrlParams = parse_params(params)?;
    let mut client = client_for(ctx, &p.url, Duration::from_secs(30))?;
    let (root, index) = client.discover_rest()?;
    let namespaces: Vec<String> =
        index.get("namespaces").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let types =
        client.get_json(&client.rest("wp/v2/types", &[])).map(|(v, _)| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default());
    let taxonomies =
        client.get_json(&client.rest("wp/v2/taxonomies", &[])).map(|(v, _)| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default());
    let login = if client.authenticated() {
        match client.get_json(&client.rest("wp/v2/users/me", &[("context", "edit".into())])) {
            Ok((me, _)) => json!({"accepted": true, "roles": me.get("roles"), "capabilities_known": me.get("capabilities").is_some()}),
            Err(e) => json!({"accepted": false, "why": e.message}),
        }
    } else {
        json!({"accepted": false, "why": "No Application Password is set: private content (drafts, menus, settings, form definitions) can't be read."})
    };
    Ok(ToolOutput::Value(json!({
        "site": client.site.home(),
        "name": index.get("name"),
        "description": index.get("description"),
        "rest_root": root,
        "namespaces": namespaces,
        "plugins_detected": content::plugins_from_namespaces(&namespaces),
        "post_types": types.unwrap_or_default(),
        "taxonomies": taxonomies.unwrap_or_default(),
        "login": login,
    })))
}

fn routes_list(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: RoutesParams = parse_params(params)?;
    let layout = output_path(&p.output, None)?;
    let mut client = client_for(ctx, &p.url, Duration::from_secs(30))?;
    if let Err(e) = client.discover_rest() {
        log::info!("routes without the REST API: {}", e.message);
    }
    let cancel = ctx.cancel.clone();
    let is_cancelled = move || cancel.is_cancelled();
    let report = ctx.progress;
    let progress = |n: usize, total: usize| {
        report(build_wp_engine::tool::Progress { fraction: Some(n as f32 / total.max(1) as f32), message: format!("Labelled {n} of {total} pages") })
    };
    let routes = crate::routes::list(&client, p.max_urls.unwrap_or(5000).max(1), p.workers.unwrap_or(6), &is_cancelled, &progress)?;
    routes.save(&layout.routes())?;
    let visual = routes.routes.iter().filter(|r| r.visual).count();
    Ok(ToolOutput::Value(json!({
        "routes_file": layout.routes(),
        "count": routes.routes.len(),
        "templates": routes.templates,
        "compared_by_screenshot": visual,
        "builders": routes.routes.iter().filter_map(|r| r.builder.clone()).collect::<std::collections::BTreeSet<_>>(),
        "failed": routes.failed.len(),
        "failed_examples": routes.failed.iter().take(10).collect::<Vec<_>>(),
        "limited": routes.limited,
        "sitemaps": routes.sitemaps,
    })))
}

fn content_export(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: ExportParams = parse_params(params)?;
    let root = p.root.as_deref().map(root_path).transpose()?;
    let layout = output_path(&p.output, root.as_deref())?;
    if p.use_db && root.is_none() {
        return Err(ToolError::invalid("The database fallback needs the WordPress folder (root) for its login."));
    }
    let mut client = client_for(ctx, &p.url, Duration::from_secs(60))?;
    let opts = Options {
        max_items: p.max_items.unwrap_or(100_000).max(1),
        copy_uploads: p.copy_uploads.unwrap_or(true),
        root: root.clone(),
        use_db: p.use_db,
        db_host: p.db_host,
    };
    let cancel = ctx.cancel.clone();
    let is_cancelled = move || cancel.is_cancelled();
    let report = ctx.progress;
    let progress = |what: &str| report(build_wp_engine::tool::Progress { fraction: None, message: format!("Exporting {what}…") });
    let result = content::export(&mut client, &layout.content(), &layout.uploads(), &opts, &is_cancelled, &progress)?;
    // The ledger now knows the content came from the site.
    if let Some(mut ledger) = Ledger::load(&layout.ledger()) {
        ledger.database_content = "exported".into();
        ledger.gaps.retain(|g| !g.starts_with("content:"));
        ledger.gaps.extend(result.gaps.iter().map(|g| format!("content: {g}")));
        ledger.refresh_gaps();
        ledger.save(&layout.ledger())?;
    }
    Ok(ToolOutput::Value(json!({"content": layout.content(), "uploads": layout.uploads(), "report": result})))
}

fn schema_build(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: SchemaParams = parse_params(params)?;
    let root = p.root.as_deref().map(root_path).transpose()?;
    let layout = output_path(&p.output, root.as_deref())?;
    if !layout.content().join("types.json").is_file() {
        return Err(
            ToolError::new(ErrorCode::NotFound, "There's no exported content in this output folder yet.").with_remediation("Run wp_content_export first.")
        );
    }
    let routes = Routes::load(&layout.routes());
    let schema = crate::schema::build(&layout.content(), routes.as_ref(), root.as_deref())?;
    let text = serde_json::to_vec_pretty(&schema).map_err(|e| ToolError::internal(e.to_string()))?;
    build_wp_platform::fs::write_atomic(&layout.schema(), &text)?;
    let types: Vec<&str> = schema["types"].as_array().into_iter().flatten().filter_map(|t| t["slug"].as_str()).collect();
    let taxonomies: Vec<&str> = schema["taxonomies"].as_array().into_iter().flatten().filter_map(|t| t["slug"].as_str()).collect();
    Ok(ToolOutput::Value(json!({
        "schema": layout.schema(),
        "types": types,
        "taxonomies": taxonomies,
        "page_templates": schema["pageTemplates"].as_object().map(|o| o.keys().collect::<Vec<_>>()),
        "features": schema["features"],
        "permalink_structure": schema["site"]["permalinkStructure"],
    })))
}

fn scaffold_write(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: ScaffoldParams = parse_params(params)?;
    let layout = output_path(&p.output, None)?;
    let site: Value = std::fs::read(layout.content().join("site.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let title = p
        .site_title
        .or_else(|| site.get("name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| layout.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Site".into()));
    let vars = crate::scaffold::Vars {
        site_slug: crate::output::slug(&title),
        original_url: site.get("original_url").and_then(Value::as_str).unwrap_or_default().to_string(),
        site_title: title,
    };
    let written = crate::scaffold::write(&layout.root, &vars, p.force)?;
    Ok(ToolOutput::Value(json!({"output": layout.root, "written": written.written.len(), "kept": written.kept, "files": written.written})))
}

fn secrets_check(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: RootOutputParams = parse_params(params)?;
    let root = root_path(&p.root)?;
    let layout = output_path(&p.output, Some(&root))?;
    let config = crate::config::WpConfig::load(&root)?;
    let hits = content::files_containing(&layout.root, &config.secret_values());
    Ok(ToolOutput::Value(json!({"clean": hits.is_empty(), "files": hits, "secrets_checked": config.secret_values().len()})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use build_wp_engine::{CallOptions, Caller, Engine};

    #[test]
    fn registered_with_valid_ids_and_schemas() {
        let e = Engine::shared(build_wp_engine::testing::session(), specs());
        for s in specs() {
            assert!(e.registry().get(s.id).is_some(), "{}", s.id);
            assert!(s.id.starts_with("wp_"));
        }
        assert!(e.call("wp_root_check", json!({"nope": 1}), CallOptions::new(Caller::Mcp)).is_err(), "unknown fields refused");
    }

    #[test]
    fn studies_a_wordpress_folder_end_to_end_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let site = tmp.path().join("site");
        crate::root::tests::fake_site(&site);
        let out = tmp.path().join("out");
        let e = Engine::shared(build_wp_engine::testing::session(), specs());
        let call = |id: &str, p: Value| e.call(id, p, CallOptions::new(Caller::Cli)).map(|o| o.to_json()["result"].clone());
        let root = site.display().to_string();
        let output = out.display().to_string();
        let checked = call("wp_root_check", json!({"root": root})).unwrap();
        assert_eq!(checked["wp_version"], "6.6.1");
        assert!(!checked.to_string().contains("supersecretpw"), "secrets stay hidden");
        let inv = call("wp_inventory_build", json!({"root": root, "output": output})).unwrap();
        assert!(inv["counts"]["listed"].as_u64().unwrap() > 10);
        let map = call("wp_core_map", json!({"root": root, "output": output})).unwrap();
        assert_eq!(map["summary"]["post_types"], json!(["event"]));
        assert_eq!(map["counts"]["custom_unread"], 0);
        let scaffold = call("wp_scaffold_write", json!({"output": output, "site_title": "Base"})).unwrap();
        assert!(scaffold["written"].as_u64().unwrap() > 10);
        let secrets = call("wp_secrets_check", json!({"root": root, "output": output})).unwrap();
        assert_eq!(secrets["clean"], true, "{secrets}");
        std::fs::write(out.join("leak.txt"), "supersecretpw").unwrap();
        let secrets = call("wp_secrets_check", json!({"root": root, "output": output})).unwrap();
        assert_eq!(secrets["files"], json!(["leak.txt"]));
        assert!(call("wp_inventory_build", json!({"root": root, "output": root})).is_err(), "the site itself isn't an output folder");
    }
}
