# Build WP reusable admin template · contract v1

This is the reusable **implementation and acceptance contract**, not a suggestion to generate a
mock dashboard. Keep it with every generated project. The stack is React + Vite + Tailwind CSS,
Express + Mongoose + **MongoDB**. This tooling update is not a live database migration.

## Identity and design

- Identity: the existing Build WP app mark, adapted in `BuildWpLogo.jsx` from the desktop repo's
  `assets/app-icon/build-wp-source.svg`. Indigo rounded tile (`#6366f1` → `#4338ca`), white “build”,
  white inset capsule with indigo “wp”. Never substitute a “BW” monogram or the public site's logo.
- Use that single reusable component on the sidebar, login, first setup, workspace header and
  footer. Public site branding comes from settings and is separate. No runtime desktop asset paths,
  image/CDN requests, or font downloads are required. SVG text uses DM Sans if present, system
  Arial otherwise; this preserves the source identity without introducing a font dependency.
- White sidebar; pale `#f7f8fc` canvas; indigo actions/active navigation; slate text; restrained
  lavender hero/empty states. Use compact iconography, generous spacing, 9–16px rounded panels,
  subtle borders, and readable error/status contrast. Status is always named, never color-only.
- Shell: named navigation groups, schema-derived content and taxonomy links, live moderation
  badges, role-aware routes, real signed-in identity, honest sign-out errors, breadcrumbs, site
  link, skip link and a main landmark. Keep arbitrary long site/type/user labels usable.
- Responsive: persistent sidebar on desktop; toggled drawer with scrim and Escape on narrow
  screens; stacked editor columns; scrollable data tables. At 375px there must be no document-wide
  horizontal overflow. Tables may scroll locally. Reduced-motion preferences are respected.
- Dialogs use native `dialog.showModal()` (focus containment, inert background, Escape, opener
  restoration). Inputs have visible labels, buttons have purpose-specific names, navigation has
  `aria-current`, async errors use alerts, confirmations use status announcements.

## Styling boundary

`@tailwindcss/vite` is installed in the client and registered in Vite. Both CSS entries import
Tailwind theme and utilities; the public entry is Tailwind-ready for the generated site. Do not
use a CDN, runtime compiler, copied WordPress stylesheets, or WP class names as styling dependencies.
Rendered content compatibility classes can be retained as data, not as the design system.

Admin CSS loads only from the admin entry and all authored selectors are under `.bwp-admin`,
which is present only on the admin HTML body. No global preflight is imported into either entry.
Reusable `.adm-*` component recipes may use `@apply`; normal utility classes (for example `sr-only`)
are also compiled. Never import admin CSS/components into the public site. CSS editors without
Tailwind support may flag `@source`/`@apply`; the Vite build is the compiler authority.

## Data-driven screens

- **Overview:** live `/api/admin/stats`, explicit loading, retryable failures, honest zero states;
  no hardcoded counts, recent activity, fake analytics, sample team members or imported usernames.
  Authors see only counts of their own non-page content. Media counts refer to the shared library.
- **Content:** existing title, slug, publish states, sanitised rich text/excerpt, hierarchy/order,
  template fields, featured media, terms, visibility, SEO and comments controls remain functional.
  Keep type/page-template schema-driven fields, including groups/repeaters and JSON fallback.
- **Taxonomies / media / comments / forms:** retain actual API CRUD/moderation, upload and selection,
  alternative text/caption edits, inbox/read state and CSV export. Errors must not become success.
- **Settings:** persist real site identity, reading/front-page choices, membership registration and
  comment moderation. Team management is linked to Users & access, not duplicated local state.
- **Users & access:** only actual database accounts. Search/filter; create; edit name/email/role/status;
  reset a password with confirmation; permanent delete with typed email confirmation. Passwords are
  12–200 characters, never stored in browser storage, logs, list responses or status messages.
  Password reset directly sets a password; **no reset email or invitation email is claimed/sent**.
  Share credentials through a secure out-of-band channel. Self-reset requires signing in again.

