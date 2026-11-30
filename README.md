<p align="center">
  <img src="assets/app-icon/hicolor/256x256/apps/ai.storyteller.build-wp.png" width="112" height="112" alt="Build WP icon">
</p>

<h1 align="center">Build WP</h1>

<p align="center">
  <b>Rebuild a WordPress site as a React site with a Node API, MongoDB and an admin portal.</b><br>
  Point it at your WordPress folder and the address the site runs at. Approve the pages to rebuild;
  a coding agent recreates those pages and checks them against the original screenshots.
</p>

<p align="center">
  <img src="docs/images/wordpress-form.png" alt="Build WP's New rebuild wizard: the sites in a sidebar, and the first step asking for the WordPress folder and the address the site runs at" width="85%">
</p>

- [What it builds](#what-it-builds)
- [What you need](#what-you-need)
- [Run the app](#run-the-app)
- [Rebuild a site](#rebuild-a-site)
- [Use the command line](#use-the-command-line)
- [Run the rebuilt site](#run-the-rebuilt-site)
- [What's not done yet](#whats-not-done-yet)
- [Development](#development)
- [License](#license)

## What it builds

| Part | What it is |
|---|---|
| **The site** | React (Vite + React Router + compiled Tailwind). Each approved WordPress page becomes its own React page, matching the rendered design without depending on theme CSS/classes. |
| **Post templates** | You give one example post per post type (a blog post, an event…). Each becomes the template every post of that type uses; the posts themselves come from the database. |
| **The API** | Node 22 + Express 5 + Mongoose. Pages, posts and custom post types, taxonomies, menus, media, comments, forms and members. |
| **MongoDB** | The database, seeded with the example posts, menus, settings and comments the study exported. |
| **Admin portal** | At `/admin`: posts and custom types, pages, taxonomies, media library, users and roles, settings, form submissions, and comment moderation (Pending, Approved, Spam, Trash). |
| **Docker** | Optional: `docker compose up` runs the site (nginx), the API and MongoDB together. |

How it works, in four steps you can watch in the app:

1. **Study:** checks the WordPress folder, lists every file, maps what the theme and plugins add
   (post types, taxonomies, menus, shortcodes, forms), finds every page (REST API or sitemaps),
  saves HTML, then pauses for a URL-only selection grid with **Select all / Unselect all**. Only
  approved pages are photographed at desktop, tablet and phone widths before export/scaffolding.
  Optional plugin JSON supplies full content and ACF data independently of example-post export.
2. **Build:** a coding agent rebuilds each page and post template in the skeleton.
3. **Check:** each page of the build is compared with the original at the three widths.
4. **Ready:** open the result, or ask for changes and it refines it.

The look comes from how the pages render, not from the theme's PHP; PHP is read only to learn what
a feature does. Passwords, keys and salts from `wp-config.php` are never copied into the project.

## What you need

- **Rust 1.97 or newer** ([rustup.rs](https://rustup.rs), then `rustup update`).
  On Debian or Ubuntu the desktop app also needs:
  ```sh
  sudo apt-get install libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev libgl1-mesa-dev libgtk-3-dev
  ```
- **A coding agent**, signed in once in its own window: Claude Code (recommended), Codex, GitHub
  Copilot CLI, Gemini CLI and others; or an AI with an API key (Settings → AI).
- **Google Chrome, Chromium or Edge**, to open and photograph the pages.
- **Your WordPress site**:
  - its folder, the one with `wp-config.php` and `wp-content/` in it;
  - the site running on this computer (LocalWP, MAMP, wp-env, Docker…), with its address, such as `http://localhost:8080`.
- **To run the rebuilt site:** Docker, or Node 20.12+ and MongoDB.

`build-wp-cli doctor` checks the install and says what's missing.

## Run the app

From this folder (`build-wp/`):

```sh
cargo run --release -p build-wp
```

The first build takes several minutes. `cargo run -p build-wp` compiles faster and still runs well.

The first time, three short screens welcome you and ask which AI builds; you can skip them and
change it later in Settings. Then the app opens on **New rebuild**.

The window has two parts:

- **The sidebar**: **New rebuild**, your rebuilt sites (each with its address and status), and at
  the bottom the AI that builds and **Settings**.
- **The main area**: the New rebuild wizard, or the site you opened.

A site's screen shows its name, address and status, with **Open the website**, **Open folder**,
**Pause** while it builds, and **More** (rename, duplicate, delete). Under them, the four steps
(Study → Build → Check → Ready) with how alike the rebuild is, then four tabs:

- **Activity**: what the builder is doing, its questions and approvals, each check, and a box to
  ask for changes.
- **Pages**: the URL-only approval grid before building, followed by selected-page comparisons.
- **Data & admins**: validate/import the standalone export, review counts/warnings, and connect
  to the running local generated site to list/create/delete real accounts. Full account editing
  and role/status/password management are also available at the site's `/admin/users`.
- **Plugin rebuilder**: choose a plugin folder, describe the problem and start an AI follow-up
  that inspects functionality and asks about missing tables, options, ACF and external data.

<p align="center">
  <img src="docs/images/site-pages.png" alt="A rebuilt site in Build WP: its header and steps, and the Pages tab with each page's screenshot" width="85%">
</p>

To use the command line too:

```sh
cargo install --path apps/build-wp-cli    # installs `build-wp-cli`
build-wp-cli doctor
```

## Rebuild a site

1. **Start your WordPress site** on this computer.
2. Open Build WP and press **New rebuild**. The wizard has three steps:
   1. **Your site.** A WordPress folder next to the app (in the folder you started it from, or
      beside it) is found and picked for you. Otherwise press **Choose the folder…**, or drop the
      folder on the window. Then type the address the site opens at, for example `localhost:8080`.
   2. **Post templates.** Paste the address of one post for each post type (or just its path,
      like `/hello-world/`) and press **Add**. Skip it to rebuild only the pages.
   3. **Review.** Check the folder, address, post templates and where it's saved
      (`build-wp/output/<site>` next to the WordPress folder, unless you choose another), and
      which AI builds it. If the site's content needs a login, open **Site login** and enter an
      Application Password (WordPress → Users → Profile → Application Passwords) with your user
      name. It's kept in the system keychain and only sent to this site; the AI never sees it.
3. Optionally select the standalone plugin's JSON export on **Review**. Picking a file only
  validates it; project creation applies valid JSON. Invalid exports block starting.
4. Press **Start**. Discovery opens **Pages**: choose URLs, then **Approve selected pages & continue**.
  No selection means no build; the homepage is not implicitly included. Changed discovery asks
  again. The site's screen shows each step, questions and command approvals.

See [WordPress workflow and boundaries](docs/wordpress.md) for export installation, imports,
canonical titles/ACF mapping, account management and reuse of the branded admin template.

Rebuilding reads your site's files, so Build WP always works in Deep mode.

The engine Build WP is built on (Craft Anything) can do more than rebuild WordPress sites; those
screens aren't in the app, but its tools are still in the command line.

## Use the command line

The same rebuild, headless. Questions are asked in the terminal (`--unattended` answers them with
the first choice).

```sh
# Optional: the Application Password, if the site's content needs a login
export BUILD_WP_WP_USER=admin
export BUILD_WP_WP_APP_PASSWORD='abcd efgh ijkl mnop qrst uvwx'

build-wp-cli rebuild http://localhost:8080 "" \
  --wordpress-root /path/to/wordpress \
  --example-post /hello-world/ \
  --example-post http://localhost:8080/event/launch-party/
```

| Option | What it does |
|---|---|
| `--wordpress-root <folder>` | The WordPress folder (with `wp-config.php` and `wp-content/`) |
| `--example-post <address>` | A post its type's template is made from; repeat it for each post type |
| `--project-folder <folder>` | Where the project goes (default: `build-wp/output/<site>` next to the WordPress folder) |
| `--backend <name>` | Which AI builds (see `build-wp-cli ai list`) |
| `--rounds <n>` | How many times it refines after the first build (default 2) |

The second argument is an optional request, such as `"Keep the menu sticky"`. To ask for a change
later: `build-wp-cli rebuild http://localhost:8080 "Match the footer" --continue-in <project folder>`.

Each step is also a command of its own (and an MCP tool through `build-wp-cli mcp`):
`wp-root-check`, `wp-inventory-build`, `wp-core-map`, `wp-site-probe`, `wp-routes-list`,
`wp-content-export`, `wp-schema-build`, `wp-scaffold-write` and `wp-secrets-check`. Run any of them
with `--help` for its options.

## Run the rebuilt site

The project folder holds Build WP's records (`craft.json`, `capture/`, `checks/`) and the rebuilt
site in `app/`:

| Path in `app/` | What it is |
|---|---|
| `client/src/site/pages/` | One React page per WordPress page (`pages/index.js` lists them) |
| `client/src/site/templates/` | The post templates, and the fallbacks for anything else |
| `client/src/site/components/`, `styles/` | Header, footer, menus, forms, comments; the site's CSS |
| `client/src/admin/` | The admin portal |
| `server/` | The Node API, models and seed |
| `content/` | What was exported from WordPress, and `schema.json` (types, fields, taxonomies) |
| `inventory.json`, `MIGRATION.md` | Every file of the WordPress site and what became of it |

**With Docker** (nothing else to install):

```sh
cd <project folder>/app
cp .env.example .env    # set JWT_SECRET (openssl rand -hex 32), MONGO_USER and MONGO_PASSWORD
docker compose up --build
```

The site opens at http://localhost:8080 and the admin portal at http://localhost:8080/admin
(`HTTP_PORT` in `.env` changes the port). The first start loads the exported content into MongoDB;
the first visit to the admin portal creates the admin account.

**Without Docker** (Node 20.12+ and a MongoDB at `MONGODB_URI`):

```sh
cd <project folder>/app
cp .env.example .env
npm install
npm run seed            # loads content/ into MongoDB (safe to repeat)
npm run dev             # API on :4000, site on http://localhost:5173, admin on /admin
```

`npm run create-admin` makes an admin account from the terminal, and `npm test` checks the API.

## What's not done yet

- **Only the example posts are exported.** The other posts aren't imported into MongoDB yet; add
  them in the admin portal for now.
- **Pages that list posts** (the blog page, archives) are photographed but not compared, because the
  preview the checks use has no database.
- **WooCommerce** shop features aren't rebuilt.
- Build WP is early: check the rebuilt site before you publish it.

**Responsible use.** Rebuild sites you own or are allowed to copy. When the builder installs a
project's dependencies, those packages can run code on your computer; Build WP asks before each new
kind of command.

## Development

```sh
cargo test -p build-wp-wordpress    # the WordPress tools
cargo test -p build-wp-ai --lib     # the rebuild workflow
cargo test -p build-wp-ui-egui      # the desktop app
cargo clippy --workspace --all-targets
cargo xtask layers                  # crate dependency rules
```

The generated app's tests need a MongoDB: `TEST_MONGODB_URI=mongodb://… npm test` in a generated `app/`.

| Where | What |
|---|---|
| `crates/wordpress/` | The `wp_*` tools, and `scaffold/`: the React + Node + MongoDB app every rebuild starts from |
| `crates/ai/src/rebuild/kinds/wordpress.rs` | What the builder is told, and how a WordPress build is checked |
| `crates/ai/src/rebuild/study.rs` | The study (`study_wordpress`) |
| `crates/ui-egui/src/wordpress.rs` | The New rebuild wizard |
| `crates/ui-egui/src/project.rs`, `sidebar.rs`, `theme.rs` | A site's screen, the sidebar of sites, and the look (light by default, one indigo accent) |
| `apps/build-wp/`, `apps/build-wp-cli/` | The desktop app and the CLI |

[AGENTS.md](AGENTS.md) has the coding rules. The docs in [`docs/`](docs/) describe the engine Build WP is built on.

## License

Build WP is a fork of Craft Anything and keeps its license: [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option. Required notices are in [NOTICE](NOTICE), and bundled
fonts, icons and other assets are listed with their licenses in [ATTRIBUTION.md](ATTRIBUTION.md).
