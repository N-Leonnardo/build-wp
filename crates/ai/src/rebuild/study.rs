//! Study: look at the target before the first build (capture a website, triage a program, start
//! Ghidra's analysis in Deep mode) and write the notes the builder reads.

use super::*;

/// An Electron program is the Chromium and Node runtime, and analysing that takes hours: the app's
/// own logic is the JavaScript in `resources/app.asar` beside it, which the study maps (#947).
pub(super) fn is_electron_runtime(program: &Path) -> bool {
    program.parent().is_some_and(|dir| dir.join("resources/app.asar").is_file())
}

/// The program a later run reopens for its builder: the one the study looked at, in Deep mode on a
/// local target, when it is still there. None otherwise (Clean room never opens the original).
pub(super) fn program_to_reopen(target: &TargetRef, kind: &dyn TargetKind, deep: bool) -> Option<PathBuf> {
    // Clean room is decided first: locating the program reads the original's folder.
    if !deep {
        return None;
    }
    let TargetRef::Local { path } = target else { return None };
    let program = locate(path, kind.studies_folder()).0;
    program.exists().then_some(program)
}

/// The builder's tools run on another computer: a coding agent over SSH starts its own tool
/// server there. An API builder over SSH (a tunnelled model) still calls tools in this process.
pub(super) fn tools_run_remotely(over_ssh: bool, api_loop: bool) -> bool {
    over_ssh && !api_loop
}

impl Worker {
    /// A run after the first skips the study, so its session has nothing open and the builder's
    /// first `native_*` calls said "Nothing is open yet" (#1421). Open what the study looked at, so
    /// the builder's tool server gets it. A failure only says why: the builder can still open it.
    /// `remote`: the builder's tools run on another computer ([`tools_run_remotely`]), whose tool
    /// server isn't handed this computer's targets, so opening (and hashing) it here helps nothing.
    /// `deep`: this run's mode, the same read that decided its capture is usable.
    pub(super) fn reopen_target(&mut self, ws: &mut Workspace, kind: &dyn TargetKind, remote: bool, deep: bool) -> Result<(), ToolError> {
        validate_wordpress_kind(ws, kind)?;
        if kind.id() == kinds::WordPressKind::ID && ws.manifest.wordpress.is_none() {
            return Err(ToolError::invalid("Set the WordPress source folder before discovering and approving pages."));
        }
        // Even a resumed/only-check run must rediscover and pass the page gate. Kept builder
        // history and capture_deep are not evidence of human page approval.
        if ws.manifest.wordpress.is_some() {
            return self.study(ws, kind, deep);
        }
        if remote {
            return Ok(());
        }
        // Nothing to look for when something is open already.
        if !self.engine.session().shared_targets().is_empty() {
            return Ok(());
        }
        let Some(program) = program_to_reopen(&ws.manifest.target, kind, deep) else { return Ok(()) };
        if let Err(e) = self.call("core_target_open", json!({"path": program.display().to_string()})) {
            if e.code == ErrorCode::Cancelled {
                return Err(e);
            }
            self.step(ws, Step::Build, Status::Building, &format!("Couldn't open {} again for the builder: {}", program.display(), e.message))?;
        }
        Ok(())
    }

