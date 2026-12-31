use std::collections::BTreeMap;

use cgs::cal::convention::time::Instant;
use cgs::descriptions::EntryView;
use cgs::door::Bundle;
use cgs::noun::{PersonNote, PersonNoteKind};
use cgswgen::brief::WebMetric;
use cgswgen::plan::{PlannedSection, WebPagePlan};
use cgswgen::render::render_plan;
use cgswgen::style::ResolvedWebStyle;
use serde_json::json;

#[test]
fn defaults_match_cgsw_and_cds_entries_and_words_override() {
    let def = ResolvedWebStyle::resolve(&BTreeMap::new(), &[]);
    assert_eq!(def.content_width_px, 960);
    assert_eq!(def.contrast_min, 4.5);
    assert_eq!(def.polarity, "light");

    let bundle = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [{ "kind": "own", "source": "cdsw", "commit": "1111111111111111111111111111111111111111" }],
        "pieces": [{ "piece": "cdsw", "commit": "1111111111111111111111111111111111111111" }],
        "entries": {
            "look": {
                "piece": "cdsl",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "slate",
                "resolved": "slate",
                "about": "slate look",
                "state": "agreed",
                "fields": [
                    { "id": "polarity", "value": "dark", "level": "entry", "about": "polarity" },
                    { "id": "ground", "value": "#0F172A", "level": "entry", "about": "ground" },
                    { "id": "ink", "value": "#F8FAFC", "level": "entry", "about": "ink" },
                    { "id": "accent", "value": "#38BDF8", "level": "entry", "about": "accent" },
                    { "id": "contrast-min", "value": 7.0, "level": "entry", "about": "contrast" }
                ],
                "words": [],
                "examples": []
            },
            "web": {
                "piece": "cdsw",
                "commit": "2222222222222222222222222222222222222222",
                "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111",
                "asked": "product",
                "resolved": "product",
                "about": "product page",
                "state": "agreed",
                "fields": [
                    { "id": "content-width", "value": 1120, "level": "entry", "about": "width" },
                    { "id": "outline", "value": "hero-then-proof", "level": "entry", "about": "outline" }
                ],
                "words": [],
                "examples": []
            },
            "tone": {
                "piece": "cdst",
                "commit": "3333333333333333333333333333333333333333",
                "digest": "sha256:2222222222222222222222222222222222222222222222222222222222222222",
                "asked": "clear",
                "resolved": "clear",
                "about": "clear tone",
                "state": "agreed",
                "fields": [
                    { "id": "character", "value": ["calm", "exact"], "level": "entry", "about": "character" },
                    { "id": "heading-case", "value": "sentence", "level": "entry", "about": "case" }
                ],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    let entries: BTreeMap<String, EntryView> = bundle
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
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
            )
        })
        .collect();

    let styled = ResolvedWebStyle::resolve(&entries, &[]);
    assert_eq!(styled.content_width_px, 1120);
    assert_eq!(styled.contrast_min, 7.0);
    assert_eq!(styled.polarity, "dark");
    assert_eq!(styled.ground, "#0f172a");
    // `uses.toml` does not promise `web.outline`: the root names it, and refuses a work that names it again.
    assert!(!styled.not_followed.iter().any(|nf| nf.field == "outline"));
    // The same for `tone.character`, on either list: it guides whoever writes the words, and this kitchen writes none.
    assert_eq!(styled.used_fields["tone"], ["heading-case"]);
    assert!(!styled.not_followed.iter().any(|nf| nf.field == "character"));

    let words = vec![PersonNote {
        at: Instant::parse("2026-12-29T12:00:00Z").unwrap(),
        kind: PersonNoteKind::Order,
        text: "light mode, 960px wide".to_owned(),
        by: None,
        decision: None,
        chosen: None,
    }];
    let overridden = ResolvedWebStyle::resolve(&entries, &words);
    assert_eq!(overridden.polarity, "light");
    assert_eq!(overridden.content_width_px, 960);
}

