use std::collections::BTreeMap;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::descriptions::EntryView;
use cgs::kit::Make;
use cgs::noun::{CreationId, MarkKind, Order, VersionId, VersionRef};
use cgs_convert::Converter;
use cgswedge::mcp::Answers;
use cgswgen::manifest::{WebManifest, check_manifest};
use cgswgen::plan::{self, ResolvedPart, WebPagePlan};
use cgswgen::render;
use serde_json::{Map, Value, json};

fn temp_dir(label: &str) -> std::path::PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("cgsw-test-{label}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn make_order(id: &str, brief: Map<String, Value>) -> Order {
    serde_json::from_value(json!({
        "contract": cgs::CONTRACT,
        "order": id,
        "kind": "web.page",
        "brief": brief,
        "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
    }))
    .expect("valid Order JSON")
}

fn dummy_version_ref() -> VersionRef {
    VersionRef {
        creation: CreationId::parse("0194b1a0-0000-7000-8000-000000000099").unwrap(),
        version: VersionId::parse("0194b1a0-0000-7000-8000-000000000100").unwrap(),
    }
}

fn sample_brief_with_parts() -> Map<String, Value> {
    serde_json::from_value::<Value>(json!({
        "title": "Nitram",
        "tagline": "Deterministic snapshot index for cold vaults",
        "summary": "Fast local verification without a network daemon.",
        "pageRole": "product",
        "catalogue": ["header.minimal", "does.points", "footer.slim"],
        "project": {
            "name": "nitram",
            "kind": "tool",
            "family": "forge",
            "familyTitle": "Forge",
            "description": "Deterministic snapshot index for cold vaults",
            "version": "0.2.0",
            "licence": "LGPL-3.0-only",
            "language": "Rust",
            "source": "https://example.invalid/forge/nitram",
            "tagline": "Deterministic snapshot index for cold vaults",
            "what": "Nitram builds signed content indexes from immutable directories.",
            "points": [
                {
                    "title": "Exact tree hashes",
                    "text": "Every file and symlink is keyed by SHA-256.",
                    "evidence": "nitram/tests/tree.rs"
                }
            ],
            "problem": "Manual manifests drift across cold drives.",
            "reasons": [
                {
                    "text": "Zero runtime state required to verify a vault.",
                    "evidence": "nitram/README.md"
                }
            ],
            "apply": "nitram verify /cold/vault",
            "notfor": "Live multi-writer databases"
        },
        "hero": {
            "eyebrow": "Snapshot tool",
            "headline": "Verify cold storage in one pass",
            "shortPart": {
                "role": "hero-kicker",
                "kind": "text.short",
                "brief": { "goal": "One crisp tagline about cold-storage verification" }
            },
            "imagePart": {
                "role": "hero-still",
                "brief": { "subject": "Archival tape drive diagram" }
            },
            "cta": [
                { "label": "Inspect schema", "href": "#spec", "primary": true }
            ]
        },
        "sections": [
            {
                "id": "overview",
                "title": "Overview and Architecture",
                "role": "body",
                "textPart": {
                    "role": "overview-copy",
                    "kind": "text.passage",
                    "brief": { "topic": "Explain single-pass content addressing" }
                },
                "metrics": [
                    { "label": "Startup time", "value": 12, "unit": "ms" },
                    { "label": "Max memory", "value": "24 MiB" }
                ],
                "figures": [
                    {
                        "id": "arch-diagram",
                        "caption": "Verification pipeline stages",
                        "graphicPart": {
                            "role": "pipeline-svg",
                            "kind": "graphic.chart",
                            "brief": { "title": "Stage latency" }
                        }
                    }
                ]
            },
            {
                "id": "spec",
                "title": "CLI Specification",
                "paragraphs": ["Run nitram check on any read-only tree."],
                "code": "nitram verify --manifest vault.sha256"
            }
        ],
        "redirects": [
            { "from": "/docs", "to": "/#spec", "status": 308 }
        ],
        "cacheMaxAgeSeconds": 600,
        "rights": {
            "holder": "House",
            "license": "LGPL-3.0-only",
            "territories": ["001"],
            "audience": "engineers"
        }
    }))
    .unwrap()
    .as_object()
    .unwrap()
    .clone()
}