    /// Look at the target before the first build. `deep` is this run's mode, fixed at its start:
    /// the notes and the capture's recorded mode both come from it.
    pub(super) fn study(&mut self, ws: &mut Workspace, kind: &dyn TargetKind, deep: bool) -> Result<(), ToolError> {
        validate_wordpress_kind(ws, kind)?;
        if kind.id() == kinds::WordPressKind::ID && ws.manifest.wordpress.is_none() {
            return Err(ToolError::invalid("Set the WordPress source folder before discovering and approving pages."));
        }
        // The capture about to be written belongs to this run's mode. Clear the old record first:
        // a study that fails partway must not leave a capture a later run trusts.
        ws.manifest.capture_deep = None;
        ws.save()?;
        if !deep {
            remove_deep_only(&ws.capture_dir())?;
        }
        match ws.manifest.target.clone() {
            TargetRef::Website { url } if ws.manifest.wordpress.is_some() => {
                let wp = ws.manifest.wordpress.clone().ok_or_else(|| ToolError::invalid("No WordPress source."))?;
                let widths = self.engine.session().settings.build.widths();
                self.study_wordpress(ws, &url, &wp, &widths)?;
                // Deep runtime notes must also stay within the approved pages.
                if deep {
                    let start = kinds::wordpress::selected_routes(ws)?.first().and_then(|r| r.get("url")).and_then(Value::as_str).map(str::to_string);
                    if let Some(start) = start {
                        self.how_it_works(ws, &start)?;
                    }
                }
            }
            TargetRef::Website { url } => {
                self.step(ws, Step::Study, Status::Inspecting, &format!("Opening {url} in a private browser…"))?;
                self.call("web_site_open", json!({"url": url}))?;
                self.step(ws, Step::Study, Status::Inspecting, "Photographing the page and reading its layout…")?;
                let capture = ws.capture_dir();
                if capture.exists() {
                    let _ = std::fs::remove_dir_all(&capture);
                }
                // The widths the check compares at, so every picture has its pair.
                let widths = self.engine.session().settings.build.widths();
                self.call("web_site_capture", json!({"output_directory": capture.display().to_string(), "widths": widths, "noise_pass": true}))?;
                // Menus, pop-ups and tabs, one at a time, on a computer and on a phone (where a menu
                // button often replaces the navigation); a page without them (or a failure) is fine.
                self.step(ws, Step::Study, Status::Inspecting, "Opening its menus, pop-ups and tabs…")?;
                let mut views = vec![(kinds::website::STATES_DIR.to_string(), widths.first().copied().unwrap_or(1440))];
                views.extend(kinds::website::phone_width(&widths).map(|w| (kinds::website::phone_states_dir(w), w)));
                for (dir, width) in views {
                    let states = capture.join(dir);
                    if let Err(e) = self.call("web_page_states_capture", json!({"output_directory": states.display().to_string(), "width": width})) {
                        self.step(ws, Step::Study, Status::Inspecting, &format!("Couldn't open its menus and pop-ups at {width} px: {}", e.message))?;
                    }
                }
                self.capture_routes(ws, &url, &widths)?;
                if deep {
                    self.how_it_works(ws, &url)?;
                }
            }
            TargetRef::Local { path } if !deep => self.study_from_outside(ws, &path)?,
            TargetRef::Local { path } => {
                self.step(ws, Step::Study, Status::Inspecting, "Looking inside it (nothing is run)…")?;
                let (program, folder) = locate(&path, kind.studies_folder());
                let mut notes = format!("# What we found in {}\n\n", path.display());
                if program != path {
                    notes.push_str(&format!("{} starts {}, so that's what we looked at.\n\n", path.display(), program.display()));
                }
                match self.call("core_target_triage", json!({"path": program.display().to_string()})) {
                    Ok(out) => notes.push_str(&describe(&out)),
                    Err(e) => notes.push_str(&format!("A first look failed: {}\n", e.message)),
                }
                if !program.is_file() && deep {
                    self.step(
                        ws,
                        Step::Study,
                        Status::Inspecting,
                        "Couldn't find the program to decompile, so Ghidra can't be used. Pick the game's or app's main folder or its program.",
                    )?;
                    notes.push_str(&format!("\n## Ghidra\n\nNo program was found in {}, so Ghidra couldn't be used.\n", path.display()));
                }
                if let Some(done) = self.prepare_ghidra(&program) {
                    // Deep mode always waits for Ghidra: the builder then decompiles with it straight away.
                    let started = std::time::Instant::now();
                    // One line: the app's progress card shows how long it has been going.
                    self.step(ws, Step::Study, Status::Inspecting, "Ghidra is analysing the program (only the first time; a big game takes a while)…")?;
                    let result = loop {
                        match done.recv_timeout(Duration::from_secs(30)) {
                            Ok(r) => break r,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => self.stop.check()?,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Err("the analysis stopped unexpectedly".into()),
                        }
                    };
                    notes.push_str(&match result {
                        Ok(()) => format!(
                            "\n## Ghidra\n\nDeep mode: Ghidra has analysed {} ({} min), so decompiling it is quick.\n",
                            program.display(),
                            started.elapsed().as_secs() / 60
                        ),
                        Err(e) => format!("\n## Ghidra\n\nGhidra couldn't analyse {} ({e}), so decompiling uses the built-in decompiler.\n", program.display()),
                    });
                }
                if let Some(f) = folder {
                    self.step(ws, Step::Study, Status::Inspecting, "Listing its maps, pictures, models and sounds…")?;
                    if let Some(found) = game::detect(&f) {
                        notes.push_str(&format!("\n## Made with {}\n\nThe giveaway: {}.", found.label(), found.clue));
                        if let Some(n) = &found.note {
                            notes.push_str(&format!(" {n}"));
                        }
                        notes.push('\n');
                    }
                    notes.push_str(&inventory(&f));
                }
                // A program's app.asar or package.json sits beside it, so look in its folder too.
                let js_root = if program.is_file() { program.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf) } else { None };
                let packaged = |root: &Path| root.join("resources/app.asar").exists() || root.join("package.json").exists();
                let js_input =
                    if path.extension().is_some_and(|e| e == "asar") || packaged(&path) { Some(path.clone()) } else { js_root.filter(|r| packaged(r)) };
                if let Some(input) = js_input
                    && let Ok(out) = self.call("js_app_map", json!({"input_path": input.display().to_string(), "limit": 50}))
                {
                    notes.push_str("\n## JavaScript application\n\n");
                    notes.push_str(&describe(&out));
                }
                let capture = ws.capture_dir();
                std::fs::create_dir_all(&capture).map_err(|e| ToolError::io(capture.display(), e))?;
                let runtime = self.engine.session().settings.runtime_study;
                let mut console = false;
                if runtime && program.is_file() && kinds::runs::is_console(&program) {
                    // A console program draws no window: run it with each input instead.
                    self.step(ws, Step::Study, Status::Inspecting, "Running it with a few inputs to see what it prints…")?;
                    if let Some(section) = self.capture_runs(&program, &capture)? {
                        notes.push_str(&section);
                        console = true;
                    }
                }
                if !console && runtime && program.is_file() && is_program(&program) {
                    notes.push_str(&self.picture_window(ws, &program, &capture)?);
                }
                build_wp_engine::project::write_atomic(&capture.join("README.md"), notes.as_bytes())?;
            }
            TargetRef::None => {
                let capture = ws.capture_dir();
                std::fs::create_dir_all(&capture).map_err(|e| ToolError::io(capture.display(), e))?;
                build_wp_engine::project::write_atomic(&capture.join("README.md"), b"# No target\n\nBuild from the request alone.\n")?;
            }
        }
        ws.manifest.capture_deep = Some(deep);
        ws.save()?;
        Ok(())
    }

    /// Deep mode: how the site works, not only how it looks, into capture/how-it-works.md: what its
    /// JavaScript is made of (with readable sources where its maps allow) and ten seconds of what the
    /// start page does (requests, console, WebSocket messages). A part that fails is said, not fatal.
    fn how_it_works(&mut self, ws: &mut Workspace, url: &str) -> Result<(), ToolError> {
        self.step(ws, Step::Study, Status::Inspecting, "Reading its JavaScript and watching what it does…")?;
        // The routes left the browser on another page; these look at the start page.
        let _ = self.call("web_site_open", json!({"url": url}));
        let mut notes = String::from("# How it works\n\nDeep mode: what the site's JavaScript is made of and what its start page did while we watched.\n");
        let looks = [
            ("Its JavaScript", "web_page_js_analyze", json!({"load_source_maps": true})),
            ("Ten seconds of it", "web_page_watch", json!({"watch_ms": 10_000, "with_websocket_outlines": true})),
        ];
        for (title, tool, params) in looks {
            notes.push_str(&format!("\n## {title}\n\n"));
            notes.push_str(&match self.call(tool, params) {
                Ok(out) => describe(&out),
                Err(e) => format!("{tool} didn't work: {}\n", e.message),
            });
        }
        build_wp_engine::project::write_atomic(&ws.capture_dir().join(HOW_IT_WORKS), notes.as_bytes())
    }

    /// Clean room: nothing inside the original is read (no files, folder or code). When Settings
    /// allows running it and the person picked the program itself, it is started once and its
    /// window pictured, as anyone could see it.
    fn study_from_outside(&mut self, ws: &mut Workspace, path: &Path) -> Result<(), ToolError> {
        self.step(ws, Step::Study, Status::Inspecting, "Clean room: nothing inside it is read…")?;
        let capture = ws.capture_dir();
        std::fs::create_dir_all(&capture).map_err(|e| ToolError::io(capture.display(), e))?;
        let mut notes = format!(
            "# Clean room\n\nNothing inside {} was read: its files, its folder and its code stay closed, and the tools that look inside are off. Build from the person's request and description and the pictures in reference/, and ask them with core_person_ask when something isn't clear.\n",
            path.display()
        );
        let runtime = self.engine.session().settings.runtime_study;
        if runtime && path.is_file() && is_program(path) {
            notes.push_str(&self.picture_window(ws, path, &capture)?);
        }
        build_wp_engine::project::write_atomic(&capture.join("README.md"), notes.as_bytes())
    }

    /// Runtime study (Settings): start the program once and picture its window into capture/, for
    /// the notes.
    fn picture_window(&mut self, ws: &mut Workspace, program: &Path, capture: &Path) -> Result<String, ToolError> {
        self.step(ws, Step::Study, Status::Inspecting, "Starting it for a moment to picture its window…")?;
        let shot = capture.join("window.png");
        let tree = capture.join("ui-tree.json");
        let params =
            json!({"program": program.display().to_string(), "wait_secs": 15, "output": shot.display().to_string(), "ui_tree": tree.display().to_string()});
        let picture = "capture/window.png is a picture of its window 15 seconds after it started: match its layout, colours and proportions.\n";
        let mut notes = String::from("\n## How it looks running\n\n");
        notes.push_str(&match self.call("native_window_capture", params) {
            Ok(_) if tree.is_file() => format!(
                "{picture}capture/ui-tree.json lists the controls in its windows at that moment, in order (role, title, identifier, value, position and size in pixels): use it for the names, order and placement of its menus, buttons and fields.\n"
            ),
            Ok(_) => picture.to_string(),
            Err(e) => format!("Starting it for a picture didn't work ({}), so there's no picture of it running.\n", e.message),
        });
        Ok(notes)
    }

    /// The site's other pages (up to `build.max_pages` same-site pages: links from the start
    /// page, then links from those pages while there's room), each captured into
    /// capture/routes/<name>/ and listed in capture/routes.json. A page that can't be captured is
    /// left out; it never stops the study.
    fn capture_routes(&mut self, ws: &mut Workspace, start: &str, widths: &[u32]) -> Result<(), ToolError> {
        let capture = ws.capture_dir();
        let read = |dir: &Path| std::fs::read(dir.join("capture.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let found = read(&capture).unwrap_or(Value::Null);
        let max = self.engine.session().settings.build.max_pages.min(kinds::website::MAX_ROUTES);
        let picked = kinds::website::pick_routes(&found, start, max);
        let mut kept = self.capture_pages(ws, &picked, widths)?.0;
        // One level deeper: pages linked from the ones just captured, while there's room.
        if kept.len() < max && !kept.is_empty() {
            let captures: Vec<Value> = kept.iter().filter_map(|r| read(&capture.join("routes").join(&r.slug))).collect();
            let deeper = kinds::website::pick_deeper_routes(&captures, start, &kept, max - kept.len());
            kept.extend(self.capture_pages(ws, &deeper, widths)?.0);
        }
        if !kept.is_empty() {
            let json = serde_json::to_vec_pretty(&kept).map_err(|e| ToolError::internal(e.to_string()))?;
            build_wp_engine::project::write_atomic(&capture.join(kinds::website::ROUTES_FILE), &json)?;
        }
        Ok(())
    }

    /// A WordPress site: check its folder, list and map its files, find every page and the example
    /// posts, export what the examples need, and write the React + Node + MongoDB skeleton into
    /// app/ (the WordPress tools). Then photograph every page (compared with the build) and each
    /// example post (the model for its template). A part that fails after the skeleton is said in
    /// the feed and the study goes on.
    fn study_wordpress(&mut self, ws: &mut Workspace, url: &str, wp: &build_wp_engine::workspace::WordPressSource, widths: &[u32]) -> Result<(), ToolError> {
        let app = build_wp_engine::workspace::absolute(&ws.app_dir());
        std::fs::create_dir_all(&app).map_err(|e| ToolError::io(app.display(), e))?;
        let output = app.display().to_string();
        let root = wp.root.clone();
        self.step(ws, Step::Study, Status::Inspecting, "Checking the WordPress folder…")?;
        self.call("wp_root_check", json!({"root": root}))?;
        self.step(ws, Step::Study, Status::Inspecting, "Listing every file of the WordPress site…")?;
        self.call("wp_inventory_build", json!({"root": root, "output": output}))?;
        self.step(ws, Step::Study, Status::Inspecting, "Reading what its theme and plugins add…")?;
        self.call("wp_core_map", json!({"root": root, "output": output}))?;
        self.step(ws, Step::Study, Status::Inspecting, "Finding every page, and the example posts…")?;
        // The discovery tool defaults to 500. Grow that bound rather than approving a silent
        // first slice of a larger site; an oversized site stops explicitly, never builds a slice.
        let routes_path = app.join(".build-wp/routes.json");
        let mut max_pages = 500usize;
        let listed = loop {
            let listed = self.call("wp_routes_list", json!({"url": url, "output": output, "example_posts": wp.examples, "max_pages":max_pages}))?;
            let discovered = read_required_json(&routes_path)?;
            if discovered.get("limited").and_then(Value::as_bool) != Some(true) {
                break listed;
            }
            if max_pages >= 32_000 {
                write_json(&app.join(".build-wp").join(build_wp_engine::workspace::DISCOVERED_ROUTES_FILE), &discovered)?;
                return Err(ToolError::new(
                    ErrorCode::OverLimit,
                    "WordPress page discovery is incomplete at 32,000 pages. No pages were approved or scaffolded.",
                ));
            }
            max_pages = max_pages.saturating_mul(2);
            self.step(ws, Step::Study, Status::Inspecting, "The site has more pages; continuing discovery before page approval…")?;
        };
        for w in listed.to_json().pointer("/result/warnings").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            self.step(ws, Step::Study, Status::Inspecting, w)?;
        }
        // Discovery may fetch HTML, but no page components, screenshots or AI work may precede
        // this gate. Preserve the full discovery separately; scaffold consumes only the filter.
        let discovered = read_required_json(&routes_path)?;
        if kinds::wordpress::page_urls(&discovered).is_empty() {
            let failed = discovered.get("failed").and_then(Value::as_array).map_or(0, Vec::len);
            return Err(ToolError::new(ErrorCode::NotFound, format!("No pages were found at {url}, so there's nothing to choose from yet.")).with_remediation(
                if failed > 0 {
                    format!("{failed} page address(es) couldn't be read. Make sure the site is running in Local and {url} opens in a browser, then carry on the build.")
                } else {
                    format!("Make sure the site is running in Local, {url} opens in a browser and its pages are published (not drafts), then carry on the build.")
                },
            ));
        }
        let discovered_path = app.join(".build-wp").join(build_wp_engine::workspace::DISCOVERED_ROUTES_FILE);
        let previous = kinds::website::read_json(&discovered_path);
        write_json(&discovered_path, &discovered)?;
        let paths = self.approve_wordpress_pages(ws, url, &discovered, previous.as_ref())?;
        let routes = kinds::wordpress::filter_routes(url, &discovered, &paths)?;
        write_json(&routes_path, &routes)?;

        // Replace any earlier capture, including an unselected homepage from a legacy run.
        let capture = ws.capture_dir();
        if capture.exists() {
            std::fs::remove_dir_all(&capture).map_err(|e| ToolError::io(capture.display(), e))?;
        }
        std::fs::create_dir_all(&capture).map_err(|e| ToolError::io(capture.display(), e))?;
        build_wp_engine::project::write_atomic(&capture.join("README.md"),
            b"# Approved WordPress pages\n\nOnly the approved pages in app/.build-wp/page-selection.json are in scope. Each page, including / only when selected, has its own capture/routes/<slug>/ folder. There is no implicit start-page capture at capture/. Example posts under capture/examples/ are reusable template inputs, not extra selected pages.\n")?;
        self.step(ws, Step::Study, Status::Inspecting, "Copying the example posts, menus and settings…")?;
        if let Err(e) = self.call("wp_content_export", json!({"url": url, "output": output, "root": root})) {
            if e.code == ErrorCode::Cancelled {
                return Err(e);
            }
            self.step(ws, Step::Study, Status::Inspecting, &format!("Couldn't copy the content: {}", e.message))?;
        } else if let Err(e) = self.call("wp_schema_build", json!({"output": output, "root": root})) {
            if e.code == ErrorCode::Cancelled {
                return Err(e);
            }
            self.step(ws, Step::Study, Status::Inspecting, &format!("Couldn't describe the content for the admin portal: {}", e.message))?;
        }
        // An explicit plugin export is authoritative over the example-only REST snapshot.
        if app.join(".build-wp/import.json").is_file() {
            self.step(ws, Step::Study, Status::Inspecting, "Restoring the imported WordPress content and ACF fields…")?;
            self.call("wp_import_reapply", json!({"output": output, "root": root}))?;
        }
        self.step(ws, Step::Study, Status::Inspecting, "Writing the React, Node and MongoDB skeleton…")?;
        // Revalidate the durable choice immediately before writing page components, not just
        // before potentially slow export/schema calls.
        kinds::wordpress::approved_paths(ws, &discovered)?;
        write_json(&routes_path, &routes)?;
        self.call("wp_scaffold_write", json!({"output": output}))?;
        // The site's own title names the project, unless the person renamed it.
        let title = kinds::website::read_json(&app.join("content").join("site.json"))
            .and_then(|v| v.get("name").and_then(Value::as_str).map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty());
        if let Some(title) = title
            && ws.manifest.name == project::wordpress_name(std::path::Path::new(&wp.root), &ws.manifest.target)
            && let Err(e) = ws.rename(&title)
        {
            log::warn!("couldn't name the project {title:?}: {}", e.message);
        }
        kinds::wordpress::approved_paths(ws, &discovered)?;
        // Scaffold tools must not expand the approved route input. Keep the builder's on-disk
        // scope explicit even if another tool rewrites route metadata while scaffolding.
        write_json(&routes_path, &routes)?;

        // The pages (compared with the build) and the example posts (models for their templates).
        let slug = |path: &str| -> String {
            let s: String = path.trim_matches('/').chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
            let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
            if s.is_empty() { "front-page".into() } else { s }
        };
        let mut pages = Vec::new();
        let mut listings = Vec::new();
        let mut examples = Vec::new();
        let mut slugs = HashSet::new();
        for r in routes.get("routes").and_then(Value::as_array).into_iter().flatten() {
            let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            let (path, page_url) = (s("path"), s("url"));
            if page_url.is_empty() {
                continue;
            }
            let template = s("template");
            let base_slug = slug(&path);
            let mut route_slug = base_slug.clone();
            let mut suffix = 2usize;
            while !slugs.insert(route_slug.clone()) {
                route_slug = format!("{base_slug}-{suffix}");
                suffix = suffix.saturating_add(1);
            }
            if kinds::wordpress::is_listing(&template) {
                listings.push(kinds::website::Route { slug: route_slug.clone(), path: path.clone(), url: page_url.clone() });
            }
            let route = kinds::website::Route { slug: route_slug, path, url: page_url };
            if s("role") == "example" { examples.push((route, template)) } else { pages.push(route) }
        }
        // A page that lists posts is photographed too, but not compared: its posts come from the
        // database, which the static preview doesn't have.
        let (captured, failed) = self.capture_pages(ws, &pages, widths)?;
        // A page that can't be photographed doesn't stop the study: it's recorded with the
        // reason, left out of this build, and can be fixed and retried later.
        let skipped_path = capture.join(SKIPPED_PAGES_FILE);
        if failed.is_empty() {
            let _ = std::fs::remove_file(&skipped_path);
        } else {
            write_json(&skipped_path, &json!({
                "note": "These approved pages couldn't be photographed, so this build leaves them out. Fix the cause (see each reason), then run the study again (Retry / continue the project) to add them.",
                "pages": failed.iter().map(|f| json!({"path": f.route.path, "url": f.route.url, "reason": f.reason, "what_to_do": f.hint})).collect::<Vec<_>>(),
            }))?;
            let list = failed.iter().take(10).map(|f| format!("{} ({})", f.route.path, f.reason)).collect::<Vec<_>>().join("; ");
            let more = if failed.len() > 10 { format!(" and {} more", failed.len() - 10) } else { String::new() };
            self.step(
                ws,
                Step::Study,
                Status::Inspecting,
                &format!(
                    "{} of {} approved pages couldn't be photographed and were set aside to solve later: {list}{more}. The build goes on with the other {}. The list, with what to do for each, is in capture/{SKIPPED_PAGES_FILE}; run the study again once they're fixed.",
                    failed.len(),
                    pages.len(),
                    captured.len(),
                ),
            )?;
            let readme = capture.join("README.md");
            let mut text = std::fs::read_to_string(&readme).unwrap_or_default();
            text.push_str(&format!(
                "\n## Pages set aside\n\n{} approved page(s) couldn't be photographed and are listed in {SKIPPED_PAGES_FILE}. Don't build or guess them; the person will fix them and retry the study.\n",
                failed.len()
            ));
            build_wp_engine::project::write_atomic(&readme, text.as_bytes())?;
        }
        if captured.is_empty() && !pages.is_empty() {
            return Err(ToolError::new(
                ErrorCode::ProgramFailed,
                format!("None of the {} approved pages could be photographed, so there's nothing to build from yet.", pages.len()),
            )
            .with_remediation(format!(
                "The first one failed because: {}. {} Then retry.",
                failed.first().map(|f| f.reason.as_str()).unwrap_or("unknown"),
                failed.first().map(|f| f.hint.as_str()).unwrap_or("")
            )));
        }
        let kept: Vec<_> = captured.into_iter().filter(|r| !listings.contains(r)).collect();
        write_json(&capture.join("listings.json"), &serde_json::to_value(&listings).map_err(|e| ToolError::internal(e.to_string()))?)?;
        let capture = ws.capture_dir();
        if !kept.is_empty() {
            let json = serde_json::to_vec_pretty(&kept).map_err(|e| ToolError::internal(e.to_string()))?;
            build_wp_engine::project::write_atomic(&capture.join(kinds::website::ROUTES_FILE), &json)?;
        }
        if !examples.is_empty() {
            let dir = capture.join(kinds::wordpress::EXAMPLES_DIR);
            std::fs::create_dir_all(&dir).map_err(|e| ToolError::io(dir.display(), e))?;
            let mut listed = Vec::new();
            for (i, (r, template)) in examples.iter().enumerate() {
                self.step(ws, Step::Study, Status::Inspecting, &format!("Photographing the example posts ({} of {}): {}…", i + 1, examples.len(), r.path))?;
                let got = self.call("web_site_open", json!({"url": r.url})).and_then(|_| {
                    self.call("web_site_capture", json!({"output_directory": dir.join(&r.slug).display().to_string(), "include_html": false, "widths": widths}))
                });
                match got {
                    Ok(_) => listed.push(json!({"url": r.url, "path": r.path, "slug": r.slug, "template": template})),
                    Err(e) if e.code == ErrorCode::Cancelled => return Err(e),
                    Err(e) => self.step(ws, Step::Study, Status::Inspecting, &format!("Couldn't photograph {}: {}", r.path, e.message))?,
                }
            }
            let json = serde_json::to_vec_pretty(&listed).map_err(|e| ToolError::internal(e.to_string()))?;
            build_wp_engine::project::write_atomic(&dir.join("examples.json"), &json)?;
        }
        Ok(())
    }

    fn approve_wordpress_pages(&mut self, ws: &mut Workspace, url: &str, discovered: &Value, previous: Option<&Value>) -> Result<Vec<String>, ToolError> {
        use build_wp_engine::inbox::RequestKind;
        use build_wp_engine::workspace::{PAGE_SELECTION_FILE, PageSelection, wordpress_selected_paths};
        let source = ws.manifest.wordpress.as_ref().ok_or_else(|| ToolError::invalid("No WordPress source."))?;
        // A separate receipt is written only after an affirmative inbox answer, never by the
        // selection tool. A crash between saving choices and answering cannot bypass the gate.
        let receipt_path = ws.app_dir().join(".build-wp/page-approval.json");
        let same_discovery = previous.is_some_and(|old| {
            kinds::wordpress::page_urls(old) == kinds::wordpress::page_urls(discovered)
                && old.get("limited") == discovered.get("limited")
                && old.get("failed") == discovered.get("failed")
        });
        if source.pages_approved && same_discovery && kinds::wordpress::approval_received(ws, discovered) {
            // Even an approved-empty decision is explicit, never shorthand for all pages.
            return kinds::wordpress::approved_paths(ws, discovered);
        }
        ws.set_person(|m| {
            if let Some(source) = &mut m.wordpress {
                source.pages_approved = false;
            }
        })?;
        match std::fs::remove_file(&receipt_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(ToolError::io(receipt_path.display(), e)),
        }
        self.step(ws, Step::Study, Status::NeedsYou, "Choose and approve the page URLs before building…")?;
        let selection_file = ws.app_dir().join(".build-wp").join(PAGE_SELECTION_FILE);
        // An ordinary Allow button must not accidentally approve a file from an older request.
        match std::fs::remove_file(&selection_file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(ToolError::io(selection_file.display(), e)),
        }
        let detail = serde_json::to_string(&json!({
            "version": 1,
            "action": "wp_pages_select",
            "site": url,
            "routes": kinds::wordpress::page_urls(discovered),
            "paths": kinds::wordpress::page_urls(discovered).iter().filter_map(|r| r.get("path")).collect::<Vec<_>>(),
            "urls": kinds::wordpress::page_urls(discovered).iter().filter_map(|r| r.get("url")).collect::<Vec<_>>(),
            "selection_file": selection_file,
            "discovered_routes_file": ws.app_dir().join(".build-wp").join(build_wp_engine::workspace::DISCOVERED_ROUTES_FILE),
            "selected_paths": ws.manifest.wordpress.as_ref().map(|s| &s.selected_pages),
            "limited": discovered.get("limited").and_then(Value::as_bool).unwrap_or(false),
            "failed": discovered.get("failed"),
            "warnings": discovered.get("warnings"),
            "instructions": "Save {version:1,paths:[...]} with wp_pages_select before answering allow:true. Empty selection is saved but cannot build."
        }))
        .map_err(|e| ToolError::internal(e.to_string()))?;
        let id = self.inbox.post(RequestKind::Approval, "Choose the WordPress pages to rebuild", &detail, Vec::new(), false, Some("wp_pages_select".into()))?;
        self.relay_inbox();
        let answer = self.inbox.wait(&id, Duration::from_secs(24 * 60 * 60), &|| self.stop.is_cancelled());
        self.stop.check()?;
        let answer = answer.ok_or_else(|| ToolError::new(ErrorCode::TimedOut, "Page approval expired. Resume to choose the pages again."))?;
        if answer.allow != Some(true) {
            ws.set_person(|m| {
                if let Some(source) = &mut m.wordpress {
                    source.pages_approved = false;
                }
            })?;
            return Err(ToolError::new(ErrorCode::NoPermission, "The WordPress page selection wasn't approved. Nothing was scaffolded."));
        }
        // Read after wait: ws is deliberately stale while the selection tool writes the file.
        let selection: PageSelection =
            serde_json::from_value(read_required_json(&selection_file)?).map_err(|e| ToolError::invalid(format!("The page selection is unreadable: {e}")))?;
        if selection.version != 1 {
            return Err(ToolError::invalid("Unsupported page-selection version. Select the pages again."));
        }
        let paths = wordpress_selected_paths(url, discovered, &selection.paths)?;
        write_json(&receipt_path, &kinds::wordpress::approval_receipt(discovered, &paths))?;
        ws.set_person(|m| {
            if let Some(source) = &mut m.wordpress {
                source.selected_pages.clone_from(&paths);
                source.pages_approved = true;
            }
            // A new decision may change scope. Do not resume a legacy only-check run without
            // letting the builder see the new selection and scaffold index first.
            m.awaiting_check = false;
        })?;
        if paths.is_empty() {
            return Err(kinds::wordpress::empty_selection());
        }
        self.step(ws, Step::Study, Status::Inspecting, "The selected pages are approved. Continuing the study…")?;
        Ok(paths)
    }

    /// Capture each page into capture/routes/<slug>/; returns the ones that worked and, for the
    /// others, why not. A failed page is tried once more (a browser that dropped its connection
    /// usually works on a fresh start) before it's set aside.
    fn capture_pages(
        &mut self,
        ws: &mut Workspace,
        picked: &[kinds::website::Route],
        widths: &[u32],
    ) -> Result<(Vec<kinds::website::Route>, Vec<CaptureFailure>), ToolError> {
        let capture = ws.capture_dir();
        let mut kept = Vec::new();
        let mut failed = Vec::new();
        if !picked.is_empty() {
            // web_site_capture creates its own folder, inside one that exists.
            std::fs::create_dir_all(capture.join("routes")).map_err(|e| ToolError::io(capture.display(), e))?;
        }
        for (i, r) in picked.iter().enumerate() {
            self.step(ws, Step::Study, Status::Inspecting, &format!("Photographing more pages ({} of {}): {}…", i + 1, picked.len(), r.path))?;
            let dir = capture.join("routes").join(&r.slug);
            let attempt = |this: &mut Self| {
                this.call("web_site_open", json!({"url": r.url})).and_then(|_| {
                    this.call(
                        "web_site_capture",
                        json!({"output_directory": dir.display().to_string(), "include_html": false, "widths": widths, "noise_pass": true}),
                    )
                })
            };
            let mut got = attempt(self);
            if let Err(e) = &got
                && e.code != ErrorCode::Cancelled
            {
                self.step(ws, Step::Study, Status::Inspecting, &format!("Trying {} again ({})…", r.path, explain_capture_error(e).0))?;
                let _ = std::fs::remove_dir_all(&dir);
                got = attempt(self);
            }
            match got {
                Ok(_) => kept.push(r.clone()),
                Err(e) if e.code == ErrorCode::Cancelled => return Err(e),
                // Said in the feed, not hidden: the page is set aside and the study goes on.
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    let (reason, hint) = explain_capture_error(&e);
                    self.step(ws, Step::Study, Status::Inspecting, &format!("Set aside {}: {reason}. {hint}", r.path))?;
                    failed.push(CaptureFailure { route: r.clone(), reason, hint });
                }
            }
        }
        Ok((kept, failed))
    }

    /// Deep mode with Ghidra installed: run Ghidra's one-time analysis of `program` on its own
    /// thread; the receiver gets its result. The builder's tools share the analysis (waiting for it
    /// rather than starting another), and it carries on if the person pauses, so nothing is lost.
    pub(super) fn prepare_ghidra(&self, program: &Path) -> Option<Receiver<Result<(), String>>> {
        // A folder (nothing in it recognised as the program) isn't something Ghidra can open.
        if !program.is_file() || is_electron_runtime(program) {
            return None;
        }
        let settings = {
            let s = self.engine.session();
            if s.clean_room() || s.settings.ghidra_launcher().is_none() {
                return None;
            }
            s.settings.clone()
        };
        let program = program.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        let (feed, events, wake) = (self.feed.clone(), self.tx.clone(), self.wake.clone());
        std::thread::Builder::new()
            .name("ghidra-prepare".into())
            .spawn(move || {
                let result = std::fs::read(&program).map_err(|e| e.to_string()).and_then(|bytes| {
                    let sha = build_wp_evidence::sha256_hex(&bytes);
                    // Said in the feed (once per change), so a wait for an earlier analysis shows.
                    let last = Mutex::new(String::new());
                    let said = |m: &str| {
                        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
                        if *last != m {
                            *last = m.to_string();
                            emit_event(&feed, &events, &wake, RunEvent::Step { step: Step::Study, text: m.to_string() });
                        }
                    };
                    build_wp_engine::tools::deep::prepare(&settings, &bytes, &sha, &said)
                });
                if let Err(e) = &result {
                    log::warn!("Ghidra's analysis of {} failed: {e}", program.display());
                }
                let _ = tx.send(result);
            })
            .ok()?;
        Some(rx)
    }
}