## API contract

Same-origin `/api`, JSON, httpOnly signed session cookie `bwp_session`, readable double-submit CSRF
cookie `bwp_csrf`, echoed as `X-CSRF-Token` on mutations. The shared API helper handles cookies,
JSON errors and staff-session expiry. Validation failures: `400 {error, details:[{path,message}]}`;
unauthenticated: 401; forbidden/CSRF: 403; missing record: 404; duplicate email: 409.

| Route | Contract |
| --- | --- |
| `GET/POST /api/admin/setup` | First admin only, once; deploy privately until setup is complete |
| `POST /api/auth/login`, `POST /api/auth/logout`, `GET /api/auth/me` | Real sessions; members cannot enter admin |
| `GET /api/admin/schema` | Types, taxonomies, templates, field definitions, settings |
| `GET /api/admin/stats` | Role-filtered actual counts; no UI inventions |
| `GET /api/admin/users` | Admin only; `{items}`; never passwordHash/tokenVersion |
| `POST /api/admin/users` | `{name,email,password,role,status?}` → 201 account; active by default |
| `PUT /api/admin/users/:id` | Nonempty partial `{name,email,password,role,status}` → updated account |
| `DELETE /api/admin/users/:id` | `{deleted:true}`; retain authored content |
| `/api/admin/content`, `/terms`, `/media` | Existing list/create/read/update/delete and pagination contracts |
| `/api/admin/comments`, `/forms`, `/submissions` | Existing moderation/inbox/CSV contracts |
| `GET/PUT /api/admin/settings` | Validated saved overrides on imported schema defaults |

Roles: **admin** full access/users/settings; **editor** all content/taxonomies/community;
**author** own non-page content + shared media; **member** member-only public content, no admin.
Client navigation is not a security boundary: enforce roles and ownership on the server.

Self-delete, self-disable and self-demotion are rejected even with other administrators present.
Never delete/demote/disable the final active admin; disabled administrators do not count. Password,
email, effective role and effective status changes increment token version, revoking all old
sessions. No-op role/status edits do not revoke sessions. Deleted/disabled accounts cannot use old
cookies. Re-enabling an account does not revive its old sessions.

**Deployment boundary:** this scaffold's Docker Compose starts a single Node API process. Account
mutations are serialised in that process and re-check the acting administrator/version inside the
critical section; mutual simultaneous demotions/deletions cannot strand the site. Before deploying
multiple API workers/replicas, replace this guard with a shared database guard and transactions on
a MongoDB replica set. Do not claim a cross-process guarantee from a process-local queue.

## Import boundary and canonical title / ACF mapping

The web admin **does not implement export upload**. Desktop import is owned by the Rust workflow.
It accepts the plugin export and writes compatible normalized JSON in the generated project's
`content/` folder. Server seeding reads files, not a fictional import API. Never show a selected
filename as successful/ready import, and never synthesize users from export author metadata.

Input collections include `types.json`, `schema.json`, `posts/<type>.json`, `terms/<taxonomy>.json`,
`taxonomies.json`, `media.json`, `authors.json`, `db/postmeta.json`, and optional menus/comments/forms.
The desktop should regenerate schema before starting/restarting the server; schema is cached per
process. Existing output projects need the updated scaffold code; import alone does not retrofit UI.

### Mapping rules

1. Canonical editorial `Content.title` is decoded from `post_title` (or `postTitle`), then normalized
   `meta.build_wp_import.post_title`, then REST `title.raw`/`title.rendered`. Never promote ACF
   `title`, `headline`, `name`, hero text or repeater headings into the canonical title.
2. `Content.postTitle` retains the canonical import-time value; the editor may change `title`
   independently without erasing provenance. Imported slugs/permalinks remain stable until an
   explicit editorial address change. `seo.title` is also independent.
