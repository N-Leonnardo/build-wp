//! The running site: its address, an HTTP client bounded in time and size, the REST API root, and
//! when an Application Password may be sent (only to the site itself, and only over HTTPS or to a
//! local address).

use crate::credentials::WpCredentials;
use base64::Engine as _;
use build_wp_evidence::{ErrorCode, ToolError};
use serde_json::Value;
use std::time::Duration;

/// The most of one response body read.
pub const MAX_BODY: u64 = 32 * 1024 * 1024;

/// A site address split into its parts. WordPress may live under a path (`http://localhost/blog`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteUrl {
    pub scheme: String,
    /// Host with its port, lower-cased (`localhost:8080`).
    pub authority: String,
    /// The install's path without a trailing slash (`""` or `/blog`).
    pub base: String,
}

impl SiteUrl {
    pub fn parse(url: &str) -> Result<SiteUrl, ToolError> {
        let bad = || {
            ToolError::invalid(format!("{url:?} isn't a web address."))
                .with_remediation("Give the address the WordPress site opens at, like http://localhost:8080 or https://mysite.local.")
        };
        let url = url.trim();
        let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(bad());
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = rest.get(..end).unwrap_or_default().to_ascii_lowercase();
        if authority.is_empty() || authority.contains('@') || authority.contains(char::is_whitespace) {
            return Err(bad());
        }
        let path = rest.get(end..).unwrap_or_default();
        let path = path.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
        Ok(SiteUrl { scheme, authority, base: path.to_string() })
    }

    /// `http://localhost:8080`.
    pub fn origin(&self) -> String {
        format!("{}://{}", self.scheme, self.authority)
    }

    /// The site's home address, ending in `/`.
    pub fn home(&self) -> String {
        format!("{}{}/", self.origin(), self.base)
    }

    /// An address under the install: `at("/wp-sitemap.xml")`.
    pub fn at(&self, path: &str) -> String {
        format!("{}{}/{}", self.origin(), self.base, path.trim_start_matches('/'))
    }

    pub fn host(&self) -> &str {
        match self.authority.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or_default(),
            None => self.authority.rsplit_once(':').map_or(self.authority.as_str(), |(h, _)| h),
        }
    }

    /// Whether the host is this computer or a local development name.
    pub fn is_local(&self) -> bool {
        let h = self.host().trim_end_matches('.');
        h == "localhost"
            || h == "::1"
            || h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_private())
            || [".localhost", ".local", ".test", ".lndo.site", ".ddev.site", ".wip"].iter().any(|s| h.ends_with(s))
    }

    /// Whether `url` is on this site (same scheme-less origin and under the install path).
    pub fn owns(&self, url: &str) -> bool {
        let Ok(other) = SiteUrl::parse(url) else { return false };
        other.authority == self.authority && (self.base.is_empty() || other.base == self.base || other.base.starts_with(&format!("{}/", self.base)))
    }

    /// The path of one of this site's URLs relative to the install (`/about/`), with its query.
    pub fn path_of(&self, url: &str) -> Option<String> {
        if !self.owns(url) {
            return None;
        }
        let rest = url.split_once("://")?.1;
        let start = rest.find('/').unwrap_or(rest.len());
        let full = rest.get(start..).unwrap_or_default();
        let full = full.split('#').next().unwrap_or_default();
        let path = full.strip_prefix(&self.base).unwrap_or(full);
        Some(if path.is_empty() || path.starts_with('?') { format!("/{path}") } else { path.to_string() })
    }

    /// Whether credentials may be sent here: HTTPS, or a local address (WordPress itself only
    /// accepts Application Passwords over plain HTTP on a local environment).
    pub fn may_send_credentials(&self) -> bool {
        self.scheme == "https" || self.is_local()
    }
}

/// One fetched response.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub status: u16,
    /// The address after redirects.
    pub final_url: String,
    pub body: String,
    pub total_pages: Option<u32>,
    pub total: Option<u64>,
    pub content_type: String,
    /// `Link: <…>; rel="https://api.w.org/"`, the REST root WordPress announces.
    pub api_link: Option<String>,
}

/// An HTTP client for one site. Credentials go only to that site.
pub struct Client {
    agent: ureq::Agent,
    pub site: SiteUrl,
    auth: Option<String>,
    /// The REST root (`http://…/wp-json/` or `http://…/?rest_route=/`), once found.
    pub rest_root: Option<String>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("site", &self.site).field("authenticated", &self.auth.is_some()).field("rest_root", &self.rest_root).finish()
    }
}

