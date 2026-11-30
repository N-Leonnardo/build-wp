use super::*;
use build_wp_engine::inbox::{Answer, RequestKind};
use build_wp_engine::registry::RuntimeTool;
use build_wp_engine::workspace::{PageSelection, WordPressSource, wordpress_page_path, wordpress_selected_paths};
use build_wp_engine::{Ctx, Effects, Requires, Toolset};

fn discovery() -> Value {
    json!({"site":"https://example.test/blog", "routes":[
        {"path":"/", "url":"https://example.test/blog/", "role":"page", "template":"front-page"},
        {"path":"/about/", "url":"https://example.test/blog/about/", "role":"page", "template":"page"},
        {"path":"/news/", "url":"https://example.test/blog/news/", "role":"page", "template":"home"},
        {"path":"/?page_id=7", "url":"https://example.test/blog/?page_id=7", "role":"page", "template":"page"},
        {"path":"/example-post/", "url":"https://example.test/blog/example-post/", "role":"example", "template":"single-post"}
    ], "templates":{"front-page":1,"page":2,"home":1,"single-post":1}, "limited":false})
}

fn workspace(dir: &Path) -> Workspace {
    let mut ws = Workspace::create(dir, "Site", "Rebuild WordPress", TargetRef::Website { url: "https://example.test/blog".into() }).unwrap();
    ws.set_person(|m| m.wordpress = Some(WordPressSource { root: "/synthetic/site".into(), ..Default::default() })).unwrap();
    ws.manifest.stack = kinds::WordPressKind::STACK.into();
    ws.save().unwrap();
    ws
}

#[test]
fn wordpress_selection_normalizes_urls_without_collapsing_queries_or_foreign_origins() {
    let site = "https://example.test/blog/";
    for (input, expected) in [
        (" /about/#team ", "/about"),
        ("https://EXAMPLE.test/blog/about/#team", "/about"),
        ("https://example.test/blog/", "/"),
        ("/?page_id=7#top", "/?page_id=7"),
    ] {
        assert_eq!(wordpress_page_path(site, input).as_deref(), Some(expected), "{input}");
    }
    for input in [
        "",
        "about",
        "//elsewhere.test/",
        "https://elsewhere.test/blog/",
        "https://example.test/blogger/",
        "https://example.test/outside/",
        "/../private",
        "/a\\b",
        "javascript:alert(1)",
    ] {
        assert!(wordpress_page_path(site, input).is_none(), "{input}");
    }
    let paths = wordpress_selected_paths(site, &discovery(), &["/about/".into(), "https://example.test/blog/about/#x".into()]).unwrap();
    assert_eq!(paths, ["/about"]);
    assert!(wordpress_selected_paths(site, &discovery(), &["/example-post/".into()]).is_err());
    assert!(wordpress_selected_paths(site, &discovery(), &["/?page_id=8".into()]).is_err());
}