3. Accept `titleMap` or normalized `title_map` (including `build_wp_import.title_map`). Persist as
   `Content.titleMap` without flattening arrays/groups, splitting strings, or changing keys.
   Paths are JSON pointers such as `/acf/hero/title` and `/acf/sections/0/title`; escape `~`/`/`
   as `~0`/`~1`. Preserve the source map; it is provenance, not a second editable title field.
4. Merge public metadata then ACF/normalized `fields` into editable `Content.fields`. Preserve
   structured images, links, relations, arrays, nested groups and repeaters. Keep original
   `acf_raw`, title map and taxonomy references in `Content.importMeta`, independent of editor saves.
   The older `fields.build_wp_import` namespace remains readable for compatibility but is not
   the authoritative provenance store. Unknown fields must round-trip without being silently lost.
5. Schema field definitions retain machine `name`, display `label`, `type`, `required`, options
   and nested `fields`. Map exporter-specific ACF types to supported editor types in normalization:
   WYSIWYG→richtext, true_false→boolean, relationship/post_object→relation, flexible layouts→JSON
   unless a typed editor is provided. Unsupported structures use an explicit JSON editor, not text
   coercion. Generated React components bind nested content fields, never overwrite canonical title.
6. Seed matches imported records by type + WordPress ID. Default re-seed inserts missing items and
   preserves editorial edits; `--update` explicitly overwrites imported content/metadata. Neither
   mode imports passwords/users nor drops a collection. Login users, password hashes, token versions,
   role/status changes, saved settings and unrelated content survive. Take a database backup before
   using `--update`; the operation is not a transactional export rollback.

## Verification commands

In a generated project with Node 20.12+ and MongoDB: `npm install`, `npm run build`, `npm test`.
To exercise raw scaffold sources before Rust token substitution, install and run each package
with `--workspaces=false` (the workspace package names intentionally contain placeholders).
Use Docker `node:22-bookworm` + `mongo:7` when local Node/npm are absent; set `TEST_MONGODB_URI`
to a **dedicated disposable test database**. Tests drop that database. Linux ARM should use real
MongoDB: mongodb-memory-server does not supply every platform binary. Never run cargo for web tests.
The Rust scaffold embedder excludes node_modules, dist, target and .git directories before recursion.
Keep dependency/build artifacts out of source control; embedding exclusions have regression coverage.

## AI acceptance checklist (must verify, not merely promise)

- [ ] Only assigned scaffold files changed; no Rust/plugin edits; no commits or unrelated reverts.
- [ ] Production Vite build succeeds for public and admin entries with the installed Tailwind plugin.
- [ ] Actual source logo is reused in sidebar/auth/header/footer; no generic monogram or fake brand.
- [ ] Inspect desktop and 375px layouts; page has no horizontal overflow; keyboard focus is visible.
- [ ] First setup, sign-in, session expiry, sign-out and role-restricted direct URLs work against API.
- [ ] Real users persist after reload; create/edit email/name/role/status, reset and deletion work.
- [ ] User list/responses never contain hashes/token versions; no hardcoded sample accounts.
- [ ] Typed destructive confirmation; busy/error states; self and last-admin server guards tested.
- [ ] Password/email/role/status changes and deletion revoke sessions; no-op edits do not.
- [ ] Concurrent mutual admin access changes preserve an active administrator (single-process model).
- [ ] Existing editor, nested fields, taxonomies, media, comments, forms and settings remain usable.
- [ ] Canonical imported titles cannot be replaced by ACF headings; title maps and raw provenance survive.
- [ ] Default re-seed preserves edits; explicit update refreshes imports; both preserve actual users.
- [ ] Settings has no fake importer/users; desktop/file-seed boundary is accurately explained.
- [ ] API integration suite passes against disposable MongoDB; report exact commands/counts and limits.
- [ ] No node_modules, dist, browser fixture DB, credentials or other test artifacts ship in scaffold.