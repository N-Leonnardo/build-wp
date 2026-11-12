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