fn read_required_json(path: &Path) -> Result<Value, ToolError> {
    let bytes = std::fs::read(path).map_err(|e| ToolError::io(path.display(), e))?;
    serde_json::from_slice(&bytes).map_err(|e| ToolError::invalid(format!("{} is unreadable: {e}", path.display())))
}

fn validate_wordpress_kind(ws: &Workspace, kind: &dyn TargetKind) -> Result<(), ToolError> {
    if ws.manifest.wordpress.is_some() && (kind.id() != kinds::WordPressKind::ID || !matches!(ws.manifest.target, TargetRef::Website { .. })) {
        return Err(ToolError::invalid(
            "A WordPress source must use the WordPress stack and a website target so its page approval and scoped checks cannot be bypassed.",
        ));
    }
    Ok(())
}

fn write_json(path: &Path, value: &Value) -> Result<(), ToolError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| ToolError::internal(e.to_string()))?;
    build_wp_engine::project::write_atomic(path, &bytes)
}

/// Approved pages that couldn't be photographed, in capture/, to solve later.
pub(super) const SKIPPED_PAGES_FILE: &str = "skipped-pages.json";

/// A page that couldn't be photographed: why, in plain words, and what to do about it.
struct CaptureFailure {
    route: kinds::website::Route,
    reason: String,
    hint: String,
}

