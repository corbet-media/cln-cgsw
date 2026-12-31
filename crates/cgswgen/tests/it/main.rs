mod briefs;
mod generator_and_checks;
mod plan_and_render;
mod style;

use std::collections::BTreeMap;

use cgs::door::{Bundle, Door, FileDoor, Query};
use cgs::faces::Fonts;
use cgswgen::design_files;
use cgswgen::plan::WebPagePlan;
use serde_json::{Value, json};

/// A door's `answer` as a real one hands it over: saved with the test fonts and read back.
fn bundle_with_fonts(answer: &Value, query: &Query) -> cgs::Result<Bundle> {
    bundle_with(answer, query, &[])
}

/// [`bundle_with_fonts`] with files of entries: category, name, bytes.
fn bundle_with(
    answer: &Value,
    query: &Query,
    files: &[(&str, &str, &[u8])],
) -> cgs::Result<Bundle> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cgsw-gen-door-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("door.json");
    cgs_testfonts::save(&saved, answer, files).unwrap();
    let bundle = FileDoor::new(saved).bundle(query);
    let _ = std::fs::remove_dir_all(dir);
    bundle
}

/// The plan with the test fonts taken, as the generator takes a design's before the engine draws.
fn drawable(plan: &WebPagePlan) -> WebPagePlan {
    drawable_with(plan, &[])
}

/// [`drawable`] with these files in the design: category, name, bytes.
fn drawable_with(plan: &WebPagePlan, files: &[(&str, &str, &[u8])]) -> WebPagePlan {
    let answer = json!({
        "contract": cgs::CONTRACT,
        "query": { "kind": "web.page" },
        "layers": [],
        "pieces": [],
        "entries": {}
    });
    let query = Query {
        kind: "web.page".to_owned(),
        files: true,
        ..Query::default()
    };
    let bundle = bundle_with(&answer, &query, files).unwrap();
    let fonts = Fonts::new(&bundle, &BTreeMap::new()).unwrap();
    let mut plan = plan.clone();
    design_files::take(&mut plan, &bundle, &fonts).unwrap();
    plan
}
