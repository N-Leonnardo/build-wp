# __SITE_TITLE__

Rebuilt from WordPress (__ORIGINAL_URL__) by Build WP as a React site, a Node API and MongoDB,
with an admin portal at `/admin`.

## Run it

With Docker (nothing else to install):

```sh
cp .env.example .env      # then set JWT_SECRET (openssl rand -hex 32), MONGO_USER and MONGO_PASSWORD
docker compose up --build
```

The site opens at http://localhost:8080 and the admin portal at http://localhost:8080/admin. The
first start loads the exported content into MongoDB; the first visit to the admin portal asks for
the admin account.

Without Docker (Node 20.12+ and a MongoDB at `MONGODB_URI`):

```sh
cp .env.example .env
npm install
npm run seed              # load content/ into MongoDB (safe to repeat; --update overwrites edits)
npm run dev               # API on :4000, site on http://localhost:5173, admin on /admin
```

`npm run create-admin` makes an admin account from the terminal. `npm test` checks the API.

## Admin workspace

The reusable Build WP workspace includes a branded first-run setup and sign-in, live overview,
schema-driven editors and taxonomies, media library/uploads, comment moderation, form inbox,
site settings, and **real database-backed Users & access**. Administrators can add accounts,
edit names/emails/roles/status, reset passwords and delete accounts with confirmation. Self-lockout
and final-active-admin protections are enforced by the API, not only hidden in the interface.
Password/email/role/status changes revoke existing sessions. Resetting your own password or
changing your email requires signing in again; no password-reset/invitation email is sent.

Tailwind CSS is installed through the Vite plugin (no CDN). The public site and admin are separate
entries; the scoped admin design does not restyle the public website. Use Tailwind as the primary
styling system when rebuilding the public appearance; do not rely on WordPress CSS/classes.

WordPress export upload belongs to **Build WP desktop**, not this web portal. Desktop normalizes
the export into the project's content folder. The seed then loads those files. Repeating the seed
preserves local edits by default; pass `--update` deliberately to refresh imported records. Neither
mode imports login accounts or wipes actual users. Export authors remain attribution, not logins.

`content/page-scope.json` is the generated version-1 public Page/home allowlist. It prevents imported
unselected Pages from appearing through database fallback, including plain permalink queries.
It does not delete content or restrict admin editors, dynamic post templates, search or archives.
Missing scope preserves legacy routing; invalid/unreadable/unsupported scope fails closed for Pages.
When importing after deployment, seed deliberately and restart for cached schema; Docker images
must be rebuilt/recreated to include the changed project content files.

See [ADMIN_TEMPLATE.md](ADMIN_TEMPLATE.md) for the reusable design/API contract, canonical title
and nested ACF/title-map mapping, deployment boundaries, and explicit AI acceptance checklist.
The default deployment is one Node API process; before scaling API workers, replace the process-local
user-mutation guard with a transactional shared database guard.

## What's where

| Path | What it is |
| --- | --- |
| `client/src/site/` | The site: `pages/` has one React page per WordPress page (listed in `pages/index.js`); `templates/` holds the post templates (`templates/site.js`) and the fallbacks, loaded lazily; `Resolver.jsx` shows a page, or asks the API what any other address is; `components/` the header, footer, menus, forms, comments |
| `client/src/admin/` | The admin portal: every content type, taxonomies, media, comments, form submissions, users, settings |
| `server/src/lib/resolve.js` | Address → template and content, with WordPress's permalinks and template hierarchy |
| `server/src/routes/` | The public API and the admin API (sessions, CSRF, roles) |
| `server/src/seed/` | Loads `content/` (the WordPress export) into MongoDB |
| `content/` | The export: posts, pages, custom types, terms, menus, media, comments, forms, `schema.json` |
| `inventory.json` | Every file of the WordPress site and what became of it |
| `MIGRATION.md` | What maps to what, and what's still open |
