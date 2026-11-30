//! Exercise the public import and loopback admin backend as consumed by the desktop/tools.
use build_wp_wordpress::{admin_client, import};

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

fn write(path: &Path, value: &Value) {
    std::fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}
fn temp() -> tempfile::TempDir {
    // macOS /var is a system symlink; keep fixtures canonical so actual symlink guards stay strict.
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn export() -> Value {
    json!({"format": "build-wp", "version": 1, "site": {"name": "Fixture", "url": "https://example.invalid"}, "types": {}, "taxonomies": {},
        "posts": [{"id": 4, "type": "page", "status": "private", "slug": "home", "post_title": "Canonical", "title": "Wrong",
            "link": "https://example.invalid/home/", "author": 2, "parent": 0,
            "content": "<img src=\"https://example.invalid/wp-content/uploads/2026/a.jpg\">",
            "terms": {"topic": [{"id": 8, "name": "News", "slug": "news"}]},
            "meta": {"rating": 5, "api_key": "sk-test-omitted", "nested": {"session_tokens": "fake-session", "safe": true}},
            "acf": {"title": "ACF must not win", "hero": {"headline": "Nested", "slides": [{"name": "First", "image": {"url": "https://example.invalid/wp-content/uploads/2026/a.jpg"}}]},
                "related": [{"ID": 9, "post_title": "Reference", "post_content": "do not expand", "post_password": "fake-password"}]},
            "acf_raw": {"related": [9], "hero": {"headline": "Nested"}}}],
        "media": [{"id": 12, "title": "Image", "source_url": "https://example.invalid/wp-content/uploads/2026/a.jpg", "mime_type": "image/jpeg", "media_details": {"file": "2026/a.jpg", "sizes": {}}}],
        "users": [{"id": 2, "name": "Writer", "slug": "writer", "user_pass": "fake-hash", "email": "writer@example.invalid"}],
        "acf_fields": [{"key": "group_fake", "location": [[{"param": "post_type", "operator": "==", "value": "page"}]], "fields": [{"name": "hero", "label": "Hero", "type": "group", "sub_fields": [{"name": "headline", "type": "text"}]}]}],
        "settings": {"title": "Fixture", "show_on_front": "page", "page_on_front": 4, "admin_email": "not-imported@example.invalid", "smtp_password": "fake-secret"}})
}

#[test]
fn normalizes_real_seed_layout_canonical_titles_nested_acf_and_media_without_network() {
    let tmp = temp();
    let input = tmp.path().join("source.json");
    write(&input, &export());
    let summary = import::preview(&input).unwrap();
    assert_eq!((summary.posts, summary.pages, summary.media, summary.terms, summary.users, summary.acf_fields), (0, 1, 1, 1, 1, 2));
    let root = tmp.path().join("wp");
    std::fs::create_dir_all(root.join("wp-content/uploads/2026")).unwrap();
    std::fs::write(root.join("wp-content/uploads/2026/a.jpg"), b"not-an-image").unwrap();
    let output = tmp.path().join("project");
    std::fs::create_dir_all(output.join(".build-wp")).unwrap();
    build_wp_wordpress::routes::Routes { templates: [("page-template-landing".into(), 1)].into_iter().collect(), ..Default::default() }
        .save(&output.join(".build-wp/routes.json"))
        .unwrap();
    import::apply(&input, &output, Some(&root)).unwrap();
    let items = read(&output.join("content/posts/page.json"));
    let post = &items[0];
    assert_eq!(post["post_title"], "Canonical");
    assert_eq!(post["title"]["raw"], "Canonical");
    assert_eq!(post["acf"]["title"], "ACF must not win");
    assert_eq!(post["acf_raw"]["related"], json!([9]));
    assert_eq!(post["acf"]["related"][0], json!({"id": 9, "post_title": "Reference", "title": "Reference"}));
    assert_eq!(post["title_map"]["/acf/hero/slides/0/name"], "First");
    assert_eq!(post["acf"]["hero"]["slides"][0]["image"]["url"], "/wp-content/uploads/2026/a.jpg");
    assert_eq!(post["content"], "<img src=\"/wp-content/uploads/2026/a.jpg\">");
    assert_eq!(post["topic"], json!([8]));
    assert_eq!(std::fs::read(output.join("server/uploads/2026/a.jpg")).unwrap(), b"not-an-image");
    assert_eq!(read(&output.join("content/authors.json"))[0]["name"], "Writer");
    let schema = read(&output.join("content/schema.json"));
    assert!(schema["pageTemplates"].get("landing").is_some(), "import preserves route-derived template schema");
    assert_eq!(schema["types"][0]["fields"].as_array().unwrap().iter().find(|f| f["name"] == "hero").unwrap()["type"], "group");
    assert_eq!(schema["site"]["pageOnFront"], "4");
    let retained = std::fs::read_to_string(output.join(".build-wp/import.json")).unwrap();
    for secret in ["sk-test-omitted", "fake-session", "fake-password", "fake-hash", "fake-secret", "writer@example.invalid"] {
        assert!(!retained.contains(secret), "retained secret {secret}");
    }
    assert_eq!(read(&output.join("content/db/postmeta.json"))["4"]["build_wp_import"]["post_title"], "Canonical");
}

#[test]
fn idempotent_apply_reapply_and_invalid_input_preserve_existing_data() {
    let tmp = temp();
    let input = tmp.path().join("source.json");
    write(&input, &export());
    let output = tmp.path().join("project");
    std::fs::create_dir_all(output.join("content")).unwrap();
    std::fs::write(output.join("content/unrelated.json"), b"[1,2]").unwrap();
    import::apply(&input, &output, None).unwrap();
    let first = std::fs::read(output.join("content/posts/page.json")).unwrap();
    import::apply(&input, &output, None).unwrap();
    assert_eq!(std::fs::read(output.join("content/posts/page.json")).unwrap(), first);
    std::fs::write(output.join("content/posts/page.json"), b"[]").unwrap();
    import::reapply(&output, None).unwrap().unwrap();
    assert_eq!(std::fs::read(output.join("content/posts/page.json")).unwrap(), first);
    assert_eq!(std::fs::read(output.join("content/unrelated.json")).unwrap(), b"[1,2]");
    let source_before = std::fs::read(output.join(".build-wp/import.json")).unwrap();
    let mut invalid = export();
    invalid["posts"][0]["type"] = json!("../../escape");
    write(&input, &invalid);
    assert!(import::apply(&input, &output, None).is_err());
    assert_eq!(std::fs::read(output.join("content/posts/page.json")).unwrap(), first);
    assert_eq!(std::fs::read(output.join(".build-wp/import.json")).unwrap(), source_before);
}

#[test]
fn accepts_legacy_empty_acf_and_terms_and_rejects_bad_contracts_types_duplicates_traversal() {
    let tmp = temp();
    let input = tmp.path().join("source.json");
    write(
        &input,
        &json!({"site": {"name": "Legacy"}, "posts": [{"id": 1, "type": "post", "post_title": "Original", "title": "Other", "url": "/old/", "parent_id": 0, "acf": [], "meta": []}]}),
    );
    let output = tmp.path().join("out");
    import::apply(&input, &output, None).unwrap();
    assert_eq!(read(&output.join("content/posts/post.json"))[0]["title"]["raw"], "Original");
    for (pointer, bad) in [
        ("/version", json!(2)),
        ("/format", json!("other")),
        ("/posts", json!({})),
        ("/posts/0/id", json!(-1)),
        ("/posts/0/post_title", json!([])),
        ("/posts/0/author", json!("2")),
        ("/posts/0/acf", json!("wrong")),
        ("/media/0/media_details/file", json!("../outside")),
        ("/media/0/media_details/file", json!("%2e%2e/a")),
        ("/media/0/source_url", json!("https://example.invalid/wp-content/uploads/../secret")),
        ("/types", json!({"../escape": {}})),
        ("/taxonomies", json!({"topic": {"rest_base": "title"}})),
    ] {
        let mut v = export();
        *v.pointer_mut(pointer).unwrap() = bad;
        write(&input, &v);
        assert!(import::preview(&input).is_err(), "accepted {pointer}");
    }
    let mut v = export();
    let p = v["posts"][0].clone();
    v["posts"].as_array_mut().unwrap().push(p);
    write(&input, &v);
    assert!(import::preview(&input).is_err());
    std::fs::write(&input, b"{not json").unwrap();
    assert!(import::preview(&input).is_err());
    std::fs::File::create(&input).unwrap().set_len(import::MAX_BYTES + 1).unwrap();
    assert!(import::preview(&input).is_err());
}

#[cfg(unix)]
#[test]
fn refuses_symlink_destinations_and_upload_sources_before_changing_content() {
    let tmp = temp();
    let input = tmp.path().join("source.json");
    write(&input, &export());
    let outside = tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let output = tmp.path().join("out");
    std::fs::create_dir(&output).unwrap();
    std::os::unix::fs::symlink(&outside, output.join("content")).unwrap();
    assert!(import::apply(&input, &output, None).is_err());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
}

fn credentials(url: String) -> admin_client::AdminCredentials {
    admin_client::AdminCredentials { base_url: url, email: "admin@example.invalid".into(), password: "fake-admin-password".into() }
}

/// Mock reads complete bounded headers AND body. No live WP/Mongo server and no external network.
fn server(replies: Vec<(&'static str, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let thread = std::thread::spawn(move || {
        let mut requests = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(12);
        for (headers, body) in replies {
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => std::thread::yield_now(),
                    Err(e) => panic!("mock accept: {e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            socket.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut request = Vec::new();
            let end;
            loop {
                let mut byte = [0];
                socket.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
                assert!(request.len() < 16384);
                if request.ends_with(b"\r\n\r\n") {
                    end = request.len();
                    break;
                }
            }
            let text = String::from_utf8_lossy(&request).to_string();
            let len =
                text.lines().find_map(|s| s.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
            assert!(len < 4096);
            request.resize(end + len, 0);
            socket.read_exact(&mut request[end..]).unwrap();
            requests.push(String::from_utf8(request).unwrap());
            write!(socket, "HTTP/1.1 {headers}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                .unwrap();
        }
        requests
    });
    (url, thread)
}

const LOGIN: &str = "200 OK\r\nSet-Cookie: bwp_session=fake-signed-session; Path=/; HttpOnly\r\nSet-Cookie: bwp_csrf=fakecsrf; Path=/";

#[test]
fn admin_lists_uses_cookies_csrf_and_sanitizes_password_hashes() {
    let (url, mock) = server(vec![
        ("200 OK", r#"{"needed":false}"#),
        (LOGIN, r#"{"csrfToken":"fakecsrf","user":{"name":"Admin"}}"#),
        ("200 OK", r#"{"items":[{"_id":"aaaaaaaaaaaaaaaaaaaaaaaa","name":"Writer","passwordHash":"fake-hash","tokenVersion":3}]}"#),
    ]);
    let result = admin_client::users(&credentials(url)).unwrap();
    assert_eq!(result["items"][0]["name"], "Writer");
    assert!(result["items"][0].get("passwordHash").is_none());
    let requests = mock.join().unwrap();
    assert!(requests[1].starts_with("POST /api/auth/login "));
    assert!(requests[2].contains("bwp_session=fake-signed-session"));
    let (url, mock) = server(vec![("200 OK", r#"{"needed":false}"#), (LOGIN, r#"{"csrfToken":"fakecsrf"}"#), ("200 OK", r#"{"deleted":true}"#)]);
    assert_eq!(admin_client::delete(&credentials(url), "aaaaaaaaaaaaaaaaaaaaaaaa").unwrap(), json!({"deleted": true}));
    let requests = mock.join().unwrap();
    assert!(requests[2].to_ascii_lowercase().contains("x-csrf-token: fakecsrf"));
}

#[test]
fn admin_setup_needed_bootstraps_first_admin_and_errors_redact_server_secrets() {
    let (url, mock) = server(vec![("200 OK", r#"{"needed":true}"#)]);
    assert_eq!(admin_client::users(&credentials(url)).unwrap(), json!({"setup_needed": true, "items": []}));
    mock.join().unwrap();
    let (url, mock) = server(vec![("200 OK", r#"{"needed":true}"#), (LOGIN, r#"{"user":{"name":"New admin","role":"admin"},"csrfToken":"fakecsrf"}"#)]);
    assert_eq!(admin_client::create(&credentials(url), "New admin", "new@example.invalid", "fake-new-password", "admin").unwrap()["role"], "admin");
    let requests = mock.join().unwrap();
    assert!(requests[1].starts_with("POST /api/admin/setup "));
    let (url, mock) = server(vec![("200 OK", r#"{"needed":false}"#), ("401 Unauthorized", r#"{"message":"fake-admin-password fake-cookie"}"#)]);
    let error = admin_client::users(&credentials(url)).unwrap_err();
    assert!(!format!("{error:?}").contains("fake-admin-password"));
    assert!(!format!("{error:?}").contains("fake-cookie"));
    mock.join().unwrap();
}

#[test]
fn admin_regular_create_redirects_and_secret_echoes_are_safe() {
    let (url, mock) = server(vec![
        ("200 OK", r#"{"needed":false}"#),
        (LOGIN, r#"{"csrfToken":"fakecsrf"}"#),
        ("201 Created", r#"{"name":"Writer","role":"editor","passwordHash":"fake-hash"}"#),
    ]);
    let created = admin_client::create(&credentials(url), "Writer", "writer@example.invalid", "fake-new-password", "editor").unwrap();
    assert_eq!(created["role"], "editor");
    assert!(created.get("passwordHash").is_none());
    let requests = mock.join().unwrap();
    assert!(requests[2].starts_with("POST /api/admin/users "));
    assert!(requests[2].to_ascii_lowercase().contains("x-csrf-token: fakecsrf"));
    let (url, mock) = server(vec![("302 Found\r\nLocation: https://example.invalid/do-not-follow", "")]);
    assert!(admin_client::users(&credentials(url)).is_err());
    assert_eq!(mock.join().unwrap().len(), 1);
    let (url, mock) =
        server(vec![("200 OK", r#"{"needed":false}"#), (LOGIN, r#"{"csrfToken":"fakecsrf"}"#), ("200 OK", r#"{"items":[{"name":"fake-signed-session"}]}"#)]);
    let error = admin_client::users(&credentials(url)).unwrap_err();
    assert!(!format!("{error:?}").contains("fake-signed-session"));
    mock.join().unwrap();
}

#[test]
fn admin_refuses_non_loopback_malformed_credentials_urls_and_redacts_debug() {
    for url in [
        "https://example.invalid",
        "http://192.168.1.1",
        "http://site.local",
        "http://127.0.0.1.evil.invalid",
        "http://localhost@evil.invalid",
        "http://localhost/../api",
        "http://[::1]:bad",
        "http://localhost?password=fake-admin-password",
    ] {
        let c = credentials(url.into());
        assert!(admin_client::users(&c).is_err(), "accepted {url}");
        assert!(!format!("{:?}", admin_client::users(&c).unwrap_err()).contains("fake-admin-password"));
    }
    assert!(!format!("{:?}", credentials("http://localhost".into())).contains("fake-admin-password"));
    let op = admin_client::PendingAdmin(admin_client::AdminOperation::Create {
        name: "N".into(),
        email: "n@example.invalid".into(),
        password: "fake-new-password".into(),
        role: "admin".into(),
    });
    assert!(!format!("{op:?}").contains("fake-new-password"));
    assert!(admin_client::delete(&credentials("http://127.0.0.1:0".into()), "../setup").is_err());
}
