//! Loopback-only scaffold admin bridge. Secrets live only in session extensions / worker memory.
//! No credentials, operation passwords, server error text, cookies or CSRF tokens enter tools.

use crate::site::SiteUrl;
use build_wp_engine::tool::{Ctx, ToolOutput};
use build_wp_evidence::{ErrorCode, ToolError};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

/// Deliberately neither Serialize nor Deserialize. Debug is fully redacted (including URL/email).
pub struct AdminCredentials {
    pub base_url: String,
    pub email: String,
    pub password: String,
}

impl std::fmt::Debug for AdminCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AdminCredentials([redacted])")
    }
}

/// Trusted UI/CLI worker input, NEVER JSON tool arguments. Not persisted or sent to an agent.
pub enum AdminOperation {
    List,
    Create { name: String, email: String, password: String, role: String },
    Delete { id: String },
}

impl std::fmt::Debug for AdminOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::List => "List",
            Self::Create { .. } => "Create([redacted])",
            Self::Delete { .. } => "Delete([redacted])",
        })
    }
}

/// Insert one pending operation and credentials into the session immediately before dispatch.
/// `run` removes both slots before I/O, so a tool call cannot replay a password-bearing action.
#[derive(Debug)]
pub struct PendingAdmin(pub AdminOperation);

fn invalid(message: &str) -> ToolError {
    ToolError::invalid(message)
        .with_remediation("Use a running local Build WP server and enter the admin login in the trusted account dialog, not in tool arguments.")
}

fn endpoint(credentials: &AdminCredentials) -> Result<SiteUrl, ToolError> {
    // SiteUrl errors interpolate input; never forward them (a malformed URL may contain a secret).
    if credentials.base_url.len() > 2048 || credentials.base_url.contains(['?', '#', '%', '\\']) || credentials.base_url.chars().any(char::is_control) {
        return Err(invalid("The admin server URL must be a plain loopback HTTP(S) URL."));
    }
    let site = SiteUrl::parse(&credentials.base_url).map_err(|_| invalid("The admin server URL is invalid."))?;
    let host = site.host();
    // Do not use SiteUrl::is_local(): it includes private networks and development domains.
    // Only numeric loopback and exact localhost are accepted, never .local/.test/private LAN.
    let loopback = host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
    let authority = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    let suffix = site.authority.strip_prefix(&authority).ok_or_else(|| invalid("The loopback authority is malformed."))?;
    if !loopback
        || (!suffix.is_empty() && !suffix.strip_prefix(':').is_some_and(|s| s.parse::<u16>().is_ok_and(|p| p > 0)))
        || site.base.split('/').any(|s| s == "." || s == "..")
        || site.base.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid("Admin credentials may only be sent to a loopback server."));
    }
    if credentials.email.is_empty() || credentials.email.len() > 200 || credentials.password.is_empty() || credentials.password.len() > 200 {
        return Err(invalid("An admin email and password are required."));
    }
    Ok(site)
}

struct Bridge {
    site: SiteUrl,
    agent: ureq::Agent,
    cookies: BTreeMap<String, String>,
    csrf: Option<String>,
    deadline: std::time::Instant,
}