fn minimal_png() -> Vec<u8> {
    cgs_convert::SvgPng
        .convert(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#1877f2"/></svg>"##,
            &cgs_convert::Options {
                width: Some(64),
                height: Some(64),
                ..Default::default()
            },
        )
        .expect("png conversion")
        .bytes
}

#[test]
fn plan_compile_contracts_parts_collects_marks_and_renders_deterministic_outputs() {
    let brief = sample_brief_with_parts();
    let order = make_order("0194b1a0-0000-7000-8000-000000000001", brief);
    let entries: BTreeMap<String, EntryView> = BTreeMap::new();
    let inputs = BTreeMap::new();

    let part_orders = plan::part_orders_for(&order, &entries).expect("collect part orders");
    assert_eq!(part_orders.len(), 4, "4 contracted parts in sample brief");

    let png_bytes = minimal_png();
    let svg_chart = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 120" width="240" height="120"><rect x="10" y="20" width="80" height="80" fill="#2f6b9a"/></svg>"##.to_vec();

    let mut resolved = BTreeMap::new();
    for po in &part_orders {
        let (bytes, media_type) = match po.kind.as_str() {
            "text.short" => (
                b"Immutable vault verification in one pass.".to_vec(),
                "text/plain",
            ),
            "text.passage" => (
                b"Content-addressed manifests keep cold drives verifiable without state.\n\nEach run compares byte digests without mutating the medium.".to_vec(),
                "text/plain",
            ),
            "image.picture" => (png_bytes.clone(), "image/png"),
            "graphic.chart" => (svg_chart.clone(), "image/svg+xml"),
            other => panic!("unexpected part kind: {other}"),
        };
        resolved.insert(
            po.role.clone(),
            ResolvedPart {
                role: po.role.clone(),
                kind: po.kind.clone(),
                work: dummy_version_ref(),
                media_type: media_type.to_owned(),
                bytes,
            },
        );
    }

    let outcome = plan::compile_with_resolved(
        &order,
        &entries,
        cgswgen::usual::copy(),
        &inputs,
        &[],
        &resolved,
        Vec::new(),
    )
    .expect("compile plan");

    assert_eq!(
        outcome.contracted_parts.len(),
        4,
        "all 4 part orders contracted"
    );
    assert!(
        outcome
            .plan
            .marks
            .iter()
            .any(|m| m.id == "overview" && m.kind == MarkKind::Place),
        "overview section mark recorded"
    );
    assert!(
        outcome
            .plan
            .marks
            .iter()
            .any(|m| m.id == "spec" && m.kind == MarkKind::Place),
        "spec section mark recorded"
    );

    let first = render::render_plan(&crate::drawable(&outcome.plan)).expect("render first pass");
    let second = render::render_plan(&crate::drawable(&outcome.plan)).expect("render second pass");
    assert_eq!(
        first.page, second.page,
        "HTML page bytes must be deterministic"
    );
    assert_eq!(
        first.twin, second.twin,
        "Markdown twin bytes must be deterministic"
    );
    assert_eq!(
        first.card, second.card,
        "Card PNG bytes must be deterministic"
    );
    assert_eq!(
        first.answers, second.answers,
        "Answers JSON bytes must be deterministic"
    );
    assert_eq!(
        first.manifest, second.manifest,
        "Manifest JSON bytes must be deterministic"
    );

    let html = std::str::from_utf8(&first.page).expect("utf-8 html");
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("<style>"), "page inlines CSS standalone");
    assert!(
        !html.contains("<link rel=\"stylesheet\""),
        "no external stylesheets"
    );
    assert!(!html.contains("<script src="), "no external scripts");
    assert!(
        !html.contains("id=\"header-banner\""),
        "no phantom catalogue mark ids"
    );
    assert!(
        html.matches("<header").count() <= 1,
        "no nested <header>: {html}"
    );
    assert!(
        html.matches("<footer").count() <= 1,
        "no nested <footer>: {html}"
    );
    assert!(html.contains("id=\"overview\""));
    assert!(html.contains("id=\"spec\""));
    assert!(html.contains("Immutable vault verification in one pass."));
    assert!(html.contains("Content-addressed manifests keep cold drives verifiable"));
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("data:image/svg+xml;base64,"));

    let twin = std::str::from_utf8(&first.twin).expect("utf-8 markdown");
    assert!(twin.contains("# Nitram"));
    assert!(twin.contains("## Overview and Architecture"));

    let (w, h) = cgs_convert::picture_size(&first.card).expect("card is valid png");
    assert_eq!((w, h), (1200, 630), "card dimensions must be 1200x630");

    let answers: Answers = serde_json::from_slice(&first.answers).expect("valid Answers JSON");
    assert!(answers.results.contains_key("what"));
    assert!(answers.results.contains_key("apply"));
    assert!(answers.results.contains_key("where"));
    assert!(answers.results.contains_key("contact"));
    assert!(answers.results.contains_key("facts"));
    let ans_raw = std::str::from_utf8(&first.answers).unwrap();
    assert!(
        !ans_raw.contains("\"readme\""),
        "readme must be stripped from answers.json"
    );
    assert!(
        !ans_raw.contains("\"forbid\""),
        "forbid must be stripped from answers.json"
    );

    let manifest: WebManifest = serde_json::from_slice(&first.manifest).expect("valid WebManifest");
    assert!(
        check_manifest(&manifest).is_empty(),
        "manifest must pass checks"
    );
    let manifest_raw = std::str::from_utf8(&first.manifest).unwrap();
    for forbidden in [
        "cloudflare",
        "netlify",
        "vercel",
        "accountId",
        "provider",
        "bucket",
    ] {
        assert!(
            !manifest_raw
                .to_ascii_lowercase()
                .contains(&forbidden.to_ascii_lowercase()),
            "manifest must stay host-agnostic (found {forbidden})"
        );
    }
    assert_eq!(
        manifest.files.len(),
        4,
        "index.html, twin.md, card.png, answers.json"
    );
    assert_eq!(manifest.redirects.len(), 1);
    assert_eq!(manifest.redirects[0].from, "/docs");
}

