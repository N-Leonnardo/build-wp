//! Starting a project from a request: the target, the folder, the stack the person asked for, the
//! asset budget from settings and whether assets may be generated. Shared by the CLI's `rebuild` and the `rebuild_start` tool.

use super::*;
use build_wp_engine::Settings;
use build_wp_engine::workspace::{ExistingFiles, suggest_name};

/// Where a new project goes.
#[derive(Debug, Clone, Copy, Default)]
pub enum Place<'a> {
    /// A new folder in the projects folder from settings.
    #[default]
    Projects,
    /// A new folder inside this one.
    In(&'a Path),
    /// This folder itself ([`Workspace::create_at`]), with what its files are if it has any.
    At(&'a Path, Option<ExistingFiles>),
}

/// A stack picked by name for `--build-with` / `build_with` (an engine id or a stack's full name).
pub fn build_with(name: &str) -> Result<&'static stacks::Stack, ToolError> {
    stacks::resolve(name).ok_or_else(|| {
        let known = stacks::catalogue().iter().map(|s| s.engine.clone().unwrap_or_else(|| s.name.clone())).collect::<Vec<_>>().join(", ");
        ToolError::invalid(format!("Unknown build-with {name:?}.")).with_remediation(format!("Use one of: {known}."))
    })
}

/// The stack a project starts with. One edited in place keeps what its files are built with,
/// unless its request names another; any other goes by its request and target.
pub(super) fn first_stack(kinds: &KindRegistry, ws: &Workspace, deep: bool) -> Option<&'static str> {
    let m = &ws.manifest;
    let own = m.app_in_root && kinds.named(&m.request, &m.target).is_none();
    let found = own.then(|| stacks::found_in(&ws.app_dir())).flatten();
    found.map(|s| s.name.as_str()).or_else(|| kinds.choose(&m.request, &m.target, deep).map(|(_, stack)| stack))
}

/// Whether `folder` already holds a project (its `craft.json` is there).
pub fn has_project(folder: &Path) -> bool {
    folder.join(build_wp_engine::workspace::MANIFEST).is_file()
}

/// What a run says after opening a folder: a request typed for one that already held a project
/// is a follow-up, not a new project's request.
pub fn attached_request(attached: bool, request: &str) -> Option<String> {
    attached.then(|| request.to_string())
}

/// What a created project starts with: its stack, the asset budget from settings, whether its
/// pictures and models may be generated, and its builder. A folder that already held a project
/// keeps all of them; attaching never rewrites what the person set.
pub fn apply_new_project_fields(
    ws: &mut Workspace,
    attached: bool,
    stack: Option<&str>,
    budget: f64,
    generate_assets: bool,
    builder: Option<&str>,
) -> Result<(), ToolError> {
    if attached {
        return Ok(());
    }
    if let Some(name) = stack {
        ws.manifest.stack = name.to_string();
    }
    ws.set_person(|m| {
        m.asset_budget_usd = budget;
        m.generate_assets = generate_assets;
        m.builder = builder.map(str::to_string);
    })
}

/// A new project for `request` about `target` (a web address, an absolute path, or `-` for none),
/// at `place`, with the stack the person
/// picked (`build_with`), the asset budget from settings, and `generate_assets`: the person lets the
/// builder generate pictures and 3D models.
pub fn new_project(
    settings: &Settings,
    target: &str,
    request: &str,
    place: Place,
    build_with: Option<&str>,
    generate_assets: bool,
    builder: Option<&str>,
) -> Result<Workspace, ToolError> {
    let stack = build_with.map(self::build_with).transpose()?;
    let target_ref = if target.trim() == "-" { TargetRef::None } else { TargetRef::parse(target) };
    if target_ref == TargetRef::None && target.trim() != "-" {
        return Err(ToolError::invalid(format!("{target:?} is neither a web address nor an existing absolute path"))
            .with_remediation("Pass https://… for a website, a full path for a program, or - for none."));
    }
    let name = suggest_name(request, &target_ref);
    // A folder that already holds a project is attached, not recreated: its saved stack and the
    // fields the person owns stay as they are.
    let attached = matches!(&place, Place::At(folder, _) if has_project(folder));
    let mut ws = match place {
        Place::Projects => Workspace::create(&settings.projects_dir(), &name, request, target_ref)?,
        Place::In(dir) => Workspace::create(dir, &name, request, target_ref)?,
        Place::At(folder, existing) => {
            if attached {
                Workspace::open(folder)?
            } else {
                Workspace::create_at(folder, &name, request, target_ref, existing)?
            }
        }
    };
    apply_new_project_fields(&mut ws, attached, stack.map(|s| s.name.as_str()), settings.assets.budget(), generate_assets, builder)?;
    Ok(ws)
}

