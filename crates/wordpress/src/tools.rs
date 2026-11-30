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
            "wp_import_preview",
            "Validate a WordPress JSON export",
            "Validate the bounded, versioned Build WP export offline; report content counts, ACF definitions and migration gaps without writing.",
            "Checks the export before anything is imported.",
            Effects::READ_ONLY,
            schema_of::<ImportPreviewParams>,
            import_preview,
        ),
        spec(
            "wp_import_apply",
            "Import WordPress content",
            "Validate and stage WordPress JSON, preserve canonical post titles and nested ACF, retain a sanitized source, and write content and schema for the generated site's seed.",
            "Imports the plugin export into this project.",
            writes,
            schema_of::<ImportParams>,
            import_apply,
        ),
        spec(
            "wp_import_reapply",
            "Restore imported WordPress content",
            "Reapply an explicitly imported source after REST study without exposing credentials or downloading media.",
            "Keeps imported content after the study.",
            writes,
            schema_of::<SchemaParams>,
            import_reapply,
        ),
        spec(
            "wp_pages_select",
            "Save the pages to rebuild",
            "Validate explicit page choices against full discovery and save a versioned selection. Does not grant approval or interpret an empty list as all pages.",
            "Saves the selected page URLs before approval.",
            writes,
            schema_of::<SelectionParams>,
            pages_select,
        ),
        spec(
            "wp_admin_manage",
            "Manage local site accounts",
            "Run a one-use trusted local account operation. Credentials and passwords are supplied only in ephemeral session extensions, never tool arguments, saved state or AI messages.",
            "Manages real accounts on the running local site.",
            Effects::ACCESSES_NETWORK.union(Effects::MUTATES_SESSION).union(Effects::MUTATES_DEVICE),
            schema_of::<EmptyParams>,
            crate::admin_client::run,
        ),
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
            "List the pages and the example posts",
            "List every page of the running site (the front page, the posts page and each published page, from the REST API or the page sitemaps) and the example posts given (the address of one post per post type: it becomes the template every other post of that type is shown with). Labels each with the template WordPress rendered it with, from its <body> classes, keeps its HTML in .build-wp/pages/, and marks them all for screenshot comparison. Other posts aren't listed or checked. Writes .build-wp/routes.json.",
            "Finds every page of the site, and the example post each post template is rebuilt from.",
            fetches,
            schema_of::<RoutesParams>,
            routes_list,
        ),
        spec(
            "wp_content_export",
            "Export the site's content",
            "Export the site's content through the REST API into content/ in the output folder, where the seed loads it into MongoDB. By default only the example posts (scope examples; run wp_routes_list first) with the terms, menus, forms, authors and settings around them: the pages are rebuilt in React, and the other posts are loaded from the database later. Scope all exports every item of every type. The Application Password adds private items; media files of what's exported are copied into server/uploads; MySQL can add post meta, options, menus and forms. The site's own address is removed from every value.",
            "Copies the example posts (and menus, terms and settings) for the rebuilt site.",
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
            "Write the React + Node + MongoDB skeleton into the output folder: server (Express, Mongoose, address resolver, admin API with logins and roles, forms, comments and their moderation, members, seed), site client (React Router), admin portal, docker-compose.yml. With .build-wp/routes.json there, also a React page for every page of the site and a template for each example post, each loaded on demand. Files already there are kept unless force is true (the page and template lists are always rewritten).",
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
pub struct EmptyParams {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportPreviewParams {
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportParams {
    pub path: String,
    pub output: String,
    #[serde(default)]
    pub root: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionParams {
    pub project: String,
    pub paths: Vec<String>,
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
    /// Addresses of example posts: one per post type is enough (it becomes the template every
    /// other post of that type is shown with).
    #[serde(default)]
    pub example_posts: Vec<String>,
    /// Most pages listed (default 500).
    #[serde(default)]
    pub max_pages: Option<usize>,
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
    /// `examples` (default): only the example posts from routes.json, with terms, menus, forms,
    /// authors and settings. `all`: every item of every type.
    #[serde(default)]
    pub scope: Option<String>,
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

fn import_preview(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: ImportPreviewParams = parse_params(params)?;
    Ok(ToolOutput::Value(serde_json::to_value(crate::import::preview(Path::new(&p.path))?).map_err(|e| ToolError::internal(e.to_string()))?))
}

fn import_apply(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: ImportParams = parse_params(params)?;
    let result = crate::import::apply(Path::new(&p.path), Path::new(&p.output), p.root.as_deref().map(Path::new))?;
    Ok(ToolOutput::Value(serde_json::to_value(result).map_err(|e| ToolError::internal(e.to_string()))?))
}

fn import_reapply(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: SchemaParams = parse_params(params)?;
    let result = crate::import::reapply(Path::new(&p.output), p.root.as_deref().map(Path::new))?;
    Ok(ToolOutput::Value(serde_json::to_value(result).map_err(|e| ToolError::internal(e.to_string()))?))
}

fn pages_select(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    use build_wp_engine::workspace::{DISCOVERED_ROUTES_FILE, PAGE_SELECTION_FILE, PageSelection, TargetRef, Workspace, wordpress_selected_paths};
    let p: SelectionParams = parse_params(params)?;
    if p.paths.len() > 32_000 || p.paths.iter().any(|s| s.len() > 8192) {
        return Err(ToolError::invalid("The page selection exceeds the supported limit."));
    }
    let mut ws = Workspace::open(Path::new(&p.project))?;
    let TargetRef::Website { url } = &ws.manifest.target else {
        return Err(ToolError::invalid("Select a WordPress website project."));
    };
    if ws.manifest.wordpress.is_none() {
        return Err(ToolError::invalid("This project has no WordPress source."));
    }
    let dir = ws.app_dir().join(".build-wp");
    let bytes = build_wp_platform::fs::read_file_capped(&dir.join(DISCOVERED_ROUTES_FILE), 32 * 1024 * 1024)?;
    let discovered: Value = serde_json::from_slice(&bytes).map_err(|_| ToolError::invalid("Page discovery is unreadable. Study the site again."))?;
    let paths = wordpress_selected_paths(url, &discovered, &p.paths)?;
    let data = serde_json::to_vec_pretty(&PageSelection { version: 1, paths: paths.clone() }).map_err(|e| ToolError::internal(e.to_string()))?;
    build_wp_platform::fs::write_atomic(&dir.join(PAGE_SELECTION_FILE), &data)?;
    ws.set_person(|m| {
        if let Some(source) = &mut m.wordpress {
            source.selected_pages.clone_from(&paths);
            source.pages_approved = false;
        }
    })?;
    Ok(ToolOutput::Value(json!({"paths": paths, "saved": true, "approved": false})))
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
    let routes = crate::routes::list(
        &client,
        &p.example_posts,
        p.max_pages.unwrap_or(crate::routes::MAX_PAGES).max(1),
        p.workers.unwrap_or(6),
        &is_cancelled,
        &progress,
    )?;
    // Each page's HTML, for the builder to match.
    let mut routes = routes;
    for r in &mut routes.routes {
        let name = crate::routes::snapshot_name(&r.path);
        build_wp_platform::fs::write_atomic(&layout.study().join("pages").join(&name), r.html.as_bytes())?;
        r.snapshot = Some(format!(".build-wp/pages/{name}"));
    }
    routes.save(&layout.routes())?;
    let list = |role: crate::routes::Role| {
        routes.routes.iter().filter(|r| r.role == role).map(|r| json!({"path": r.path, "template": r.template, "title": r.title})).collect::<Vec<_>>()
    };
    Ok(ToolOutput::Value(json!({
        "routes_file": layout.routes(),
        "pages": list(crate::routes::Role::Page),
        "examples": list(crate::routes::Role::Example),
        "templates": routes.templates,
        "builders": routes.routes.iter().filter_map(|r| r.builder.clone()).collect::<std::collections::BTreeSet<_>>(),
        "warnings": routes.warnings,
        "failed": routes.failed,
        "limited": routes.limited,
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
    let scope = match p.scope.as_deref().unwrap_or("examples") {
        "all" => content::Scope::All,
        "examples" => {
            let routes = Routes::load(&layout.routes()).ok_or_else(|| {
                ToolError::new(ErrorCode::NotFound, "There's no routes.json in this output folder yet, so the example posts aren't known.")
                    .with_remediation("Run wp_routes_list with the example post addresses first, or use scope all.")
            })?;
            content::Scope::Examples(routes.examples().filter_map(|r| Some((r.template.strip_prefix("single-")?.to_string(), r.object_id?))).collect())
        }
        other => return Err(ToolError::invalid(format!("scope must be examples or all, not {other:?}."))),
    };
    let opts = Options {
        max_items: p.max_items.unwrap_or(100_000).max(1),
        scope,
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
    let pages = match Routes::load(&layout.routes()) {
        Some(routes) => Some(crate::scaffold::write_pages(&layout.root, &routes)?),
        None => None,
    };
    Ok(ToolOutput::Value(json!({
        "output": layout.root,
        "written": written.written.len(),
        "kept": written.kept,
        "files": written.written,
        "pages": pages,
        "note": if pages.is_none() { "No .build-wp/routes.json yet: run wp_routes_list, then this again, to add the site's pages." } else { "" },
    })))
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
    fn page_selection_tool_saves_valid_choices_but_never_grants_approval() {
        use build_wp_engine::workspace::{TargetRef, WordPressSource, Workspace};
        let tmp = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(tmp.path(), "Selection", "Rebuild", TargetRef::Website { url: "https://example.test/blog/".into() }).unwrap();
        ws.set_person(|m| m.wordpress = Some(WordPressSource { root: "/synthetic/site".into(), pages_approved: true, ..Default::default() })).unwrap();
        let dir = ws.app_dir().join(".build-wp");
        let discovered = json!({"site":"https://example.test/blog/", "routes":[
            {"path":"/", "role":"page"}, {"path":"/about/", "role":"page"},
            {"path":"/example-post/", "role":"example"}
        ]});
        build_wp_platform::fs::write_atomic(&dir.join("discovered-routes.json"), &serde_json::to_vec(&discovered).unwrap()).unwrap();
        let e = Engine::shared(build_wp_engine::testing::session(), specs());
        let select = |paths: Value| {
            e.call("wp_pages_select", json!({"project":ws.root, "paths":paths}), CallOptions::new(Caller::Cli)).map(|output| output.to_json()["result"].clone())
        };
        let result = select(json!(["https://example.test/blog/about/#team", "/about/"])).unwrap();
        assert_eq!(result["paths"], json!(["/about"]));
        assert_eq!(result["approved"], false);
        let source = Workspace::open(&ws.root).unwrap().manifest.wordpress.unwrap();
        assert_eq!(source.selected_pages, ["/about"]);
        assert!(!source.pages_approved);
        let read = || -> Value { serde_json::from_slice(&std::fs::read(dir.join("page-selection.json")).unwrap()).unwrap() };
        assert_eq!(read(), json!({"version":1,"paths":["/about"]}));
        assert!(!dir.join("page-approval.json").exists(), "only the workflow can record a human approval");
        for invalid in [json!(["https://foreign.test/about/"]), json!(["/example-post/"]), json!(["/missing/"])] {
            assert!(select(invalid).is_err());
            assert_eq!(read()["paths"], json!(["/about"]), "invalid choices never replace prior selection");
        }
        assert_eq!(select(json!([])).unwrap()["paths"], json!([]));
        assert!(Workspace::open(&ws.root).unwrap().manifest.wordpress.unwrap().selected_pages.is_empty(), "empty does not mean all");
        assert!(!dir.join("page-approval.json").exists());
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