#[test]
fn every_uses_toml_field_is_followed_or_reported_as_not_followed() {
    use cgs::descriptions::Uses;
    use cgswgen::generator::USES_TOML;

    let uses = Uses::from_toml(USES_TOML).expect("valid uses.toml");
    assert_eq!(
        uses.category.len(),
        9,
        "all 9 cds categories declared in uses.toml"
    );

    // Populate a synthetic EntryView for each declared field across all 9 categories.
    let mut bundle_entries = serde_json::Map::new();
    for (cat, fields) in &uses.category {
        let mut field_entries = Vec::new();
        let mut parts_entries = Vec::new();
        for fid in fields.keys() {
            if cat == "journey"
                && matches!(
                    fid.as_str(),
                    "stage" | "user-action" | "system-response" | "choices" | "exits"
                )
            {
                let sample = if matches!(fid.as_str(), "choices" | "exits") {
                    json!(["opt-a"])
                } else {
                    json!("step-value")
                };
                parts_entries.push(
                    json!({ "id": fid, "value": sample, "level": "entry", "about": "part test" }),
                );
                continue;
            }
            let sample = match (cat.as_str(), fid.as_str()) {
                (
                    _,
                    "ground" | "surface" | "surface-alt" | "ink" | "ink-muted" | "accent"
                    | "accent-ink" | "border" | "dark-ground" | "dark-surface" | "dark-surface-alt"
                    | "dark-ink" | "dark-ink-muted" | "dark-accent" | "dark-accent-ink"
                    | "dark-border" | "info" | "success" | "warning" | "danger" | "canvas-ground",
                ) => json!("#112233"),
                (_, "palette") => json!(["#112233", "#aabbcc"]),
                (
                    _,
                    "display-face" | "body-face" | "mono-face" | "small-screen" | "cta-placement"
                    | "visual-placement" | "reveal" | "prerequisites",
                ) => json!(["item-a"]),
                (_, "sidebars") => json!(["toc"]),
                (_, "machine-views") => json!(["json-ld", "llms-txt"]),
                (
                    _,
                    "contrast-min"
                    | "mark-contrast-min"
                    | "type-base"
                    | "type-ratio"
                    | "weight-display"
                    | "weight-body"
                    | "line-height"
                    | "line-height-display"
                    | "tracking-display"
                    | "radius"
                    | "space-base"
                    | "stroke-width"
                    | "element-gap",
                ) => json!(4.5),
                (_, "border-width") => json!(0.0),
                (_, "content-width") => json!(960),
                (
                    _,
                    "min-size" | "min-size-px" | "cta-cap" | "weight-budget" | "weight-budget-kb"
                    | "target-size" | "stagger",
                ) => json!(24),
                (_, "measure" | "section-budget" | "move-duration") => json!([45, 80]),
                (_, "type-steps" | "space-steps") => json!([12, 16, 24]),
                (_, "polarity") => json!("dark"),
                ("look", "pattern") => json!("dots"),
                ("graphic", "number-format") => json!("grouped"),
                ("web", "fold-peek") => json!("full-viewport"),
                ("ui", "grouping") => json!("panes"),
                ("ui", "signifiers") => json!("subtle"),
                ("ui", "narrow-layout") => json!("hide-secondary"),
                ("ui", "density") => json!("spacious"),
                ("ui", "focus-indicator") => json!("underline"),
                ("ui", "reduced-motion") => json!("none"),
                ("web", "share-card") => json!("large-card"),
                ("tone", "prefer-words") => json!([{ "avoid": "utilize", "prefer": "use" }]),
                ("tone", "language-tag") => json!("en"),
                ("tone", "heading-case") => json!("sentence"),
                _ => json!("standard"),
            };
            field_entries.push(json!({
                "id": fid,
                "value": sample,
                "level": "entry",
                "about": "coverage test"
            }));
        }
        let parts_json = if parts_entries.is_empty() {
            json!([])
        } else {
            json!([{ "id": "step1", "kind": "step", "level": "entry", "about": "step 1", "fields": parts_entries }])
        };
        bundle_entries.insert(
            cat.clone(),
            json!({
                "piece": format!("cds{}", &cat[..1]),
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "test",
                "resolved": "test",
                "about": "test entry",
                "state": "agreed",
                "fields": field_entries,
                "parts": parts_json,
                "words": [],
                "examples": []
            }),
        );
    }

    let bundle = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": bundle_entries
    }))
    .unwrap();

    let entries: BTreeMap<String, EntryView> = bundle
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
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
            )
        })
        .collect();

    let mut resolved = ResolvedWebStyle::resolve(&entries, &[]);
    // Every declared field in uses.toml across all 9 categories must appear either in `used_fields` or in `not_followed`.
    for (cat, fields) in &uses.category {
        let used = resolved.used_fields.get(cat);
        for fid in fields.keys() {
            let is_used = used.is_some_and(|u| u.contains(fid));
            let is_nf = resolved
                .not_followed
                .iter()
                .any(|nf| &nf.category == cat && &nf.field == fid);
            assert!(
                is_used || is_nf,
                "field {cat}.{fid} from uses.toml was neither used nor reported in notFollowed"
            );
        }
    }

    resolved.brand.display_name = Some("Coverage Brand".to_owned());
    resolved.brand.short_name = Some("CV".to_owned());
    resolved.brand.slogan = Some("Verified styles".to_owned());

    // Verify key style fields materialize in rendered HTML/CSS output.
    let plan = WebPagePlan {
        work_name: "coverage".to_owned(),
        version: "0.1.0".to_owned(),
        title: "Coverage Demo".to_owned(),
        tagline: "Numbers like 1250 format".to_owned(),
        summary: "Clear page summary.".to_owned(),
        language: "en".to_owned(),
        page_role: "landing".to_owned(),
        style: resolved,
        catalogue_sections: Vec::new(),
        project: None,
        hero: None,
        sections: vec![PlannedSection {
            id: "overview".to_owned(),
            title: "Overview".to_owned(),
            role: "feature".to_owned(),
            paragraphs: vec!["Paragraph text.".to_owned()],
            items: Vec::new(),
            metrics: vec![WebMetric {
                value: serde_json::json!(1250),
                label: "items".to_owned(),
                unit: None,
            }],
            code: None,
            cta: Vec::new(),
            figures: Vec::new(),
        }],
        redirects: Vec::new(),
        cache_max_age_seconds: 300,
        footer_note: None,
        alt: None,
        card_eyebrow: "COVERAGE".to_owned(),
        card_title: "Coverage Demo".to_owned(),
        card_tagline: "Verified styles".to_owned(),
        card_footer: "coverage".to_owned(),
        marks: Vec::new(),
        files: Default::default(),
        held: Default::default(),
    };
    let out = render_plan(&crate::drawable(&plan)).expect("render coverage plan");
    let html = String::from_utf8(out.page).expect("utf8 html");
    assert!(html.contains("--border-w: 0px"));
    assert!(html.contains("--accent-text: #112233"));
    assert!(html.contains("radial-gradient("));
    assert!(html.contains("--pad-card: 1.35rem 1.5rem"));
    assert!(html.contains("text-decoration: underline 2px var(--accent)"));
    assert!(html.contains("transition-duration: 0.001ms !important"));
    assert!(html.contains(r#"name="twitter:card" content="summary_large_image""#));
    assert!(html.contains(r#"type="application/ld+json""#));
    assert!(html.contains(":root[data-theme=\"dark\"]"));
    assert!(html.contains("--graphic-polarity: dark"));
    assert!(html.contains("--motion-reveal: item-a"));
    assert!(html.contains("min-height: 75vh;"));
    assert!(html.contains(".page-sidebar { display: none; }"));
    assert!(html.contains("1,250"));
    assert!(html.contains("journey-panel"));
    assert!(html.contains("page-sidebar"));
}

#[test]
fn custom_dark_look_tokens_survive_in_root_and_data_theme_dark() {
    let custom_dark = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {
            "look": {
                "piece": "cdsl",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "slate",
                "resolved": "slate",
                "about": "custom dark look",
                "state": "agreed",
                "fields": [
                    { "id": "polarity", "value": "dark", "level": "entry", "about": "polarity" },
                    { "id": "ground", "value": "#0f172a", "level": "entry", "about": "ground" },
                    { "id": "ink", "value": "#f8fafc", "level": "entry", "about": "ink" },
                    { "id": "accent", "value": "#38bdf8", "level": "entry", "about": "accent" }
                ],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    let entries: BTreeMap<String, EntryView> = custom_dark
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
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
            )
        })
        .collect();
    let resolved = ResolvedWebStyle::resolve(&entries, &[]);
    assert_eq!(resolved.ground, "#0f172a");
    assert_eq!(resolved.look.dark_ground, "#0f172a");
    assert_eq!(resolved.look.dark_ink, "#f8fafc");
    assert_eq!(resolved.look.dark_accent, "#38bdf8");

    let plan = WebPagePlan {
        work_name: "customdark".to_owned(),
        version: "0.1.0".to_owned(),
        title: "Dark Custom Page".to_owned(),
        tagline: "Dark custom CSS tokens".to_owned(),
        summary: "Dark custom CSS tokens.".to_owned(),
        language: "en".to_owned(),
        page_role: "landing".to_owned(),
        style: resolved,
        catalogue_sections: Vec::new(),
        project: None,
        hero: None,
        sections: vec![PlannedSection {
            id: "s1".to_owned(),
            title: "Section".to_owned(),
            role: "feature".to_owned(),
            paragraphs: vec!["Dark content.".to_owned()],
            items: Vec::new(),
            metrics: Vec::new(),
            code: None,
            cta: Vec::new(),
            figures: Vec::new(),
        }],
        redirects: Vec::new(),
        cache_max_age_seconds: 60,
        footer_note: None,
        alt: None,
        card_eyebrow: "DARK".to_owned(),
        card_title: "Dark Custom Page".to_owned(),
        card_tagline: "Dark custom CSS tokens".to_owned(),
        card_footer: "customdark".to_owned(),
        marks: Vec::new(),
        files: Default::default(),
        held: Default::default(),
    };
    let out = render_plan(&crate::drawable(&plan)).expect("render custom dark plan");
    let html = String::from_utf8(out.page).unwrap();
    let dark_start = html.find(":root[data-theme=\"dark\"] {").unwrap();
    let dark_end = dark_start + html[dark_start..].find('}').unwrap();
    let dark_block = &html[dark_start..dark_end];
    assert!(dark_block.contains("--bg: #0f172a;"), "{dark_block}");
    assert!(dark_block.contains("--fg: #f8fafc;"), "{dark_block}");
    assert!(dark_block.contains("--accent: #38bdf8;"), "{dark_block}");

    let light_start = html.find(":root[data-theme=\"light\"] {").unwrap();
    let light_end = light_start + html[light_start..].find('}').unwrap();
    let light_block = &html[light_start..light_end];
    assert!(light_block.contains("--bg: #ffffff;"), "{light_block}");

    // Unsafe CSS font stack tokens on brand.* must be rejected via notFollowed.
    let unsafe_brand = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {
            "brand": {
                "piece": "cdsb",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "badfont",
                "resolved": "badfont",
                "about": "unsafe font",
                "state": "agreed",
                "fields": [
                    { "id": "display-face", "value": ["</style><script>alert(1)</script>"], "level": "entry", "about": "bad" }
                ],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    let mut unsafe_entries = BTreeMap::new();
    for (cat, e) in unsafe_brand.entries() {
        unsafe_entries.insert(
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
    let resolved_unsafe = ResolvedWebStyle::resolve(&unsafe_entries, &[]);
    assert!(
        resolved_unsafe
            .not_followed
            .iter()
            .any(|nf| nf.category == "brand" && nf.field == "display-face"),
        "unsafe brand.display-face must be reported in notFollowed"
    );
    assert!(
        !resolved_unsafe
            .look
            .display_face
            .iter()
            .any(|f| f.contains("</style")),
        "unsafe brand.display-face must never enter look.display_face"
    );
}

#[test]
fn polarity_mixing_and_negated_person_words_behave_cleanly() {
    let brand_only = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {
            "brand": {
                "piece": "cdsb",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "b",
                "resolved": "b",
                "about": "brand dark",
                "state": "agreed",
                "fields": [{ "id": "polarity", "value": "dark", "level": "entry", "about": "polarity" }],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    let brand_entries: BTreeMap<String, EntryView> = brand_only
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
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
            )
        })
        .collect();
    let resolved_brand_dark = ResolvedWebStyle::resolve(&brand_entries, &[]);
    assert_eq!(resolved_brand_dark.polarity, "dark");
    assert_eq!(resolved_brand_dark.ground, "#0b1120");
    assert_eq!(resolved_brand_dark.ink, "#e2e8f0");

    let custom_brand_with_look_dark = Bundle::from_value(json!({
        "contract": 1,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {
            "brand": {
                "piece": "cdsb",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "b",
                "resolved": "b",
                "about": "brand custom",
                "state": "agreed",
                "fields": [
                    { "id": "ground", "value": "#101820", "level": "entry", "about": "ground" },
                    { "id": "ink", "value": "#f2f5f7", "level": "entry", "about": "ink" }
                ],
                "words": [],
                "examples": []
            },
            "look": {
                "piece": "cdsl",
                "commit": "1111111111111111111111111111111111111111",
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "asked": "l",
                "resolved": "l",
                "about": "look dark",
                "state": "agreed",
                "fields": [
                    { "id": "polarity", "value": "dark", "level": "entry", "about": "polarity" },
                    { "id": "accent", "value": "#93c5fd", "level": "entry", "about": "accent" }
                ],
                "words": [],
                "examples": []
            }
        }
    }))
    .unwrap();
    let mixed_entries: BTreeMap<String, EntryView> = custom_brand_with_look_dark
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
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
            )
        })
        .collect();
    let resolved_mixed = ResolvedWebStyle::resolve(&mixed_entries, &[]);
    assert_eq!(resolved_mixed.ground, "#101820");
    assert_eq!(resolved_mixed.ink, "#f2f5f7");

    let negated = vec![PersonNote {
        at: Instant::parse("2026-12-29T12:00:00Z").unwrap(),
        kind: PersonNoteKind::Order,
        text: "avoid dark backgrounds, keep it light".to_owned(),
        by: None,
        decision: None,
        chosen: None,
    }];
    let resolved_light = ResolvedWebStyle::resolve(&mixed_entries, &negated);
    assert_eq!(resolved_light.polarity, "light");
    assert_eq!(resolved_light.ground, "#ffffff");
    // Pale dark-mode accent (#93c5fd) must not remain unreadably bright on #ffffff.
    assert_ne!(resolved_light.accent, "#93c5fd");
}