/// What a WordPress rebuild is asked to do when the person types nothing else.
pub const WORDPRESS_REQUEST: &str = "Rebuild the approved pages of this WordPress site in React, Node and MongoDB, and a template for each example post.";

/// A WordPress project's first name: its folder's, or the nearest one above it that isn't a
/// generic name (`public`, `htdocs`…), else the site's host. The study renames it to the site's
/// own title.
pub fn wordpress_name(root: &Path, target: &TargetRef) -> String {
    const GENERIC: &[&str] = &["public", "public_html", "htdocs", "www", "html", "wordpress", "wp", "app", "site", "web", "src"];
    root.ancestors()
        .take(3)
        .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .find(|n| !n.starts_with('.') && !GENERIC.contains(&n.to_ascii_lowercase().as_str()))
        .unwrap_or_else(|| suggest_name("", target))
}

/// A WordPress rebuild of the site running at `url`, whose files are in `wp_root`, in `folder`
/// (missing or empty), built with React, Node and MongoDB. `examples` are the addresses of the
/// posts each post type's template is made from. A folder that already holds a project is
/// attached instead: it keeps its settings, and its WordPress folder and examples are updated.
/// Returns the project and whether it was attached.
#[allow(clippy::too_many_arguments, reason = "Matches the shared WordPress project form and headless creation contract.")]
pub fn new_wordpress_project(
    settings: &Settings,
    wp_root: &Path,
    url: &str,
    examples: &[String],
    selected_pages: &[String],
    folder: &Path,
    request: &str,
    builder: Option<&str>,
) -> Result<(Workspace, bool), ToolError> {
    let target = TargetRef::parse(url.trim());
    if !matches!(target, TargetRef::Website { .. }) {
        return Err(ToolError::invalid(format!("{url:?} isn't a web address."))
            .with_remediation("Enter the address the WordPress site runs at, like http://localhost:8080."));
    }
    if !wp_root.is_absolute() || !folder.is_absolute() {
        return Err(ToolError::invalid("The WordPress folder and the project folder must be absolute paths."));
    }
    let request = if request.trim().is_empty() { WORDPRESS_REQUEST } else { request.trim() };
    let source = build_wp_engine::workspace::WordPressSource {
        root: wp_root.display().to_string(),
        examples: examples.iter().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect(),
        selected_pages: selected_pages.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect(),
        // The form's initial choices are only a proposal: discovery must precede approval.
        pages_approved: false,
    };
    let attached = has_project(folder);
    let mut ws = if attached { Workspace::open(folder)? } else { Workspace::create_at(folder, &wordpress_name(wp_root, &target), request, target, None)? };
    if !attached {
        ws.manifest.stack = kinds::WordPressKind::STACK.to_string();
    }
    // Reattaching the same source does not discard an explicit approval. Changing the source
    // or the proposed selection requires review again.
    let mut source = source;
    if let Some(old) = &ws.manifest.wordpress
        && old.root == source.root
        && old.examples == source.examples
        && old.selected_pages == source.selected_pages
    {
        source.pages_approved = old.pages_approved;
    }
    ws.set_person(|m| m.wordpress = Some(source))?;
    apply_new_project_fields(&mut ws, attached, None, settings.assets.budget(), false, builder)?;
    Ok((ws, attached))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wordpress_project_is_named_after_its_folder() {
        let site = TargetRef::Website { url: "http://localhost:8080/".into() };
        assert_eq!(wordpress_name(Path::new("/Users/me/Sites/shop"), &site), "shop");
        assert_eq!(wordpress_name(Path::new("/Users/me/Local Sites/bakery/app/public"), &site), "bakery", "generic folder names are skipped");
        assert_eq!(wordpress_name(Path::new("/srv/www/html/wordpress"), &site), suggest_name("", &site), "else the site's host");
    }
}