#[test]
fn wordpress_filter_keeps_only_selected_pages_and_all_template_examples_not_home() {
    let routes = kinds::wordpress::filter_routes("https://example.test/blog", &discovery(), &["/about/".into()]).unwrap();
    let paths: Vec<_> = routes["routes"].as_array().unwrap().iter().map(|r| r["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["/about/", "/example-post/"]);
    assert_eq!(routes["templates"], json!({"page":1,"single-post":1}));
    assert_eq!(discovery()["routes"].as_array().unwrap().len(), 5, "discovery is not mutated");
    assert!(kinds::wordpress::filter_routes("https://example.test/blog", &discovery(), &[]).is_err());
}

#[derive(Clone)]
struct Fixture {
    app: PathBuf,
    calls: Arc<Mutex<Vec<String>>>,
}

fn fixture_tool(cx: &mut Ctx<'_>, _params: Value) -> Result<ToolOutput, ToolError> {
    let f = cx.session.ext.get::<Fixture>().unwrap();
    f.calls.lock().unwrap().push(cx.tool.into());
    match cx.tool {
        "wp_routes_list" => {
            write_json(&f.app.join(".build-wp/routes.json"), &discovery())?;
        }
        "wp_scaffold_write" => {
            // End the fixture here rather than starting any real browser or foreign build.
            return Err(ToolError::cancelled());
        }
        _ => {}
    }
    Ok(ToolOutput::Value(json!({})))
}

fn fixture(ws: &Workspace) -> (Worker, std::sync::mpsc::Receiver<RunEvent>, Arc<Mutex<Vec<String>>>) {
    let mut worker = super::super::tests::check_worker(ws, true);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut session = build_wp_engine::testing::session();
    session.ext.insert(Arc::new(Fixture { app: ws.app_dir(), calls: calls.clone() }));
    let tools = ["wp_root_check", "wp_inventory_build", "wp_core_map", "wp_routes_list", "wp_content_export", "wp_schema_build", "wp_scaffold_write"]
        .into_iter()
        .map(|id| RuntimeTool {
            id: id.into(),
            title: id.into(),
            summary: String::new(),
            beginner: String::new(),
            toolset: Toolset::Wordpress,
            effects: Effects::READ_ONLY,
            requires: Requires::Nothing,
            schema: json!({"type":"object"}),
            run: fixture_tool,
        })
        .collect();
    worker.engine = Engine::shared_with(session, Vec::new(), tools);
    let (tx, rx) = std::sync::mpsc::channel();
    worker.tx = tx;
    (worker, rx, calls)
}

fn next_approval(rx: &std::sync::mpsc::Receiver<RunEvent>) -> Request {
    loop {
        if let RunEvent::Ask(req) = rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            return req;
        }
    }
}

#[test]
fn wordpress_pipeline_pauses_before_scaffold_and_reads_the_file_after_human_approval() {
    let d = tempfile::tempdir().unwrap();
    let ws = workspace(d.path());
    let (mut worker, rx, calls) = fixture(&ws);
    let root = ws.root.clone();
    let app = ws.app_dir();
    // A prior selection must not be approved just by clicking a generic Allow button.
    write_json(&app.join(".build-wp/page-selection.json"), &json!({"version":1,"paths":["/"]})).unwrap();
    let handle = std::thread::spawn(move || {
        let mut ws = ws;
        let result = worker.study(&mut ws, &kinds::WordPressKind, true);
        (result, ws)
    });
    let request = next_approval(&rx);
    assert_eq!(request.kind, RequestKind::Approval);
    assert_eq!(request.action.as_deref(), Some("wp_pages_select"));
    assert!(!request.allow_text && request.choices.is_empty());
    let context: Value = serde_json::from_str(&request.detail).unwrap();
    assert_eq!(context["urls"].as_array().unwrap().len(), 4, "template examples aren't page choices");
    assert_eq!(Workspace::open(&root).unwrap().manifest.status, Status::NeedsYou);
    assert!(!app.join(".build-wp/page-selection.json").exists(), "fresh decision required");
    assert!(!app.join("client").exists());
    assert!(!calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write" || id == "wp_content_export"));
    assert_eq!(read_required_json(&app.join(".build-wp/discovered-routes.json")).unwrap(), discovery());
    write_json(&app.join(".build-wp/page-selection.json"), &json!({"version":1,"paths":["https://example.test/blog/about/"]})).unwrap();
    Inbox::new(root.join("inbox")).answer(&request.id, &Answer { allow: Some(true), always: true, ..Default::default() }).unwrap();
    let (result, ws) = handle.join().unwrap();
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled, "fixture stops at scaffold");
    assert!(calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write"));
    let source = Workspace::open(&root).unwrap().manifest.wordpress.unwrap();
    assert!(source.pages_approved);
    assert_eq!(source.selected_pages, ["/about"]);
    let filtered = read_required_json(&app.join(".build-wp/routes.json")).unwrap();
    assert_eq!(filtered["routes"].as_array().unwrap().len(), 2);
    assert_eq!(filtered["routes"][0]["path"], "/about/");
    assert!(ws.manifest.capture_deep.is_none(), "interrupted study cannot be reused");
}

#[test]
fn wordpress_pipeline_denial_empty_missing_or_bad_version_never_scaffolds() {
    for decision in ["deny", "empty", "missing", "version", "foreign"] {
        let d = tempfile::tempdir().unwrap();
        let ws = workspace(d.path());
        let root = ws.root.clone();
        let app = ws.app_dir();
        let (mut worker, rx, calls) = fixture(&ws);
        let handle = std::thread::spawn(move || {
            let mut ws = ws;
            worker.study(&mut ws, &kinds::WordPressKind, true)
        });
        let request = next_approval(&rx);
        let paths = if decision == "empty" {
            vec![]
        } else if decision == "foreign" {
            vec!["https://foreign.test/".to_string()]
        } else {
            vec!["/about/".to_string()]
        };
        if decision != "missing" {
            let selection = PageSelection { version: if decision == "version" { 2 } else { 1 }, paths };
            write_json(&app.join(".build-wp/page-selection.json"), &serde_json::to_value(selection).unwrap()).unwrap();
        }
        Inbox::new(root.join("inbox")).answer(&request.id, &Answer { allow: Some(decision != "deny"), ..Default::default() }).unwrap();
        assert!(handle.join().unwrap().is_err(), "{decision}");
        assert!(!calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write"), "{decision}");
        let source = Workspace::open(&root).unwrap().manifest.wordpress.unwrap();
        assert_eq!(source.pages_approved, decision == "empty", "approved-empty persists, never-approved stays false: {decision}");
        if decision == "empty" {
            assert!(source.selected_pages.is_empty());
        }
    }
}

#[test]
fn wordpress_resumed_pipeline_rechecks_discovery_before_any_build() {
    let d = tempfile::tempdir().unwrap();
    let mut ws = workspace(d.path());
    let root = ws.root.clone();
    let app = ws.app_dir();
    ws.set_person(|m| {
        let s = m.wordpress.as_mut().unwrap();
        s.pages_approved = true;
        s.selected_pages = vec!["/about/".into()];
    })
    .unwrap();
    let mut old = discovery();
    old["routes"].as_array_mut().unwrap().retain(|r| r["path"] != "/news/");
    write_json(&app.join(".build-wp/discovered-routes.json"), &old).unwrap();
    write_json(&app.join(".build-wp/page-selection.json"), &json!({"version":1,"paths":["/about/"]})).unwrap();
    write_json(&app.join(".build-wp/page-approval.json"), &kinds::wordpress::approval_receipt(&old, &["/about".into()])).unwrap();
    std::fs::create_dir_all(ws.capture_dir()).unwrap();
    ws.manifest.capture_deep = Some(true);
    ws.manifest.awaiting_check = true;
    ws.save().unwrap();
    let (mut worker, rx, calls) = fixture(&ws);
    let handle = std::thread::spawn(move || worker.reopen_target(&mut ws, &kinds::WordPressKind, true, true));
    let request = next_approval(&rx);
    assert!(!Workspace::open(&root).unwrap().manifest.wordpress.unwrap().pages_approved);
    Inbox::new(root.join("inbox")).answer(&request.id, &Answer { allow: Some(false), ..Default::default() }).unwrap();
    assert!(handle.join().unwrap().is_err());
    assert!(!calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write"));
}

#[test]
fn wordpress_pipeline_cancel_withdraws_request_without_approving_or_scaffolding() {
    let d = tempfile::tempdir().unwrap();
    let ws = workspace(d.path());
    let root = ws.root.clone();
    let (mut worker, rx, calls) = fixture(&ws);
    let cancel = worker.stop.clone();
    let handle = std::thread::spawn(move || {
        let mut ws = ws;
        worker.study(&mut ws, &kinds::WordPressKind, true)
    });
    next_approval(&rx);
    cancel.cancel();
    assert_eq!(handle.join().unwrap().unwrap_err().code, ErrorCode::Cancelled);
    assert!(Inbox::new(root.join("inbox")).pending().is_empty());
    assert!(!Workspace::open(&root).unwrap().manifest.wordpress.unwrap().pages_approved);
    assert!(!calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write"));
}

#[test]
fn wordpress_unchanged_discovery_reuses_only_an_actual_inbox_receipt() {
    for receipt in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let mut ws = workspace(d.path());
        ws.set_person(|m| {
            let source = m.wordpress.as_mut().unwrap();
            source.pages_approved = true;
            source.selected_pages = vec!["/about".into()];
        })
        .unwrap();
        write_json(&ws.app_dir().join(".build-wp/discovered-routes.json"), &discovery()).unwrap();
        write_json(&ws.app_dir().join(".build-wp/page-selection.json"), &json!({"version":1,"paths":["/about/"]})).unwrap();
        if receipt {
            write_json(&ws.app_dir().join(".build-wp/page-approval.json"), &kinds::wordpress::approval_receipt(&discovery(), &["/about".into()])).unwrap();
        }
        let root = ws.root.clone();
        let (mut worker, rx, calls) = fixture(&ws);
        let handle = std::thread::spawn(move || worker.reopen_target(&mut ws, &kinds::WordPressKind, false, true));
        if !receipt {
            let req = next_approval(&rx);
            Inbox::new(root.join("inbox")).answer(&req.id, &Answer { allow: Some(false), ..Default::default() }).unwrap();
        }
        assert!(handle.join().unwrap().is_err(), "fixture stops at scaffold or denial");
        assert_eq!(calls.lock().unwrap().iter().any(|id| id == "wp_scaffold_write"), receipt);
        assert!(!rx.try_iter().any(|e| matches!(e, RunEvent::Ask(_))), "no new approval when receipt is valid");
    }
}

#[test]
fn wordpress_direct_checks_refuse_unapproved_and_empty_without_starting_build_tools() {
    let d = tempfile::tempdir().unwrap();
    let mut ws = workspace(d.path());
    let worker = super::super::tests::check_worker(&ws, true);
    write_json(&ws.app_dir().join(".build-wp/discovered-routes.json"), &discovery()).unwrap();
    for approved in [false, true] {
        ws.set_person(|m| m.wordpress.as_mut().unwrap().pages_approved = approved).unwrap();
        assert!(worker.run_checks(&ws, &kinds::WordPressKind, 1).is_err());
        assert!(!ws.checks_dir().exists());
    }
}

#[test]
fn wordpress_briefs_and_check_inputs_do_not_add_an_unselected_homepage() {
    let d = tempfile::tempdir().unwrap();
    let mut ws = workspace(d.path());
    let app = ws.app_dir();
    ws.set_person(|m| {
        let s = m.wordpress.as_mut().unwrap();
        s.selected_pages = vec!["/about".into()];
        s.pages_approved = true;
    })
    .unwrap();
    write_json(&app.join(".build-wp/discovered-routes.json"), &discovery()).unwrap();
    write_json(&app.join(".build-wp/page-selection.json"), &json!({"version":1,"paths":["/about/"]})).unwrap();
    write_json(&app.join(".build-wp/page-approval.json"), &kinds::wordpress::approval_receipt(&discovery(), &["/about".into()])).unwrap();
    // Include a stale homepage capture: it must not leak into brief or visual-check inputs.
    write_json(
        &ws.capture_dir().join("routes.json"),
        &json!([
            {"path":"/","slug":"front-page","url":"https://example.test/blog/"},
            {"path":"/about/","slug":"about","url":"https://example.test/blog/about/"}
        ]),
    )
    .unwrap();
    let selected = kinds::wordpress::selected_routes(&ws).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0]["path"], "/about/");
    let brief = kinds::WordPressKind
        .brief_sections(&BriefCx { ws: &ws, deep: true, ghidra: false, editor: None, assets: false, image_model: None, sees_pictures: true })
        .join("\n");
    assert!(!brief.contains("/ (capture/)"));
    assert!(!brief.contains("capture/routes/front-page/"));
    assert!(brief.contains("/about/ (capture/routes/about/)"));
    assert!(!brief.contains("Port the CSS"));
    assert!(brief.contains("ADMIN_TEMPLATE.md") && brief.contains("Tailwind") && brief.contains("role checks"));
}