#[test]
fn catalogue_tool_binary_reports_facts_and_builds_plan_deterministically() {
    let target_bin = env!("CARGO_BIN_EXE_cgsw-catalogue");

    let out = Command::new(target_bin)
        .arg("facts")
        .output()
        .expect("run cgsw-catalogue facts");
    assert!(out.status.success(), "facts exited {:?}", out.status);
    let facts: Value = serde_json::from_slice(&out.stdout).expect("facts json");
    assert_eq!(facts["name"], "catalogue");

    let inline_brief: Map<String, Value> = serde_json::from_value::<Value>(json!({
        "title": "Inline Tool Check",
        "tagline": "Standalone HTML without external assets",
        "sections": [
            { "id": "intro", "title": "Introduction", "paragraphs": ["Plain standalone copy."] }
        ],
        "rights": {
            "holder": "House",
            "license": "LGPL-3.0-only",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap()
    .as_object()
    .unwrap()
    .clone();

    let order = make_order("0194b1a0-0000-7000-8000-000000000002", inline_brief);
    let entries = BTreeMap::new();
    let inputs = BTreeMap::new();
    let outcome = plan::compile_inputs(
        &order,
        &entries,
        cgswgen::usual::copy(),
        &inputs,
        &[],
        None,
        None,
    )
    .expect("compile plan without parts");
    let plan = crate::drawable(&outcome.plan);
    let plan_bytes = serde_json::to_vec_pretty(&plan).unwrap();

    let tmp = temp_dir("tool-bin");
    // The files the plan names lie beside it, where the generator puts them.
    cgswgen::design_files::write(&plan, &tmp).unwrap();
    let plan_path = tmp.join("plan.json");
    let out_1 = tmp.join("out1");
    let out_2 = tmp.join("out2");
    std::fs::write(&plan_path, &plan_bytes).unwrap();

    for out_dir in [&out_1, &out_2] {
        let build = Command::new(target_bin)
            .args(["build", "--plan"])
            .arg(&plan_path)
            .arg("--out")
            .arg(out_dir)
            .output()
            .expect("run cgsw-catalogue build");
        assert!(
            build.status.success(),
            "build exited {:?}: {}",
            build.status,
            String::from_utf8_lossy(&build.stderr)
        );
    }
    for rel in [
        "index.html",
        "twin.md",
        "card.png",
        "answers.json",
        "manifest.json",
        "result.json",
    ] {
        let b1 = std::fs::read(out_1.join(rel)).expect(rel);
        let b2 = std::fs::read(out_2.join(rel)).expect(rel);
        assert!(!b1.is_empty(), "{rel} must be non-empty");
        assert_eq!(b1, b2, "same plan must yield identical bytes for {rel}");
    }
    let result_json: Value =
        serde_json::from_slice(&std::fs::read(out_1.join("result.json")).unwrap()).unwrap();
    assert_eq!(result_json["primary"], "index.html");
    assert!(
        result_json["marks"]
            .as_array()
            .is_some_and(|m| !m.is_empty())
    );

    // Verify symlink refusal at --plan.
    let link_plan = tmp.join("plan-link.json");
    std::os::unix::fs::symlink(&plan_path, &link_plan).unwrap();
    let sym_err = Command::new(target_bin)
        .args(["build", "--plan"])
        .arg(&link_plan)
        .arg("--out")
        .arg(tmp.join("out3"))
        .output()
        .unwrap();
    assert!(!sym_err.status.success(), "symlink --plan must be refused");

    let _: WebPagePlan = serde_json::from_slice(&plan_bytes).expect("plan roundtrips");
    let _make_type_check: fn(&Make<'_>) -> cgs::Result<plan::PlanOutcome> = plan::compile;
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn script_dialogue_card_overflow_missing_input_and_manifest_checks() {
    let mut bad_man: WebManifest = serde_json::from_value(json!({
        "files": [{
            "path": "index.html",
            "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "mediaType": "text/html",
            "maxAgeSeconds": 60,
            "headers": {
                "X-Content-Type-Options": "nosniff",
                "Referrer-Policy": "strict-origin-when-cross-origin",
                "Content-Security-Policy": "default-src 'none'"
            }
        }],
        "redirects": [{ "from": "/x", "to": "https://demo.cloudflare.pages.dev/", "status": 308 }],
        "answers": { "server": { "name": "demo", "title": "demo", "version": "0.1" }, "instructions": "i", "tools": [], "results": {} }
    }))
    .unwrap();
    assert!(
        !check_manifest(&bad_man).is_empty(),
        "manifest must reject host-absolute/provider redirect targets"
    );
    bad_man.redirects.clear();
    assert!(check_manifest(&bad_man).is_empty());

    // Missing inputRole must refuse loudly rather than silently dropping.
    let missing_in_brief: Map<String, Value> = serde_json::from_value::<Value>(json!({
        "title": "Missing Input",
        "sections": [{ "id": "sec", "title": "Sec", "inputRole": "missing-copy" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }))
    .unwrap()
    .as_object()
    .unwrap()
    .clone();
    let missing_err = plan::compile_inputs(
        &make_order("0194b1a0-0000-7000-8000-000000000007", missing_in_brief),
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        None,
        None,
    );
    assert!(missing_err.is_err(), "missing inputRole must refuse loudly");

    // Script part JSON becomes dialogue lines, and unbreakable wide title refuses card overflow.
    let brief: Map<String, Value> = serde_json::from_value::<Value>(json!({
        "title": "SupercalifragilisticexpialidociousUnbreakableTitleThatOverflowsCardWidth",
        "tagline": "Tagline",
        "sections": [{
            "id": "script-sec",
            "title": "Script",
            "shortPart": { "role": "narration", "kind": "text.script", "brief": {} }
        }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }))
    .unwrap()
    .as_object()
    .unwrap()
    .clone();
    let order = make_order("0194b1a0-0000-7000-8000-000000000008", brief);
    let mut resolved = BTreeMap::new();
    resolved.insert(
        "narration".to_owned(),
        ResolvedPart {
            role: "narration".to_owned(),
            kind: "text.script".to_owned(),
            work: dummy_version_ref(),
            media_type: "application/json".to_owned(),
            bytes: br#"{"lines":[{"speaker":"Ada","text":"Verify offline mirrors first."}]}"#
                .to_vec(),
        },
    );
    let compiled = plan::compile_with_resolved(
        &order,
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        &resolved,
        Vec::new(),
    )
    .unwrap();
    assert!(
        compiled.plan.sections[0].paragraphs[0].contains("Ada: Verify offline mirrors first."),
        "text.script JSON must format as dialogue: {:?}",
        compiled.plan.sections[0].paragraphs
    );
    let err = render::render_plan(&crate::drawable(&compiled.plan))
        .expect_err("oversized title must refuse card fit");
    assert!(err.reason.contains("does not fit 1200x630"));

    // 32 wide 'M' glyphs must refuse rather than clipping past 1200px width.
    let mut wide_m_plan = compiled.plan.clone();
    wide_m_plan.card_title = "M".repeat(32);
    let m_err = render::render_plan(&crate::drawable(&wide_m_plan))
        .expect_err("32 uppercase M glyphs must refuse rather than clip 1200px card");
    assert!(m_err.reason.contains("does not fit 1200x630"));

    // When brief omits `pageRole`, `plan.page_role` must fall back to `style.web.page_role`;
    // `web.header-behaviour = none` must suppress catalogue `<header>` emission; and `Answers.instructions`
    // must list `apply`, `where`, and `contact` when `project` is present.
    let mut page_role_entries = BTreeMap::new();
    let role_bundle = cgs::door::Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {
            "web": {
                "piece": "cdsw",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "article",
                "resolved": "article",
                "about": "article role",
                "state": "agreed",
                "fields": [
                    { "id": "page-role", "value": "article", "level": "entry", "about": "page role" },
                    { "id": "header-behaviour", "value": "none", "level": "entry", "about": "no header" }
                ],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    for (cat, e) in role_bundle.entries() {
        page_role_entries.insert(
            cat.clone(),
            EntryView {
                category: cat.clone(),
                piece: e.piece.clone(),
                commit: e.commit.clone(),
                digest: e.digest.clone(),
                asked: e.asked.clone(),
                resolved: e.resolved.clone(),
                about: e.about.clone(),
                state: e.state,
                fallbacks: e.fallbacks.clone(),
                fields: e.fields.clone(),
                parts: e.parts.clone(),
                words: e.words.clone(),
                examples: Vec::new(),
                references: BTreeMap::new(),
            },
        );
    }
    let fallback_brief: Map<String, Value> = serde_json::from_value::<Value>(json!({
        "title": "Fallback Article",
        "tagline": "Testing door web.page-role fallback",
        "catalogue": ["header.banner", "does.paragraph"],
        "project": {
            "name": "demo-proj",
            "kind": "tool",
            "family": "forge",
            "familyTitle": "Forge",
            "description": "Demo tool",
            "version": "1.0.0",
            "licence": "LGPL-3.0-only",
            "language": "Rust",
            "source": "https://example.invalid/forge/demo",
            "tagline": "Testing door web.page-role fallback"
        },
        "sections": [{ "id": "body", "title": "Body", "paragraphs": ["Article prose."] }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    }))
    .unwrap()
    .as_object()
    .unwrap()
    .clone();
    let fallback_out = plan::compile_inputs(
        &make_order("0194b1a0-0000-7000-8000-000000000009", fallback_brief),
        &page_role_entries,
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        None,
        None,
    )
    .unwrap();
    assert_eq!(fallback_out.plan.page_role, "article");
    let rendered_fallback = render::render_plan(&crate::drawable(&fallback_out.plan)).unwrap();
    let html_fb = std::str::from_utf8(&rendered_fallback.page).unwrap();
    assert!(html_fb.contains(r#"content="article""#));
    assert!(
        html_fb.contains(r#""@type":"Article""#),
        "expected Article JSON-LD: {html_fb}"
    );
    assert!(
        !html_fb.contains("<header"),
        "web.header-behaviour = none must suppress catalogue <header>: {html_fb}"
    );
    let answers_fb: Answers = serde_json::from_slice(&rendered_fallback.answers).unwrap();
    for tool_name in ["apply", "where", "contact"] {
        assert!(
            answers_fb.instructions.contains(tool_name),
            "Answers.instructions missing {tool_name:?}: {}",
            answers_fb.instructions
        );
    }
}

/// A page with a lead under the headline and a code block in the hero and in a section.
fn lead_and_code_plan() -> WebPagePlan {
    let brief = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Envelope",
        "tagline": "Container specification",
        "hero": { "headline": "Envelope", "subcopy": "Read before unpacking.", "code": "a | b" },
        "sections": [{ "id": "check", "title": "Check", "code": "tool check file" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "developers" }
    }))
    .expect("brief object");
    let order = make_order("0194b1a0-0000-7000-8000-000000000002", brief);
    plan::compile_with_resolved(
        &order,
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        &BTreeMap::new(),
        Vec::new(),
    )
    .expect("compile plan")
    .plan
}

fn html(plan: &WebPagePlan) -> String {
    String::from_utf8(
        render::render_plan(&crate::drawable(plan))
            .expect("render")
            .page,
    )
    .expect("UTF-8 page")
}

/// `cwbq` refused a documentation page: at 360px its code block scrolled sideways and a
/// keyboard could not reach it.
#[test]
fn what_scrolls_sideways_takes_the_focus() {
    let mut plan = lead_and_code_plan();
    let page = html(&plan);
    assert_eq!(page.matches("<pre ").count(), 2);
    assert_eq!(
        page.matches("<pre class=\"code-block\" tabindex=\"0\">")
            .count(),
        2
    );
    assert!(page.contains("<main id=\"section\">"));

    plan.style.ui.narrow_layout = "scroll".to_owned();
    assert!(html(&plan).contains("<main id=\"section\" tabindex=\"0\">"));
}

/// `cwbq` refused a landing page whose only running text was the line under its headline, set
/// in the muted colour.
#[test]
fn the_line_under_the_headline_is_set_in_ink() {
    let mut plan = lead_and_code_plan();
    let no_colour_of_its_own = |page: &str| {
        let rules: Vec<&str> = page
            .lines()
            .filter(|l| l.starts_with(".hero .subcopy"))
            .collect();
        !rules.is_empty() && rules.iter().all(|l| !l.contains("color:"))
    };
    assert!(no_colour_of_its_own(&html(&plan)));

    plan.style.web.band_polarity = "hero-only-dark".to_owned();
    assert!(no_colour_of_its_own(&html(&plan)));
}

#[test]
fn the_brands_logo_is_on_the_card_and_in_place_of_the_placeholder_mark() {
    let brief = json!({
        "title": "House Page",
        "tagline": "A page under a brand with a logo",
        "sections": [{ "id": "intro", "title": "Introduction", "paragraphs": ["Plain copy."] }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    });
    let order = make_order(
        "0194b1a0-0000-7000-8000-0000000000a1",
        brief.as_object().unwrap().clone(),
    );
    let outcome = plan::compile_inputs(
        &order,
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        None,
        None,
    )
    .expect("compile");
    let square = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
    let wide = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 10"><rect width="40" height="10" fill="#ff0000"/></svg>"##;
    let plain = crate::drawable(&outcome.plan);
    let marked = crate::drawable_with(
        &outcome.plan,
        &[
            ("brand", "icon-light.svg", square),
            ("brand", "horizontal-light.svg", wide),
        ],
    );
    let without = render::render_plan(&plain).expect("render without a logo");
    let with = render::render_plan(&marked).expect("render with a logo");
    assert_ne!(without.card, with.card, "the card shows the logo");
    // The page's favicon and marks are the brand's icon, not the placeholder.
    let page = String::from_utf8(with.page).unwrap();
    let icon = format!("data:image/svg+xml;base64,{}", plan::encode_base64(square));
    assert!(page.contains(&icon));
    assert_ne!(page.as_bytes(), without.page);
}

#[test]
fn a_page_that_names_a_family_with_a_file_brings_its_faces_and_a_usual_page_brings_none() {
    let brief = json!({
        "title": "Faces",
        "tagline": "Ärger im Büro",
        "summary": "A summary.",
        "sections": [{ "id": "intro", "title": "Introduction", "paragraphs": ["Plain copy."] }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    });
    let order = make_order(
        "0194b1a0-0000-7000-8000-0000000000a2",
        brief.as_object().unwrap().clone(),
    );
    let outcome = plan::compile_inputs(
        &order,
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        None,
        None,
    )
    .expect("compile");

    // Nothing named: the usual lists ask for kinds of letters only.
    let usual = render::render_plan(&crate::drawable(&outcome.plan)).expect("render usual");
    assert!(usual.faces.is_empty());
    assert!(
        !String::from_utf8(usual.page)
            .unwrap()
            .contains("@font-face")
    );

    let mut named = outcome.plan.clone();
    named.style.look.body_face = vec!["Noto Sans".to_owned(), "sans-serif".to_owned()];
    named.style.look.mono_face = vec!["Noto Sans Mono".to_owned()];
    let named = crate::drawable(&named);
    let out = render::render_plan(&named).expect("render named");
    assert!(out.uncut.is_empty(), "{:?}", out.uncut);
    let page = String::from_utf8(out.page).unwrap();
    let manifest = String::from_utf8(out.manifest).unwrap();
    // This page shows no code, so the mono face stays at home.
    assert!(!out.faces.is_empty());
    for face in &out.faces {
        assert!(face.path.starts_with("fonts/NotoSans-"), "{}", face.path);
        assert!(page.contains(&format!("url(\"{}\")", face.path)));
        assert!(manifest.contains(&face.path));
    }
    assert!(page.contains("font-display: swap"));
    let regular = out.faces.iter().map(|face| face.bytes.len()).min().unwrap();
    assert!(regular < cgs_testfonts::SANS_REGULAR.len() / 4, "{regular}");

    // A design that asks for the reader's own faces alone gets no file.
    let mut barred = named.clone();
    barred.style.web.faces_barred = true;
    let barred = crate::drawable(&barred);
    assert!(render::render_plan(&barred).unwrap().faces.is_empty());

    // The tool reads the plan and the files beside it in another process.
    let dir = temp_dir("page-faces");
    cgswgen::design_files::write(&named, &dir).unwrap();
    let mut read: cgswgen::plan::WebPagePlan =
        serde_json::from_slice(&serde_json::to_vec(&named).unwrap()).unwrap();
    cgswgen::design_files::read(&mut read, &dir).unwrap();
    assert_eq!(render::render_plan(&read).unwrap().faces, out.faces);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_german_page_writes_its_metrics_the_german_way() {
    let brief = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Archiv",
        "tagline": "Zahlen eines Archivs",
        "hero": { "headline": "Archiv", "subcopy": "In Zahlen." },
        "sections": [{ "id": "zahlen", "title": "Zahlen", "metrics": [
            { "label": "Dateien", "value": 1234567.5 },
            { "label": "Fehlerquote", "value": 0.5 },
            { "label": "Speicher", "value": "24 MiB" }
        ] }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "developers" }
    }))
    .expect("brief object");
    let mut order = make_order("0194b1a0-0000-7000-8000-000000000003", brief);
    order.language = Some("de".to_owned());
    let mut plan = plan::compile_with_resolved(
        &order,
        &BTreeMap::new(),
        cgswgen::usual::copy(),
        &BTreeMap::new(),
        &[],
        &BTreeMap::new(),
        Vec::new(),
    )
    .expect("compile plan")
    .plan;
    plan.style.graphic.number_format = "grouped".to_owned();
    let rendered = render::render_plan(&crate::drawable(&plan)).expect("render");
    let page = String::from_utf8(rendered.page).expect("UTF-8 page");
    let twin = String::from_utf8(rendered.twin).expect("UTF-8 twin");
    for written in ["1.234.567,5", "0,5", "24 MiB"] {
        assert!(page.contains(written), "{written} missing in {page}");
        assert!(twin.contains(written), "{written} missing in {twin}");
    }
}
