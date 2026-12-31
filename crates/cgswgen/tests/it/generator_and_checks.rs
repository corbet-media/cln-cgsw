use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::door::{Bundle, Door, Query};
use cgs::kit::{Check, Env, Generator, Made, MadeOutput, Make};
use cgs::noun::{Determinism, KindDecl, Order, Rights, Styles};
use cgs::parts::LocalParts;
use cgs::sink::MemorySink;
use cgs::store::{FsStore, OrderState, Store, VersionQuery};
use cgs::tools::{LocalTools, ToolBuilt, ToolFacts};
use cgs::{CONTRACT, Result};
use cgs_convert::Converter;
use cgswgen::generator::WebPage;
use cgswgen::plan;
use cgswgen::render;
use serde_json::{Map, Value, json};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("cgsw-gen-test-{label}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

struct EmptyDoor;
impl Door for EmptyDoor {
    fn bundle(&self, query: &Query) -> Result<Bundle> {
        crate::bundle_with_fonts(
            &json!({
                "contract": CONTRACT,
                "query": { "kind": "web.page" },
                "layers": [],
                "pieces": [],
                "entries": {}
            }),
            query,
        )
    }

    fn as_sync(&self) -> Option<&(dyn Door + Send + Sync)> {
        Some(self)
    }
}

fn default_parts(root: &Path) -> LocalParts {
    let png = cgs_convert::SvgPng
        .convert(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#1877f2"/></svg>"##,
            &cgs_convert::Options {
                width: Some(32),
                height: Some(32),
                ..Default::default()
            },
        )
        .unwrap()
        .bytes;
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="24" fill="#1877f2"/></svg>"##.to_vec();

    let mut lp = LocalParts::new()
        .route(
            "text.short",
            root.join("t-s"),
            root.join("st-ts"),
            StubPartGen(
                "t",
                "text.short",
                b"Concise contracted tagline.".to_vec(),
                "text/plain",
            ),
        )
        .route(
            "text.passage",
            root.join("t-p"),
            root.join("st-tp"),
            StubPartGen(
                "t",
                "text.passage",
                b"Body passage text.".to_vec(),
                "text/plain",
            ),
        )
        .route(
            "text.script",
            root.join("t-sc"),
            root.join("st-tsc"),
            StubPartGen("t", "text.script", b"Script line.".to_vec(), "text/plain"),
        )
        .route(
            "image.picture",
            root.join("i"),
            root.join("st-i"),
            StubPartGen("i", "image.picture", png, "image/png"),
        );
    for (idx, gk) in [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
    ]
    .iter()
    .enumerate()
    {
        lp = lp.route(
            *gk,
            root.join(format!("g-{idx}")),
            root.join(format!("st-g-{idx}")),
            StubPartGen("g", gk, svg.clone(), "image/svg+xml"),
        );
    }
    lp
}

struct StubPartGen(&'static str, &'static str, Vec<u8>, &'static str);
impl Generator for StubPartGen {
    fn declaration(&self) -> cgs::noun::Declaration {
        cgs::noun::Declaration {
            contract: CONTRACT,
            letter: self.0.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.1.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: true,
            }],
            checks: Vec::new(),
        }
    }
    fn assemble(&self, _make: &Make<'_>) -> Result<Made> {
        let out_role = match self.1 {
            "text.script" => "script",
            "image.picture" => "picture",
            k if k.starts_with("graphic.") => "svg",
            _ => "text",
        };
        Ok(Made::written_outputs(
            vec![MadeOutput {
                role: out_role.to_owned(),
                bytes: self.2.clone(),
                media_type: self.3.to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            Rights {
                holder: "House".to_owned(),
                license: "LGPL-3.0-only".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            Some("en".to_owned()),
        ))
    }
    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }
    fn corrects_itself(&self) -> bool {
        false
    }
}

fn order_json(id: &str, work: &str, with_parts: bool, bad_word: bool) -> Order {
    let body = if bad_word {
        "Revolutionary TODO placeholder copy."
    } else {
        "Standalone pages bundle CSS inline with zero runtime daemon."
    };
    let mut brief = json!({
        "title": "Calibrate",
        "tagline": "Local check runner for static pages",
        "pageRole": "product",
        "sections": [
            {
                "id": "overview",
                "title": "Overview",
                "paragraphs": [body]
            },
            {
                "id": "usage",
                "title": "Usage",
                "code": "cgsw check --all"
            }
        ],
        "redirects": [
            { "from": "/old", "to": "/#overview", "status": 301 }
        ],
        "rights": {
            "holder": "House",
            "license": "LGPL-3.0-only",
            "territories": ["001"],
            "audience": "engineers"
        }
    });
    if with_parts {
        brief["hero"] = json!({
            "headline": "Fast checks without network calls",
            "shortPart": {
                "role": "kicker",
                "kind": "text.short",
                "brief": { "goal": "One line summary" }
            }
        });
    }
    serde_json::from_value(json!({
        "contract": CONTRACT,
        "order": id,
        "kind": "web.page",
        "work": work,
        "brief": brief,
        "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
    }))
    .unwrap()
}

fn catalogue_local_tools() -> LocalTools {
    LocalTools::new().register(
        "catalogue",
        Ok(ToolFacts {
            name: "catalogue".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            extra: Map::new(),
        }),
        |plan_val, out_dir| {
            let mut plan: plan::WebPagePlan = serde_json::from_value(plan_val.clone()).unwrap();
            cgswgen::design_files::read(&mut plan, out_dir)?;
            let rendered = render::render_plan(&plan)?;
            std::fs::create_dir_all(out_dir).unwrap();
            std::fs::write(out_dir.join("index.html"), &rendered.page).unwrap();
            std::fs::write(out_dir.join("twin.md"), &rendered.twin).unwrap();
            std::fs::write(out_dir.join("card.png"), &rendered.card).unwrap();
            std::fs::write(out_dir.join("answers.json"), &rendered.answers).unwrap();
            std::fs::write(out_dir.join("manifest.json"), &rendered.manifest).unwrap();
            let result = json!({ "tool": "catalogue", "primary": "index.html" });
            Ok(ToolBuilt {
                result,
                out_dir: out_dir.to_path_buf(),
            })
        },
    )
}

/// A `cwbq` that cannot be there, so that the test says the same on a machine that has the scanners.
const NO_CWBQ: &str = "/nonexistent/cwbq";

/// True in a run of one test with no scanner to be found. Elsewhere it starts that run and returns
/// false: the kit reads the environment of its process, which safe code cannot change from inside.
fn without_scanners(test: &str) -> bool {
    if std::env::var_os("CGSW_CWBQ").is_some_and(|v| v == NO_CWBQ) {
        return true;
    }
    let module = module_path!().split_once("::").map_or("", |(_, m)| m);
    let out = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([format!("{module}::{test}").as_str(), "--exact"])
        .env("CGSW_CWBQ", NO_CWBQ)
        .env_remove("CGSW_CLASSIFIER")
        .output()
        .expect("run the test again");
    let said = String::from_utf8_lossy(&out.stdout);
    // "1 passed" too: a name that matches nothing would pass without having run.
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    false
}

#[test]
fn kit_run_assembles_all_five_outputs_and_reports_unproven_without_scanners() {
    if !without_scanners("kit_run_assembles_all_five_outputs_and_reports_unproven_without_scanners")
    {
        return;
    }
    let root = temp_dir("kit-run");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);
    let tools = catalogue_local_tools();
    let order = order_json(
        "0194b1a0-0000-7000-8000-000000000010",
        "demo/page",
        true,
        false,
    );
    let mut env = Env::new(
        &store,
        &sink,
        &EmptyDoor,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-demo-1").unwrap(),
        },
    );
    env.parts = Some(&parts);
    env.tools = Some(&tools);

    let generator = WebPage;
    let decl = generator.declaration();
    assert_eq!(decl.letter, "w");
    assert_eq!(decl.kinds[0].kind, "web.page");

    let res = cgs::kit::run(&generator, &order, &env).expect("kit run");
    // Unconfigured external scanners (leak-scan, gitleaks, chromium/axe, classifier) keep
    // state at Made (not Accepted) until measured.
    assert_eq!(res.state, OrderState::Made, "reasons: {:?}", res.reasons);
    assert!(res.reasons.is_empty());
    assert_eq!(res.creations.len(), 1);
    let vref = &res.creations[0];
    let info = store
        .info(vref.creation, VersionQuery::Version(vref.version))
        .expect("read CreationInfo");
    let out_roles: Vec<&str> = info.outputs.iter().map(|o| o.role.as_str()).collect();
    assert_eq!(out_roles, ["page", "twin", "card", "answers", "manifest"]);
    let chain_text =
        std::fs::read_to_string(root.join("store/works/demo/page/versions/1/chain.toml"))
            .expect("read chain.toml");
    assert!(
        chain_text.contains("id = \"overview\""),
        "chain has overview mark:\n{chain_text}"
    );
    assert!(
        chain_text.contains("id = \"usage\""),
        "chain has usage mark:\n{chain_text}"
    );
    // Unconfigured external scanners must be recorded as unproven, never green.
    for unproven_id in ["w.leak_scan", "w.secrets", "w.render", "w.classifier"] {
        assert!(
            res.unproven_checks.iter().any(|u| u.check == unproven_id),
            "expected unproven check {unproven_id} when scanner is absent"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn pure_rust_and_classifier_checks_catch_faults_and_mark_missing_programs_unproven() {
    let root = temp_dir("bad-run");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);
    let tools = catalogue_local_tools();
    let bad_order = order_json(
        "0194b1a0-0000-7000-8000-000000000011",
        "demo/bad",
        false,
        true,
    );
    let mut env = Env::new(
        &store,
        &sink,
        &EmptyDoor,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-demo-bad").unwrap(),
        },
    );
    env.parts = Some(&parts);
    env.tools = Some(&tools);

    let generator = WebPage;
    let res = cgs::kit::run(&generator, &bad_order, &env).expect("kit run returns outcome");
    assert_eq!(res.state, OrderState::Abandoned);
    assert!(
        !res.reasons.is_empty(),
        "w.form must reject hype/placeholder words: {res:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rough_like_and_revises_preserve_chain_and_latest_semantics() {
    let root = temp_dir("rough-like-rev");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);
    let tools = catalogue_local_tools();

    // Missing tool port must refuse with Unavailable (no silent in-process bypass).
    let no_tool_order = order_json(
        "0194b1a0-0000-7000-8000-000000000019",
        "demo/no-tool",
        false,
        false,
    );
    let mut env = Env::new(
        &store,
        &sink,
        &EmptyDoor,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-no-tool").unwrap(),
        },
    );
    env.parts = Some(&parts);
    let no_tool_res = cgs::kit::run(&WebPage, &no_tool_order, &env);
    assert!(
        no_tool_res.is_err(),
        "assemble must refuse when make.tool is None"
    );

    // 1. Rough order: creates version 1 with rough=true, leaves `latest` unset, sets `current`.
    let mut rough_order = order_json(
        "0194b1a0-0000-7000-8000-000000000020",
        "demo/flow",
        false,
        false,
    );
    rough_order.rough = true;
    env.tools = Some(&tools);
    env.context.key = IdempotencyKey::new("k-flow-1").unwrap();

    let generator = WebPage;
    let r1 = cgs::kit::run(&generator, &rough_order, &env).expect("rough run");
    assert!(r1.rough);
    let v1 = r1.creations[0];
    let work_dir = root.join("store/works/demo/flow");
    assert!(work_dir.join("current").exists(), "rough sets current");
    assert!(
        !work_dir.join("latest").exists(),
        "rough must not set latest"
    );

    // 2. Revise version 1 into finished version 2 (`rough = false`).
    let mut rev_order = order_json(
        "0194b1a0-0000-7000-8000-000000000021",
        "demo/flow",
        false,
        false,
    );
    rev_order.language = Some("de".to_owned());
    rev_order.brief.insert(
        "redirects".to_owned(),
        json!([{ "from": "/legacy", "to": "/#overview", "status": 308 }]),
    );
    rev_order.revises = Some(v1);
    env.context.key = IdempotencyKey::new("k-flow-2").unwrap();
    let r2 = cgs::kit::run(&generator, &rev_order, &env).expect("revised run");
    assert!(!r2.rough);
    assert_eq!(r2.creations.len(), 1);
    assert_ne!(r2.creations[0].version, v1.version);
    assert!(
        work_dir.join("latest").exists(),
        "finished revision sets latest"
    );
    let chain_v2 = std::fs::read_to_string(work_dir.join("versions/2/chain.toml")).unwrap();
    assert!(chain_v2.contains("id = \"section\""));

    // 3. `like` inherits brief fields (`tagline`, `redirects`, `language`) and records `parents` in CreationInfo.
    let like_order: Order = serde_json::from_value(json!({
        "contract": CONTRACT,
        "order": "0194b1a0-0000-7000-8000-000000000022",
        "kind": "web.page",
        "work": "demo/flow-like",
        "like": r2.creations[0],
        "brief": {
            "title": "Calibrate Copy",
            "sections": [{ "id": "copy", "title": "Copy", "paragraphs": ["Inherited from v2."] }],
            "rights": {
                "holder": "House",
                "license": "LGPL-3.0-only",
                "territories": ["001"],
                "audience": "engineers"
            }
        },
        "requestedAt": "2026-12-29T12:15:00+00:00[UTC]"
    }))
    .unwrap();
    env.context.key = IdempotencyKey::new("k-flow-3").unwrap();
    let r3 = cgs::kit::run(&generator, &like_order, &env).expect("like run");
    assert_eq!(r3.state, OrderState::Made);
    let info3 = store
        .info(r3.creations[0].creation, VersionQuery::Latest)
        .expect("like creation info");
    assert!(
        info3.parents.contains(&r2.creations[0]),
        "CreationInfo.parents must contain liked VersionRef: {:?}",
        info3.parents
    );
    let chain_like =
        std::fs::read_to_string(root.join("store/works/demo/flow-like/versions/1/chain.toml"))
            .unwrap();
    assert!(
        chain_like.contains("from = \"/legacy\""),
        "like order must inherit redirects from parent brief: {chain_like}"
    );
    let twin_like =
        std::fs::read_to_string(root.join("store/works/demo/flow-like/current/twin.md")).unwrap();
    assert!(
        twin_like.contains("Local check runner for static pages"),
        "like order must inherit tagline when omitted: {twin_like}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn pure_checks_catch_script_digest_contrast_dimensions_layout_and_marks_faults() {
    let root = temp_dir("all-check-faults");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);

    // Custom broken tool emitting <script>alert(1)</script> + low contrast CSS + bad card PNG + wrong digest
    // + missing layout measure + broken brand display-name + mismatched palette data-theme.
    let bad_tools = LocalTools::new().register(
        "catalogue",
        Ok(ToolFacts {
            name: "catalogue".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            extra: Map::new(),
        }),
        |plan_val, out_dir| {
            let mut plan: plan::WebPagePlan = serde_json::from_value(plan_val.clone()).unwrap();
            cgswgen::design_files::read(&mut plan, out_dir)?;
            let rendered = render::render_plan(&plan)?;
            let broken_html = std::str::from_utf8(&rendered.page)
                .unwrap()
                .replace("--fg: #1a202c;", "--fg: #ffffff;")
                .replace("--measure: 960px;", "--measure: 10px;")
                .replace("Calibrate", "Redacted")
                .replace("id=\"overview\"", "id=\"wrong-id\"")
                .replace("</body>", "<script>alert(1)</script></body>");
            // 100x100 card instead of 1200x630
            let bad_card = cgs_convert::SvgPng
                .convert(
                    br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#000"/></svg>"##,
                    &cgs_convert::Options { width: Some(100), height: Some(100), ..Default::default() },
                )?
                .bytes;
            std::fs::create_dir_all(out_dir).unwrap();
            std::fs::write(out_dir.join("index.html"), broken_html.as_bytes()).unwrap();
            std::fs::write(out_dir.join("twin.md"), &rendered.twin).unwrap();
            std::fs::write(out_dir.join("card.png"), &bad_card).unwrap();
            std::fs::write(out_dir.join("answers.json"), &rendered.answers).unwrap();
            // Stale manifest.json (keeps original digests that no longer match broken_html/bad_card).
            std::fs::write(out_dir.join("manifest.json"), &rendered.manifest).unwrap();
            Ok(ToolBuilt {
                result: json!({ "tool": "catalogue", "primary": "index.html" }),
                out_dir: out_dir.to_path_buf(),
            })
        },
    );

    let order = order_json(
        "0194b1a0-0000-7000-8000-000000000040",
        "demo/broken",
        false,
        false,
    );
    let mut env = Env::new(
        &store,
        &sink,
        &EmptyDoor,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-broken").unwrap(),
        },
    );
    env.parts = Some(&parts);
    env.tools = Some(&bad_tools);

    let res = cgs::kit::run(&WebPage, &order, &env).expect("run returns abandoned outcome");
    assert_eq!(res.state, OrderState::Abandoned);
    let reasons_dbg = format!("{:?}", res.reasons);
    for code in [
        "Format",
        "Dimensions",
        "Contrast",
        "Mark",
        "OffStyle",
        "Palette",
        "TextWrong",
    ] {
        assert!(
            reasons_dbg.contains(code),
            "expected check fault {code} in {reasons_dbg}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn brand_catalogue_hero_collision_dark_look_and_catalogue_section_budget_all_pass() {
    struct BrandDarkDoor {
        extra_web: Option<Value>,
    }
    impl Door for BrandDarkDoor {
        fn bundle(&self, q: &Query) -> Result<Bundle> {
            let mut entries = serde_json::Map::new();
            entries.insert(
                "brand".to_owned(),
                json!({
                    "piece": "cdsb",
                    "commit": "1111111111111111111111111111111111111111",
                    "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                    "asked": "b",
                    "resolved": "b",
                    "about": "full brand",
                    "state": "agreed",
                    "fields": [
                        { "id": "display-name", "value": "Harbor Systems", "level": "entry", "about": "name" },
                        { "id": "short-name", "value": "CSY", "level": "entry", "about": "short" },
                        { "id": "slogan", "value": "Systems built to inspect cleanly", "level": "entry", "about": "slogan" }
                    ],
                    "words": [],
                    "examples": []
                }),
            );
            entries.insert(
                "look".to_owned(),
                json!({
                    "piece": "cdsl",
                    "commit": "1111111111111111111111111111111111111111",
                    "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                    "asked": "slate",
                    "resolved": "slate",
                    "about": "custom dark",
                    "state": "agreed",
                    "fields": [
                        { "id": "polarity", "value": "dark", "level": "entry", "about": "polarity" },
                        { "id": "ground", "value": "#0f172a", "level": "entry", "about": "ground" },
                        { "id": "ink", "value": "#f8fafc", "level": "entry", "about": "ink" },
                        { "id": "accent", "value": "#38bdf8", "level": "entry", "about": "accent" }
                    ],
                    "words": [],
                    "examples": []
                }),
            );
            if let Some(w) = &self.extra_web {
                entries.insert("web".to_owned(), w.clone());
            }
            crate::bundle_with_fonts(
                &json!({
                    "contract": CONTRACT,
                    "query": { "kind": "web.page" },
                    "layers": [],
                    "pieces": [],
                    "entries": entries
                }),
                q,
            )
        }
        fn as_sync(&self) -> Option<&(dyn Door + Send + Sync)> {
            Some(self)
        }
    }

    let root = temp_dir("regressions");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);
    let tools = catalogue_local_tools();

    // Case 1 & 2: checked-in orders/01 (catalogue header.banner + footer.full) and orders/02 (hero.subcopy)
    // paired with full brand + custom dark look must both pass w.brand_text, w.palette, and w.contrast.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let door = BrandDarkDoor { extra_web: None };
    for (idx, file) in [
        "orders/01-landing-catalogue-product.json",
        "orders/02-product-page.json",
    ]
    .into_iter()
    .enumerate()
    {
        let mut ord: Order =
            serde_json::from_slice(&std::fs::read(repo_root.join(file)).unwrap()).unwrap();
        ord.work = Some(format!("reg-{idx}"));
        let mut env = Env::new(
            &store,
            &sink,
            &door,
            Context {
                actor: Actor::rule("cgs.w.test"),
                cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
                run: None,
                key: IdempotencyKey::new(&format!("k-reg-{idx}")).unwrap(),
            },
        );
        env.parts = Some(&parts);
        env.tools = Some(&tools);
        let out = cgs::kit::run(&WebPage, &ord, &env).unwrap();
        assert_eq!(
            out.state,
            OrderState::Made,
            "{file} must pass with full brand + dark look: {:?}",
            out.reasons
        );
        let html =
            std::fs::read_to_string(root.join(format!("store/works/reg-{idx}/current/page.html")))
                .unwrap();
        assert_eq!(
            html.matches("Systems built to inspect cleanly").count(),
            1,
            "{file} must render brand.slogan exactly once inside landmarks:\n{html}"
        );
        // Verify every direct child element under <body> is an ARIA landmark element.
        let body_start = html.find("<body").unwrap();
        let body_inner_start = body_start + html[body_start..].find('>').unwrap() + 1;
        let body_end = html.rfind("</body>").unwrap();
        let body = &html[body_inner_start..body_end];
        let mut depth: i32 = 0;
        for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if depth == 0 && line.starts_with('<') && !line.starts_with("</") {
                assert!(
                    line.starts_with("<header")
                        || line.starts_with("<nav")
                        || line.starts_with("<aside")
                        || line.starts_with("<main")
                        || line.starts_with("<footer"),
                    "{file}: non-landmark direct <body> child {line:?}\n{html}"
                );
            }
            for seg in line.split('<').skip(1) {
                if seg.starts_with('/') {
                    depth -= 1;
                } else if !seg.starts_with('!')
                    && !seg.starts_with("img ")
                    && !seg.starts_with("link ")
                    && !seg.starts_with("meta ")
                    && !seg.contains("/>")
                {
                    // Same-line close (`<nav ...>...</nav>`) cancels out in split('<') via `</nav>` above.
                    depth += 1;
                }
            }
        }
    }

    // Case 3: catalogue-only page with 3 body sections passes section-budget [2, 6] and fails [1, 2].
    let cat_only: Order = serde_json::from_value(json!({
        "contract": CONTRACT,
        "order": "0194b1a0-0000-7000-8000-000000000061",
        "kind": "web.page",
        "work": "cat-budget",
        "brief": {
            "title": "Catalogue Sections Budget",
            "catalogue": ["does.paragraph", "why.problem", "who.card"],
            "project": {
                "name": "catdemo",
                "kind": "tool",
                "family": "forge",
                "familyTitle": "Forge",
                "description": "Catalogue test",
                "version": "1.0.0",
                "licence": "LGPL-3.0-only",
                "language": "Rust",
                "source": "https://example.invalid/forge/catdemo",
                "tagline": "Catalogue sections"
            },
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
    }))
    .unwrap();
    let pass_door = BrandDarkDoor {
        extra_web: Some(json!({
            "piece": "cdsw",
            "commit": "1111111111111111111111111111111111111111",
            "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "asked": "b",
            "resolved": "b",
            "about": "budget 2..6",
            "state": "agreed",
            "fields": [{ "id": "section-budget", "value": [2, 6], "level": "entry", "about": "budget" }],
            "words": [],
            "examples": []
        })),
    };
    let mut env_ok = Env::new(
        &store,
        &sink,
        &pass_door,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-cat-ok").unwrap(),
        },
    );
    env_ok.parts = Some(&parts);
    env_ok.tools = Some(&tools);
    let ok_res = cgs::kit::run(&WebPage, &cat_only, &env_ok).unwrap();
    assert_eq!(ok_res.state, OrderState::Made, "{:?}", ok_res.reasons);

    let fail_door = BrandDarkDoor {
        extra_web: Some(json!({
            "piece": "cdsw",
            "commit": "1111111111111111111111111111111111111111",
            "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "asked": "b",
            "resolved": "b",
            "about": "budget 1..2",
            "state": "agreed",
            "fields": [{ "id": "section-budget", "value": [1, 2], "level": "entry", "about": "budget" }],
            "words": [],
            "examples": []
        })),
    };
    let mut env_bad = Env::new(
        &store,
        &sink,
        &fail_door,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-cat-bad").unwrap(),
        },
    );
    env_bad.parts = Some(&parts);
    env_bad.tools = Some(&tools);
    let mut cat_fail_ord = cat_only.clone();
    cat_fail_ord.order =
        serde_json::from_value(json!("0194b1a0-0000-7000-8000-000000000062")).unwrap();
    cat_fail_ord.work = Some("cat-budget-fail".to_owned());
    let bad_res = cgs::kit::run(&WebPage, &cat_fail_ord, &env_bad).unwrap();
    assert_eq!(bad_res.state, OrderState::Abandoned);
    assert!(
        format!("{:?}", bad_res.reasons).contains("OffStyle"),
        "expected w.layout OffStyle for section-budget [1, 2]: {:?}",
        bad_res.reasons
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn weight_budget_check_refuses_oversized_standalone_page() {
    use cgs::cal::convention::time::Instant;
    let root = temp_dir("weight-cap");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let parts = default_parts(&root);
    let tools = catalogue_local_tools();

    struct TightBudgetDoor;
    impl Door for TightBudgetDoor {
        fn bundle(&self, q: &Query) -> Result<Bundle> {
            crate::bundle_with_fonts(
                &json!({
                    "contract": CONTRACT,
                    "query": { "kind": "web.page" },
                    "layers": [],
                    "pieces": [],
                    "entries": {
                        "web": {
                            "piece": "cdsw",
                            "commit": "1111111111111111111111111111111111111111",
                            "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                            "asked": "tiny",
                            "resolved": "tiny",
                            "about": "1 KB cap",
                            "state": "agreed",
                            "fields": [{ "id": "weight-budget", "value": 1, "level": "entry", "about": "1kb limit" }],
                            "words": [],
                            "examples": []
                        }
                    }
                }),
                q,
            )
        }
        fn as_sync(&self) -> Option<&(dyn Door + Send + Sync)> {
            Some(self)
        }
    }

    let order = order_json(
        "0194b1a0-0000-7000-8000-000000000030",
        "demo/heavy",
        false,
        false,
    );
    let mut env = Env::new(
        &store,
        &sink,
        &TightBudgetDoor,
        Context {
            actor: Actor::rule("cgs.w.test"),
            cause: Cause::Outside(External::new("test", "cgsw", "run").unwrap()),
            run: None,
            key: IdempotencyKey::new("k-heavy").unwrap(),
        },
    );
    env.parts = Some(&parts);
    env.tools = Some(&tools);

    let _ = Instant::parse("2026-12-29T12:00:00Z").unwrap();
    let res = cgs::kit::run(&WebPage, &order, &env).expect("run returns abandoned outcome");
    assert_eq!(res.state, OrderState::Abandoned);
    assert!(
        res.reasons
            .iter()
            .any(|r| format!("{r:?}").contains("Size")),
        "expected w.size refusal, got: {:?}",
        res.reasons
    );
    let _ = std::fs::remove_dir_all(&root);
}