/// Why a page couldn't be photographed, and what the person can do, in plain words.
fn explain_capture_error(e: &ToolError) -> (String, String) {
    let m = e.message.to_ascii_lowercase();
    let (reason, hint) = if m.contains("websocket") || m.contains("closed the connection") || m.contains("browser closed") {
        ("the browser stopped responding while photographing it", "This is usually a heavy page (big videos, many images or scripts). Open it in a browser to check it loads, then retry.")
    } else if e.code == ErrorCode::TimedOut || m.contains("timed out") || m.contains("timeout") || m.contains("time limit") {
        ("the page took too long to load", "Check the local site is running and the page loads quickly in a browser, then retry.")
    } else if m.contains("404") || m.contains("not found") {
        ("the page wasn't found (404)", "The page may have been deleted or its address changed in WordPress. Remove it from the approved pages or fix its address.")
    } else if m.contains("500") || m.contains("502") || m.contains("503") || m.contains("server error") {
        ("the WordPress site answered with a server error", "Open the page in a browser and check the PHP error log in Local (logs/php/error.log), fix the error, then retry.")
    } else if m.contains("refused") || m.contains("resolve") || m.contains("dns") || m.contains("unreachable") || m.contains("connect") {
        ("the site couldn't be reached", "Make sure the site is started in Local and its address opens in a browser, then retry.")
    } else if m.contains("redirect") {
        ("the page redirects somewhere else", "Check where the page sends visitors (a redirect plugin or a login page). Approve the final address instead.")
    } else if e.code == ErrorCode::EngineMissing {
        ("the browser used to photograph pages isn't available", "Check Settings to make sure a browser is set up, then retry.")
    } else {
        ("photographing it failed", "Open the page in a browser to check it loads, then retry.")
    };
    (format!("{reason} ({})", e.message.trim().trim_end_matches('.')), hint.to_string())
}