impl Client {
    pub fn new(site: SiteUrl, credentials: Option<&WpCredentials>, timeout: Duration) -> Result<Client, ToolError> {
        let auth = match credentials {
            Some(c) if !site.may_send_credentials() => {
                return Err(ToolError::new(ErrorCode::NoPermission, "The Application Password would be sent unencrypted to a site that isn't local.")
                    .with_remediation(format!("Use the site's https:// address, or a local address. {} wasn't used.", c.redacted())));
            }
            Some(c) => Some(format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", c.user, c.app_password)))),
            None => None,
        };
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent(concat!("BuildWP/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(10).min(timeout)))
            .timeout_global(Some(timeout))
            .max_redirects(8)
            .build()
            .new_agent();
        Ok(Client { agent, site, auth, rest_root: None })
    }

    pub fn authenticated(&self) -> bool {
        self.auth.is_some()
    }

    /// GET a URL. Credentials are attached only for this site's own addresses.
    pub fn get(&self, url: &str) -> Result<Fetched, ToolError> {
        let mut req = self.agent.get(url).header("accept", "application/json, text/html;q=0.9, */*;q=0.5");
        if let Some(auth) = &self.auth
            && self.site.owns(url)
        {
            req = req.header("authorization", auth.as_str());
        }
        let resp = req.call().map_err(|e| {
            let code = if matches!(e, ureq::Error::Timeout(_)) { ErrorCode::TimedOut } else { ErrorCode::EngineMissing };
            ToolError::new(code, format!("Couldn't load {url}: {e}"))
                .with_remediation("Check that the WordPress site is running at this address, then try again.")
        })?;
        let status = resp.status().as_u16();
        let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let total_pages = header("x-wp-totalpages").and_then(|v| v.trim().parse().ok());
        let total = header("x-wp-total").and_then(|v| v.trim().parse().ok());
        let content_type = header("content-type").unwrap_or_default();
        let api_link = resp.headers().get_all("link").iter().filter_map(|v| v.to_str().ok()).find_map(api_link);
        let final_url = {
            use ureq::ResponseExt as _;
            resp.get_uri().to_string()
        };
        let body = resp.into_body().with_config().limit(MAX_BODY).read_to_string().map_err(|e| {
            ToolError::new(ErrorCode::Truncated, format!("Couldn't read all of {url}: {e}"))
                .with_remediation("The page may be larger than 32 MB, or the site stopped answering.")
        })?;
        Ok(Fetched { status, final_url, body, total_pages, total, content_type, api_link })
    }

    /// GET JSON; a non-2xx answer is an error naming the status.
    pub fn get_json(&self, url: &str) -> Result<(Value, Fetched), ToolError> {
        let f = self.get(url)?;
        if !(200..300).contains(&f.status) {
            let code = match f.status {
                401 | 403 => ErrorCode::NoPermission,
                404 => ErrorCode::NotFound,
                _ => ErrorCode::ProgramFailed,
            };
            let message: String = serde_json::from_str::<Value>(&f.body)
                .ok()
                .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_default()
                .chars()
                .take(300)
                .collect();
            return Err(ToolError::new(
                code,
                format!("{url} answered {}{}", f.status, if message.is_empty() { String::new() } else { format!(": {message}") }),
            )
            .with_details(serde_json::json!({"status": f.status})));
        }
        let v = serde_json::from_str(&f.body).map_err(|e| ToolError::new(ErrorCode::GarbledOutput, format!("{url} didn't answer with JSON: {e}")))?;
        Ok((v, f))
    }

    /// Find the REST root: the `Link` header on the home page, else `/wp-json/`, else
    /// `/?rest_route=/` (sites without pretty permalinks).
    pub fn discover_rest(&mut self) -> Result<(String, Value), ToolError> {
        let mut tried = Vec::new();
        if let Ok(home) = self.get(&self.site.home())
            && let Some(link) = home.api_link.filter(|l| self.site.owns(l))
        {
            tried.push(link);
        }
        tried.push(self.site.at("/wp-json/"));
        tried.push(self.site.at("/?rest_route=/"));
        tried.dedup();
        let mut last = None;
        for root in tried {
            match self.get_json(&root) {
                Ok((v, _)) if v.get("namespaces").is_some() => {
                    self.rest_root = Some(root.clone());
                    return Ok((root, v));
                }
                Ok(_) => last = Some(ToolError::new(ErrorCode::GarbledOutput, format!("{root} isn't a WordPress REST API index."))),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| ToolError::new(ErrorCode::NotFound, "No REST API found.")).with_remediation(
            "Check the site address, and that the REST API isn't disabled by a security plugin. Build WP reads the site's content through it.",
        ))
    }

    /// The URL of a REST route (`wp/v2/posts`) with a query, under the discovered root.
    pub fn rest(&self, route: &str, query: &[(&str, String)]) -> String {
        let root = self.rest_root.clone().unwrap_or_else(|| self.site.at("/wp-json/"));
        let route = route.trim_start_matches('/');
        let q: String = query.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&");
        if let Some(base) = root.strip_suffix("?rest_route=/") {
            let sep = if q.is_empty() { "" } else { "&" };
            format!("{base}?rest_route=/{}{sep}{q}", encode_path(route))
        } else {
            let sep = if q.is_empty() { "" } else { "?" };
            format!("{root}{route}{sep}{q}")
        }
    }

    /// Every item of a paginated REST collection (`per_page=100`), up to `cap`.
    pub fn collect(&self, route: &str, query: &[(&str, String)], cap: usize, cancel: &dyn Fn() -> bool) -> Result<Vec<Value>, ToolError> {
        let mut out = Vec::new();
        let mut page = 1u32;
        loop {
            if cancel() {
                return Err(ToolError::cancelled());
            }
            let mut q: Vec<(&str, String)> = query.to_vec();
            q.push(("per_page", "100".into()));
            q.push(("page", page.to_string()));
            let (v, f) = self.get_json(&self.rest(route, &q))?;
            let Value::Array(items) = v else { break };
            let n = items.len();
            out.extend(items);
            if out.len() >= cap {
                out.truncate(cap);
                break;
            }
            let last = f.total_pages.map_or(n < 100, |t| page >= t);
            if last || n == 0 {
                break;
            }
            page += 1;
        }
        Ok(out)
    }
}

/// The REST root in a `Link` header value.
fn api_link(value: &str) -> Option<String> {
    value.split(',').find(|part| part.contains("rel=\"https://api.w.org/\"")).and_then(|part| {
        let start = part.find('<')? + 1;
        let end = part.find('>')?;
        part.get(start..end).map(str::to_string)
    })
}

/// Percent-encode a query value.
pub fn encode(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn encode_path(v: &str) -> String {
    v.split('/').map(encode).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_site_address() {
        let s = SiteUrl::parse("http://LocalHost:8080/blog/?x=1").unwrap();
        assert_eq!((s.scheme.as_str(), s.authority.as_str(), s.base.as_str()), ("http", "localhost:8080", "/blog"));
        assert_eq!(s.home(), "http://localhost:8080/blog/");
        assert_eq!(s.at("/wp-json/"), "http://localhost:8080/blog/wp-json/");
        assert!(s.owns("http://localhost:8080/blog/about/"));
        assert!(!s.owns("http://localhost:8080/other/"));
        assert!(!s.owns("http://evil.example/blog/"));
        assert_eq!(s.path_of("http://localhost:8080/blog/about/#top").as_deref(), Some("/about/"));
        assert_eq!(s.path_of("http://localhost:8080/blog").as_deref(), Some("/"));
        assert_eq!(s.path_of("http://localhost:8080/blog/?s=x").as_deref(), Some("/?s=x"));
        assert!(SiteUrl::parse("ftp://x").is_err() && SiteUrl::parse("http://user:pw@host/").is_err());
    }

    #[test]
    fn credentials_go_only_over_https_or_to_local_sites() {
        for (url, ok) in [
            ("http://localhost:8080", true),
            ("http://mysite.local", true),
            ("http://127.0.0.1", true),
            ("http://[::1]:8080", true),
            ("https://example.com", true),
            ("http://example.com", false),
        ] {
            assert_eq!(SiteUrl::parse(url).unwrap().may_send_credentials(), ok, "{url}");
        }
        let creds = WpCredentials::new("admin", "abcd efgh ijkl mnop");
        let err = Client::new(SiteUrl::parse("http://example.com").unwrap(), Some(&creds), Duration::from_secs(5)).unwrap_err();
        assert!(!err.message.contains("abcd") && !err.remediation.unwrap_or_default().contains("abcd"));
    }

    #[test]
    fn builds_rest_urls_for_both_root_styles() {
        let mut c = Client::new(SiteUrl::parse("http://localhost:8080").unwrap(), None, Duration::from_secs(5)).unwrap();
        c.rest_root = Some("http://localhost:8080/wp-json/".into());
        assert_eq!(c.rest("wp/v2/posts", &[("per_page", "100".into())]), "http://localhost:8080/wp-json/wp/v2/posts?per_page=100");
        c.rest_root = Some("http://localhost:8080/?rest_route=/".into());
        assert_eq!(c.rest("wp/v2/posts", &[("search", "a b".into())]), "http://localhost:8080/?rest_route=/wp/v2/posts&search=a%20b");
        assert_eq!(api_link(r#"<http://localhost:8080/wp-json/>; rel="https://api.w.org/""#).as_deref(), Some("http://localhost:8080/wp-json/"));
    }
}