impl Bridge {
    fn new(credentials: &AdminCredentials) -> Result<Self, ToolError> {
        let site = endpoint(credentials)?;
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(8)))
            .user_agent("BuildWp-dev")
            .build()
            .new_agent();
        Ok(Self { site, agent, cookies: BTreeMap::new(), csrf: None, deadline: std::time::Instant::now() + Duration::from_secs(30) })
    }

    fn send(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, ToolError> {
        if std::time::Instant::now() >= self.deadline {
            return Err(ToolError::new(ErrorCode::TimedOut, "The local admin operation timed out."));
        }
        if !allowed(method, path) {
            return Err(invalid("This admin bridge does not permit that method or endpoint."));
        }
        let cookie = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        let csrf = self.csrf.clone().unwrap_or_default();
        let url = self.site.at(path);
        let bytes = body.map(serde_json::to_vec).transpose().map_err(|_| invalid("The admin request is not valid JSON."))?.unwrap_or_default();
        if bytes.len() > 4096 {
            return Err(invalid("The admin request exceeds 4 KiB."));
        }
        // Never propagate ureq error text: it can contain request/redirect URLs or server data.
        let response = match method {
            "GET" => self.agent.get(&url).header("accept", "application/json").header("cookie", &cookie).call(),
            "POST" => {
                self.agent.post(&url).header("content-type", "application/json").header("cookie", &cookie).header("x-csrf-token", &csrf).send(bytes.as_slice())
            }
            "DELETE" => self.agent.delete(&url).header("cookie", &cookie).header("x-csrf-token", &csrf).call(),
            _ => return Err(invalid("Unsupported admin method.")),
        }
        .map_err(|e| {
            let code = if matches!(e, ureq::Error::Timeout(_)) { ErrorCode::TimedOut } else { ErrorCode::ProgramFailed };
            ToolError::new(code, "Couldn't reach the local admin API.")
                .with_remediation("Start the generated server and verify its local port; credentials and server details were not logged.")
        })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let (code, message) = match status {
                401 => (ErrorCode::NoPermission, "The admin login was refused."),
                403 => (ErrorCode::NoPermission, "The account lacks permission, or its CSRF session was refused."),
                409 => (ErrorCode::BadInput, "An account already exists or another setup request won. Refresh and sign in."),
                400 | 422 => {
                    (ErrorCode::BadInput, "The server refused the account change. Check field limits, duplicate email and last-admin/self-deletion rules.")
                }
                429 => (ErrorCode::ProgramFailed, "The local server rate-limited the login. Wait before retrying."),
                300..=399 => (ErrorCode::NoPermission, "Admin redirects are blocked to prevent credential leakage."),
                _ => (ErrorCode::ProgramFailed, "The local admin API failed. Check the server independently; its response was not exposed."),
            };
            return Err(ToolError::new(code, message).with_details(json!({"status": status})));
        }
        for header in response.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()) {
            if header.len() > 4096 {
                return Err(invalid("The local server sent an oversized session cookie."));
            }
            if let Some((name, value)) = header.split(';').next().and_then(|s| s.split_once('='))
                && ["bwp_session", "bwp_csrf"].contains(&name)
                && !value.is_empty()
                && value.bytes().all(|c| c.is_ascii_graphic() && c != b';' && c != b',')
            {
                self.cookies.insert(name.to_string(), value.to_string());
            }
        }
        let content = response
            .into_body()
            .with_config()
            .limit(1024 * 1024)
            .read_to_string()
            .map_err(|_| invalid("The admin response is unreadable or exceeds 1 MiB."))?;
        let value: Value = serde_json::from_str(&content).map_err(|_| invalid("The local admin API returned invalid JSON."))?;
        if let Some(token) = value.get("csrfToken").and_then(Value::as_str) {
            if token.len() > 256 || !token.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
                return Err(invalid("The local admin API returned an invalid CSRF token."));
            }
            self.csrf = Some(token.into());
        }
        if self.csrf.is_none() {
            self.csrf = self.cookies.get("bwp_csrf").cloned();
        }
        Ok(value)
    }

    fn login(&mut self, credentials: &AdminCredentials) -> Result<(), ToolError> {
        self.send("POST", "/api/auth/login", Some(&json!({"email": credentials.email, "password": credentials.password})))?;
        if !self.cookies.contains_key("bwp_session") || !self.cookies.contains_key("bwp_csrf") || self.csrf.is_none() {
            return Err(invalid("The admin login did not establish a cookie and CSRF session."));
        }
        Ok(())
    }

    fn needed(&mut self) -> Result<bool, ToolError> {
        self.send("GET", "/api/admin/setup", None)?
            .get("needed")
            .and_then(Value::as_bool)
            .ok_or_else(|| invalid("The setup endpoint did not return a boolean needed field."))
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn allowed(method: &str, path: &str) -> bool {
    matches!((method, path), ("GET" | "POST", "/api/admin/setup") | ("POST", "/api/auth/login") | ("GET" | "POST", "/api/admin/users"))
        || method == "DELETE" && path.strip_prefix("/api/admin/users/").is_some_and(valid_id)
}

// Whitelist output instead of merely stripping passwordHash: server errors/extra fields must
// never smuggle a request password, signed cookie or token back into tool logs.
fn safe_user(value: &Value) -> Result<Value, ToolError> {
    let object = value.as_object().ok_or_else(|| invalid("The admin API returned an invalid user."))?;
    let mut out = serde_json::Map::new();
    for key in ["id", "_id", "name", "email", "role", "status", "createdAt", "updatedAt", "lastLoginAt"] {
        if let Some(v) = object.get(key) {
            if !v.is_null() && (!v.is_string() || v.as_str().is_some_and(|s| s.len() > 512)) {
                return Err(invalid("The admin API returned an invalid user field."));
            }
            out.insert(key.into(), v.clone());
        }
    }
    Ok(Value::Object(out))
}

fn echoes(v: &Value, secret: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    match v {
        Value::String(s) => s.contains(secret),
        Value::Array(a) => a.iter().any(|v| echoes(v, secret)),
        Value::Object(o) => o.iter().any(|(k, v)| k.contains(secret) || echoes(v, secret)),
        _ => false,
    }
}

fn safe_result(value: Value, credentials: &AdminCredentials, extra_secret: Option<&str>, bridge: &Bridge) -> Result<Value, ToolError> {
    let out = if let Some(items) = value.get("items").and_then(Value::as_array) {
        if items.len() > 10000 {
            return Err(invalid("The admin user list exceeds 10,000 users."));
        }
        json!({"items": items.iter().map(safe_user).collect::<Result<Vec<_>, _>>()?})
    } else if value.get("deleted").and_then(Value::as_bool) == Some(true) {
        json!({"deleted": true})
    } else {
        safe_user(value.get("user").unwrap_or(&value))?
    };
    // A compromised/misconfigured local service must not echo the submitted password in a name.
    if echoes(&out, &credentials.password)
        || extra_secret.is_some_and(|s| echoes(&out, s))
        || bridge.cookies.values().any(|s| echoes(&out, s))
        || bridge.csrf.as_deref().is_some_and(|s| echoes(&out, s))
    {
        return Err(invalid("The local server echoed sensitive input; the response was withheld."));
    }
    Ok(out)
}

pub fn users(credentials: &AdminCredentials) -> Result<Value, ToolError> {
    let mut bridge = Bridge::new(credentials)?;
    if bridge.needed()? {
        return Ok(json!({"setup_needed": true, "items": []}));
    }
    bridge.login(credentials)?;
    let value = bridge.send("GET", "/api/admin/users", None)?;
    safe_result(value, credentials, None, &bridge)
}

pub fn create(credentials: &AdminCredentials, name: &str, email: &str, password: &str, role: &str) -> Result<Value, ToolError> {
    if name.trim().is_empty()
        || name.len() > 100
        || !email.contains('@')
        || email.len() > 200
        || !(12..=200).contains(&password.len())
        || !["admin", "editor", "author", "member"].contains(&role)
    {
        return Err(invalid("Account fields are invalid: name 1–100, email at most 200, password 12–200 characters, supported role required."));
    }
    let mut bridge = Bridge::new(credentials)?;
    let body = json!({"name": name, "email": email, "password": password, "role": role});
    let result = if bridge.needed()? {
        if role != "admin" {
            return Err(invalid("First-run setup must create an admin account."));
        }
        bridge.send("POST", "/api/admin/setup", Some(&body))?
    } else {
        bridge.login(credentials)?;
        bridge.send("POST", "/api/admin/users", Some(&body))?
    };
    safe_result(result, credentials, Some(password), &bridge)
}

pub fn delete(credentials: &AdminCredentials, id: &str) -> Result<Value, ToolError> {
    if !valid_id(id) {
        return Err(invalid("A user id must be 24 lowercase hexadecimal characters."));
    }
    let mut bridge = Bridge::new(credentials)?;
    if bridge.needed()? {
        return Err(invalid("Create the first admin before deleting accounts."));
    }
    bridge.login(credentials)?;
    let value = bridge.send("DELETE", &format!("/api/admin/users/{id}"), None)?;
    safe_result(value, credentials, None, &bridge)
}

/// Zero-argument engine seam. Both session extensions are consumed even on validation failure.
/// Register with ACCESSES_NETWORK | MUTATES_SESSION | MUTATES_DEVICE (account mutation consent).
pub fn run(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let pending = ctx.session.ext.remove::<PendingAdmin>();
    let credentials = ctx.session.ext.remove::<AdminCredentials>();
    if !params.as_object().is_some_and(|o| o.is_empty()) {
        return Err(invalid("Admin operations accept no tool arguments; use the trusted account dialog."));
    }
    let pending = pending.ok_or_else(|| invalid("No trusted admin operation is pending."))?;
    let credentials = credentials.ok_or_else(|| invalid("No ephemeral admin login is available."))?;
    let result = match &pending.0 {
        AdminOperation::List => users(&credentials),
        AdminOperation::Create { name, email, password, role } => create(&credentials, name, email, password, role),
        AdminOperation::Delete { id } => delete(&credentials, id),
    }?;
    Ok(ToolOutput::Value(result))
}