#[cfg(test)]
#[path = "wordpress_selection_tests.rs"]
mod wordpress_selection_tests;

/// Deep mode's notes on how a website works, in capture/.
pub(super) const HOW_IT_WORKS: &str = "how-it-works.md";

/// The rendered HTML a Deep website capture keeps; a Clean room capture records only what a
/// visitor sees.
const PAGE_HTML: &str = "page.html";

/// Remove what only a Deep study writes before a Clean room study replaces the capture: its
/// builder must not find what only Deep mode may see. A missing file is fine; any other failure
/// stops the study rather than leave it behind.
fn remove_deep_only(capture: &Path) -> Result<(), ToolError> {
    for file in [HOW_IT_WORKS, PAGE_HTML] {
        let path = capture.join(file);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(ToolError::io(path.display(), e)),
        }
    }
    let runs = capture.join(kinds::runs::RUNS_DIR);
    match std::fs::remove_dir_all(&runs) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(ToolError::io(runs.display(), e)),
    }
    Ok(())
}

/// A short text view of a tool result for the study notes.
pub(super) fn describe(out: &ToolOutput) -> String {
    match out {
        ToolOutput::Evidence(e) => {
            let body = serde_json::to_string_pretty(&e.result).unwrap_or_default();
            format!("{}\n\nEvidence {}.\n\n```json\n{}\n```\n", e.summary, e.id, body.chars().take(20_000).collect::<String>())
        }
        ToolOutput::Value(v) => format!("```json\n{}\n```\n", serde_json::to_string_pretty(v).unwrap_or_default().chars().take(20_000).collect::<String>()),
    }
}
