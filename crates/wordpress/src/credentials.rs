//! The WordPress Application Password. The desktop app keeps it in the system keychain and puts
//! it in the session (`session.ext`) for the run; the command line reads it from the environment.
//! It's never a tool parameter, so a coding agent never sees it, and it's never logged or written.

use std::sync::Arc;

/// Environment variables the command line reads the login from.
pub const USER_ENV: &str = "BUILD_WP_WP_USER";
pub const PASSWORD_ENV: &str = "BUILD_WP_WP_APP_PASSWORD";

#[derive(Clone, PartialEq, Eq)]
pub struct WpCredentials {
    pub user: String,
    pub app_password: String,
}

impl std::fmt::Debug for WpCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.redacted())
    }
}

impl WpCredentials {
    pub fn new(user: impl Into<String>, app_password: impl Into<String>) -> Self {
        WpCredentials { user: user.into().trim().to_string(), app_password: app_password.into().trim().to_string() }
    }

    /// The user name with the password hidden, for messages.
    pub fn redacted(&self) -> String {
        format!("The login for {:?} (password hidden)", self.user)
    }

    pub fn is_complete(&self) -> bool {
        !self.user.is_empty() && !self.app_password.is_empty()
    }

    /// From the environment, when both variables are set.
    pub fn from_env() -> Option<WpCredentials> {
        let c = WpCredentials::new(std::env::var(USER_ENV).ok()?, std::env::var(PASSWORD_ENV).ok()?);
        c.is_complete().then_some(c)
    }

    /// The session's (set by the app for this site), else the environment's.
    pub fn for_session(session: &build_wp_engine::Session) -> Option<Arc<WpCredentials>> {
        session.ext.get::<WpCredentials>().filter(|c| c.is_complete()).or_else(|| WpCredentials::from_env().map(Arc::new))
    }

    /// The keychain entry name for a site (`wp:http://localhost:8080`).
    pub fn key_name(origin: &str) -> String {
        format!("wp:{}", origin.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_shows_the_password() {
        let c = WpCredentials::new(" admin ", " abcd efgh ");
        assert_eq!(c.user, "admin");
        assert!(!format!("{c:?}").contains("abcd"));
        assert_eq!(WpCredentials::key_name("http://localhost:8080/"), "wp:http://localhost:8080");
    }
}
