use std::path::Path;

use cgswgen::brief::{KIND_WEB, WebPageBrief, catalogue_section_names, schema_files, schema_for};
use serde_json::{Value, json};

#[test]
fn brief_schema_and_validation_reject_all_faults() {
    let schema = schema_for(KIND_WEB).expect("schema_for");
    let validator = jsonschema::validator_for(&schema).expect("valid json schema");
    let valid = json!({
        "title": "Demo Page",
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        },
        "catalogue": ["nav.bar", "header.split", "does.points", "footer.full"]
    });
    assert!(validator.validate(&valid).is_ok());

    let map = valid.as_object().unwrap().clone();
    let parsed = WebPageBrief::from_map(&map, false).expect("valid brief parses");
    assert_eq!(parsed.title.as_deref(), Some("Demo Page"));

    let bad = json!({
        "title": "",
        "catalogue": ["nonexistent.section"],
        "redirects": [{ "from": "relative", "to": "", "status": 200 }],
        "rights": { "holder": "", "license": "", "territories": [], "audience": "" }
    });
    let bad_map = bad.as_object().unwrap().clone();
    let err = WebPageBrief::from_map(&bad_map, false).expect_err("invalid brief refused");
    for needle in [
        "rights.holder",
        "rights.license",
        "rights.territories",
        "title",
        "catalogue",
        "redirects[0]",
    ] {
        assert!(
            err.reason.contains(needle),
            "missing fault {needle} in {:?}",
            err.reason
        );
    }

    let edge_bad = json!({
        "title": "Bad",
        "hero": {
            "imagePart": { "role": "img-a", "rough": false },
            "graphicPart": { "role": "gfx-a", "kind": "graphic.chart" }
        },
        "sections": [
            { "id": "section", "title": "Reserved ID", "paragraphs": ["ok"] }
        ],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    });
    let edge_err = WebPageBrief::from_map(edge_bad.as_object().unwrap(), true)
        .expect_err("reserved section id, conflicting visuals, and rough=false must fail");
    assert!(edge_err.reason.contains("reserved"));
    assert!(edge_err.reason.contains("at most one"));
    assert!(edge_err.reason.contains("rough"));

    // Early intake refusals: bad redirects, unsafe CTA hrefs, and invalid/cross-store inputPart.
    let early_bad = json!({
        "title": "Early Validation",
        "hero": {
            "cta": [{ "label": "Run", "href": "javascript:alert(1)" }],
            "imagePart": { "role": "hero-img" }
        },
        "redirects": [{ "from": "/old", "to": "https://demo.pages.dev/", "status": 308 }],
        "sections": [{
            "id": "sec",
            "title": "Figures",
            "figures": [
                {
                    "id": "fig-missing",
                    "caption": "Unknown dep",
                    "graphicPart": { "role": "g1", "kind": "graphic.markup", "inputPart": "typo-missing", "brief": {} }
                },
                {
                    "id": "fig-self",
                    "caption": "Self cycle",
                    "graphicPart": { "role": "g2", "kind": "graphic.markup", "inputPart": "g2", "brief": {} }
                },
                {
                    "id": "fig-cross",
                    "caption": "Cross store",
                    "graphicPart": { "role": "g3", "kind": "graphic.markup", "inputPart": "hero-img", "brief": {} }
                },
                {
                    "id": "fig-chain",
                    "caption": "Chained dep",
                    "graphicPart": { "role": "g4", "kind": "graphic.markup", "inputPart": "g1", "brief": {} }
                }
            ]
        }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    });
    let early_err = WebPageBrief::from_map(early_bad.as_object().unwrap(), false)
        .expect_err("bad redirects, js href, and invalid inputPart must fail in brief intake");
    for needle in [
        "host-relative",
        "hero.cta[0].href",
        "unknown part role",
        "cannot reference itself",
        "cross-store",
        "chained dependency",
    ] {
        assert!(
            early_err.reason.contains(needle),
            "missing early brief fault {needle:?} in {:?}",
            early_err.reason
        );
    }

    let sections = catalogue_section_names();
    assert!(sections.contains("nav.bar") && sections.contains("header.split"));
}

#[test]
fn checked_in_schema_and_orders_match_brief_validator() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    for (name, expected) in schema_files() {
        let on_disk = std::fs::read_to_string(repo_root.join("schema").join(name))
            .expect("schema file checked in");
        assert_eq!(
            on_disk, expected,
            "schema/{name} must match brief::schema_files()"
        );
    }

    let schema = schema_for(KIND_WEB).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for folder in ["orders", "line/orders"] {
        let dir = repo_root.join(folder);
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let val: Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).expect("valid order JSON");
            let brief = val["brief"].as_object().expect("order brief object");
            let rough = val["rough"].as_bool().unwrap_or(false);
            assert!(
                validator.validate(&val["brief"]).is_ok(),
                "{} failed JSON Schema validation",
                path.display()
            );
            WebPageBrief::from_map(brief, rough)
                .unwrap_or_else(|e| panic!("{} failed brief validator: {e}", path.display()));
        }
    }
}
