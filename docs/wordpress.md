# WordPress rebuild controls

## Discover, choose, then build

Start a rebuild with the source folder, running-site URL and optional example posts. Discovery
finishes before the app asks for approval. The **Pages** tab shows URL checkboxes only, a filter,
selection count, **Select all**, **Unselect all** and **Approve selected pages & continue**.
Selection is persisted before answering the approval request. Empty choices never mean all pages.
No export/scaffold/capture/AI build starts before approval; changing discovery invalidates it.

Only selected pages enter generated React page lists, screenshots and comparison checks. Example
posts still supply dynamic templates. A generated public-routing allowlist prevents unselected
WordPress Pages or an implicit homepage from leaking through database fallback. Dynamic posts,
archives, search and admin editing remain available. This is build scope, not access control or
deletion of imported data. Lists relying on a live database require live verification.

## Standalone export and desktop import

The companion **Build WP Site Exporter** directory and installable ZIP live beside, not inside,
the Build WP repository. Install the ZIP through WordPress **Plugins → Add New → Upload Plugin**,
activate it, then use **Tools → Build WP Export** as an administrator. Keep the download private:
it can contain drafts/private content. Media bytes are not embedded; copy source uploads locally.

Choose JSON on the wizard's **Review** step or project **Data & admins** tab. A file pick runs
validation and shows counts/warnings; it is not a successful import. For an existing project,
press **Import** explicitly. Imports are blocked during build work (except while waiting at the
page-selection gate). Malformed, unsupported, oversized or unsafe input fails before replacement.

Import writes normalized `content/` records and editor schema, copies referenced local media when
available, and retains a sanitized source in `.build-wp/import.json`. Study reapplies this source
after REST export/schema generation. Missing media and unsupported plugin tables/options remain
warnings, not invented content. Login accounts/passwords are never imported from WordPress.

Canonical `post_title` becomes the editorial title. Nested ACF `title`, `name` and `headline`
values remain distinct, with recursive JSON-pointer title maps and raw reference provenance.
Groups/repeaters/relationships retain structure; unsupported editors fall back to explicit JSON.

**Loading a running generated site:** the desktop writes project files, not a fictional web import
API. Seed the generated server to load files into MongoDB and restart it to refresh cached schema.
Default reseed preserves editorial changes; explicit `--update` overwrites imported records, not
real accounts. Docker projects must rebuild/recreate the server image to include changed content
files. Existing generated projects do not automatically receive a new scaffold implementation.

## Real accounts before handoff

Run the generated site locally, then connect **Data & admins** to its loopback URL. Use first-admin
setup if necessary, or provide an existing administrator login. Passwords are masked, ephemeral,
not serialized, not sent in tool arguments and not echoed in errors. Fetch the server list, then
create or delete accounts with explicit confirmation; failed API calls never change a local list.

The generated site's `/admin/users` additionally supports name/email/role/status edits and password
reset. Server guards protect self-access and the final active administrator, enforce CSRF/roles,
and revoke old sessions after sensitive changes. No invitation/reset email is claimed. Desktop
account management requires the server to be running; it does not launch it or import WP logins.

## Plugin rebuilder

Open **Plugin rebuilder**, select the actual plugin folder and explain the problem. **Analyze
plugin** starts a project AI follow-up, not a placeholder form. It asks about functionality and
missing tables, settings, ACF/options, media and external services before fabricating replacements.
Do not paste credentials into the explanation. The coding agent must be configured and available.

## Reusable admin and styling

The [admin implementation contract](../crates/wordpress/scaffold/ADMIN_TEMPLATE.md) is shipped with
every new scaffold. Its real React implementation uses compiled Tailwind, the existing Build WP
logo, responsive navigation and actual API-backed screens. Public reconstruction uses Tailwind
utilities, not copied WordPress stylesheets. Admin CSS is a separate scoped entry.

## Headless controls

The [generated tool catalog](tools.md) includes `wp_import_preview`, `wp_import_apply`,
`wp_import_reapply`, `wp_pages_select` and `wp_admin_manage`. Saving selection does not approve it:
the caller must separately answer the pending page inbox request. Account management accepts only
one-use trusted session extensions; passwords do not belong in JSON/CLI/MCP arguments.