//! WordPress → React + Node + MongoDB. Everything Build WP learns about a WordPress site before
//! a coding agent rebuilds it, as tools (registered next to the engine's own through
//! `Engine::shared_with`):
//!
//! - [`root`]: the WordPress folder, its version, themes and plugins; [`config`] reads
//!   `wp-config.php` in memory and keeps its secrets out of everything written.
//! - [`inventory`]: the coverage ledger (`inventory.json`): every file listed, classified, and
//!   marked read, mapped or skipped with a reason.
//! - [`coremap`]: what the custom code registers and calls (post types, taxonomies, shortcodes,
//!   REST routes, AJAX actions, scripts), for features and data, never to port templates.
//! - [`site`], [`sitemap`] and [`routes`]: every URL the running site answers, each labelled with
//!   the template WordPress used for it (from its `<body>` classes).
//! - [`content`]: posts, pages, custom post types, terms, menus, media, comments, forms and
//!   settings over the REST API (an Application Password reads what's private), with the optional
//!   MySQL fallback in [`db`] for what REST doesn't expose.
//! - [`schema`]: `schema.json`, which drives the admin portal.
//! - [`scaffold`]: the React + Node + MongoDB skeleton the builder fills in.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

/// A constant regular expression, compiled once. `None` only when the pattern itself is broken
/// (a bug the tests catch), so callers degrade instead of crashing.
macro_rules! pattern {
    ($p:expr) => {{
        static RE: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| regex::Regex::new($p).ok());
        RE.as_ref()
    }};
}

pub mod admin_client;
pub mod config;
pub mod content;
pub mod coremap;
pub mod credentials;
pub mod db;
pub mod import;
pub mod inventory;
pub mod output;
pub mod root;
pub mod routes;
pub mod scaffold;
pub mod schema;
pub mod site;
pub mod sitemap;
pub mod tools;

pub use credentials::WpCredentials;
pub use tools::specs as tools;
