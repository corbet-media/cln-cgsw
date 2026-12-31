use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::CONTRACT;
use serde_json::{json, Value};

fn temp_dir(label: &str) -> std::path::PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("cgsw-cli-test-{label}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn cgsw_cli_keeps_old_facts_serves_declaration_schema_and_runs_via_cli_tools() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let cgsw_bin = Path::new(env!("CARGO_BIN_EXE_cgsw"));
    let catalogue_bin = std::env::var_os("CGSW_TOOL_CATALOGUE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| cgsw_bin.parent().unwrap().join("cgsw-catalogue"));
    assert!(
        catalogue_bin.is_file(),
        "expected cgsw-catalogue at {} (run `cargo build --bins` first)",
        catalogue_bin.display()
    );

    let decl_out = Command::new(cgsw_bin)
        .arg("declaration")
        .output()
        .expect("run cgsw declaration");
    assert!(
        decl_out.status.success(),
        "declaration exited {:?}",
        decl_out.status
    );
    let decl: Value = serde_json::from_slice(&decl_out.stdout).expect("declaration json");
    assert_eq!(decl["letter"], "w");

    let schema_out = Command::new(cgsw_bin)
        .args(["schema", "web.page"])
        .output()
        .expect("run cgsw schema web.page");
    assert!(schema_out.status.success());
    let _: Value = serde_json::from_slice(&schema_out.stdout).expect("schema json");

    let index_out = Command::new(cgsw_bin)
        .args(["index", "--catalogue"])
        .arg(repo_root)
        .output()
        .expect("run legacy cgsw index");
    assert!(
        index_out.status.success(),
        "legacy cgsw index must stay working: {}",
        String::from_utf8_lossy(&index_out.stderr)
    );
    let idx: Value = serde_json::from_slice(&index_out.stdout).expect("index json");
    assert!(
        idx.get("header").is_some(),
        "index output keeps header sections"
    );

    // End-to-end `cgsw run` CLI test invoking real `cgsw-catalogue` over `CliTools`,
    // with unnamed order + ampersand title + CGSW_CLASSIFIER + CGSW_CWBQ.
    let tmp = temp_dir("cli-run");
    let store = tmp.join("cgsw");
    let bin_dir = tmp.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let make_decl = |letter: &str, kinds: &[&str]| {
        let decl = cgs::noun::Declaration {
            contract: CONTRACT,
            letter: letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: kinds
                .iter()
                .map(|k| cgs::noun::KindDecl {
                    kind: (*k).to_owned(),
                    brief: json!({}),
                    styles: cgs::noun::Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: cgs::noun::Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: Vec::new(),
                    rough: true,
                })
                .collect(),
            checks: Vec::new(),
        };
        serde_json::to_string(&decl).unwrap()
    };
    let cgst_decl = make_decl("t", &["text.passage", "text.short", "text.script"]);
    let cgsi_decl = make_decl("i", &["image.picture"]);
    let cgsg_decl = make_decl(
        "g",
        &[
            "graphic.chart",
            "graphic.diagram",
            "graphic.icon",
            "graphic.card",
            "graphic.markup",
        ],
    );
    for (piece, decl_json) in [
        ("cgst", cgst_decl),
        ("cgsi", cgsi_decl),
        ("cgsg", cgsg_decl),
    ] {
        std::fs::create_dir_all(tmp.join(piece)).unwrap();
        let stub_prog = bin_dir.join(piece);
        std::fs::write(
            &stub_prog,
            format!("#!/bin/sh\nprintf '%s\\n' '{decl_json}'\n"),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub_prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let combined_path = match std::env::var_os("PATH") {
        Some(prev) => {
            let mut joined = std::ffi::OsString::from(&bin_dir);
            joined.push(":");
            joined.push(prev);
            joined
        }
        None => std::ffi::OsString::from(&bin_dir),
    };
    let door_file = tmp.join("bundle.json");
    // As a real door hands it over: the answer, and the files of its fonts beside it.
    cgs_testfonts::save(&door_file, &json!({
            "contract": CONTRACT,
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
                    "about": "b",
                    "state": "agreed",
                    "fields": [
                        { "id": "display-name", "value": "Locks & Keys Studio", "level": "entry", "about": "name" },
                        { "id": "short-name", "value": "LKS", "level": "entry", "about": "short" },
                        { "id": "slogan", "value": "Deterministic pages without runtime state", "level": "entry", "about": "slogan" },
                        { "id": "min-size-px", "value": 24, "level": "entry", "about": "mark size" }
                    ],
                    "words": [],
                    "examples": []
                }
            }
        }), &[]).unwrap();
    let order_file = tmp.join("order.json");
    std::fs::write(
        &order_file,
        serde_json::to_vec(&json!({
            "contract": CONTRACT,
            "order": "0194b1a0-0000-7000-8000-000000000077",
            "kind": "web.page",
            "brief": {
                "title": "Locks & Keys",
                "tagline": "Simple standalone HTML check",
                "sections": [{ "id": "intro", "title": "Intro", "paragraphs": ["Verified standalone output."] }],
                "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
            },
            "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
        }))
        .unwrap(),
    )
    .unwrap();

    let classifier_no = repo_root.join("gate/corpus/classifier/no.sh");
    let run_out = Command::new(cgsw_bin)
        .env("PATH", &combined_path)
        .env("CGSW_TOOL_CATALOGUE", &catalogue_bin)
        .env("CGSW_CLASSIFIER", &classifier_no)
        .args(["run", "--order"])
        .arg(&order_file)
        .args(["--store"])
        .arg(&store)
        .args(["--door"])
        .arg(&door_file)
        .output()
        .expect("run cgsw run cli");
    assert!(
        run_out.status.success(),
        "cgsw run exited {:?}: {}\n{}",
        run_out.status,
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );
    let outcome: Value = serde_json::from_slice(&run_out.stdout).expect("outcome JSON");
    assert_eq!(outcome["state"], "made");
    assert!(
        outcome["unprovenChecks"]
            .as_array()
            .is_some_and(|arr| !arr.iter().any(|u| u["check"] == "w.classifier")),
        "w.classifier must measure and pass when CGSW_CLASSIFIER=no.sh is configured"
    );

    // Place hype inside section copy and run with CGSW_CLASSIFIER=yes.sh -> must refuse.
    let hype_order_file = tmp.join("hype-order.json");
    std::fs::write(
        &hype_order_file,
        serde_json::to_vec(&json!({
            "contract": CONTRACT,
            "order": "0194b1a0-0000-7000-8000-000000000078",
            "kind": "web.page",
            "work": "hype-check",
            "brief": {
                "title": "Hype Check",
                "tagline": "Clean tagline",
                "sections": [{ "id": "intro", "title": "Intro", "paragraphs": ["Overstated claim buried in section copy."] }],
                "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
            },
            "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
        }))
        .unwrap(),
    )
    .unwrap();
    let classifier_yes = repo_root.join("gate/corpus/classifier/yes.sh");
    let hype_out = Command::new(cgsw_bin)
        .env("PATH", &combined_path)
        .env("CGSW_TOOL_CATALOGUE", &catalogue_bin)
        .env("CGSW_CLASSIFIER", &classifier_yes)
        .args(["run", "--order"])
        .arg(&hype_order_file)
        .args(["--store"])
        .arg(&store)
        .args(["--door"])
        .arg(&door_file)
        .output()
        .unwrap();
    let hype_val: Value = serde_json::from_slice(&hype_out.stdout).expect("hype outcome JSON");
    assert_eq!(
        hype_val["state"], "abandoned",
        "classifier yes.sh must reject section-copy claim: {hype_val}"
    );

    // What `cgsw` hands to `cwbq`, seen by a stand-in: the private patterns with the declared
    // allowances (for `who.card` without `brief.project`, the address that HTML really renders)
    // and the round's design, in one run that answers all three checks.
    let patterns_file = tmp.join("patterns.txt");
    std::fs::write(&patterns_file, "sysmail [A-Za-z0-9_+.-]+@sys\\.[a-z.]+\n").unwrap();
    let asked_file = tmp.join("asked.jsonl");
    let cwbq = tmp.join("cwbq-stand-in");
    std::fs::write(
        &cwbq,
        r#"#!/usr/bin/env python3
import json, os, re, sys
design = json.load(sys.stdin) if "--design" in sys.argv else None
with open(os.environ["ASKED"], "a") as asked:
    asked.write(json.dumps({"argv": sys.argv[1:], "design": design}) + "\n")
pat_text = open(os.environ["CWBQ_LEAK_PATTERNS"], encoding="utf-8").read()
allows = [l.split(None, 2)[2] for l in pat_text.splitlines() if l.startswith("@allow-line ")]
html = open(sys.argv[2] + "/index.html", encoding="utf-8").read()
leaked = [v for v in re.findall(r"[A-Za-z0-9_+.-]+@sys\.[a-z.]+", html)
          if not any(re.fullmatch(a, v) for a in allows)]
checks = [{"id": i, "state": "passed", "who": "code"} for i in ("cwbq.secret", "cwbq.overflow")]
checks.append({"id": "cwbq.leak", "state": "failed" if leaked else "passed", "who": "code"})
# A model's question is the root's to ask: it must not hold the page here.
checks.append({"id": "cdsq.brand.slogan", "state": "unproven", "who": "model"})
print(json.dumps({"contract": 1, "checks": checks}))
"#,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cwbq, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let pieces = tmp.join("pieces");
    std::fs::create_dir_all(pieces.join("cdsq/checks")).unwrap();
    std::fs::write(
        pieces.join("cdsq/checks/brand.toml"),
        r#"contract = 1
category = "brand"

[[check]]
field = "min-size-px"
who = "code"
how = "the mark is measured on the page"
measure = "ui.target_size"
kept = "The mark is not smaller."

[[check]]
field = "slogan"
who = "model"
how = "looked at"
ask = "Is the slogan there?"
kept = "The slogan is there."
"#,
    )
    .unwrap();
    let who_order_file = tmp.join("who-order.json");
    std::fs::write(
        &who_order_file,
        serde_json::to_vec(&json!({
            "contract": CONTRACT,
            "order": "0194b1a0-0000-7000-8000-000000000079",
            "kind": "web.page",
            "work": "who-card-test",
            "brief": {
                "title": "Public Contact Page",
                "catalogue": ["who.card"],
                "sections": [{ "id": "about", "title": "About", "paragraphs": ["Public contact details."] }],
                "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
            },
            "requestedAt": "2026-12-29T12:00:00+00:00[UTC]"
        }))
        .unwrap(),
    )
    .unwrap();
    let leak_pass = Command::new(cgsw_bin)
        .current_dir(repo_root)
        .env("PATH", &combined_path)
        .env("CGSW_TOOL_CATALOGUE", &catalogue_bin)
        .env("CGSW_CWBQ", &cwbq)
        .env("ASKED", &asked_file)
        .env("CGSW_LEAK_PATTERNS", &patterns_file)
        .args(["run", "--order"])
        .arg(&who_order_file)
        .args(["--store"])
        .arg(&store)
        .args(["--door"])
        .arg(&door_file)
        .args(["--pieces"])
        .arg(&pieces)
        .output()
        .unwrap();
    assert!(
        leak_pass.status.success(),
        "who.card must pass cleanly: {}\n{}",
        String::from_utf8_lossy(&leak_pass.stdout),
        String::from_utf8_lossy(&leak_pass.stderr)
    );
    let leak_pass_val: Value = serde_json::from_slice(&leak_pass.stdout).unwrap();
    let unproven = &leak_pass_val["unprovenChecks"];
    for id in ["w.leak_scan", "w.secrets", "w.render"] {
        assert!(
            unproven
                .as_array()
                .is_some_and(|all| !all.iter().any(|u| u["check"] == id)),
            "cwbq answers {id}: {leak_pass_val}"
        );
    }
    let asked: Vec<Value> = std::fs::read_to_string(&asked_file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(asked.len(), 1, "one run for the three checks: {asked:?}");
    let argv = asked[0]["argv"].as_array().expect("the call");
    assert!(
        argv.windows(2)
            .any(|w| w[0] == "--served" && w[1] == "/mcp"),
        "the host answers /mcp, so a link to it is no dead one: {argv:?}"
    );
    let design = &asked[0]["design"];
    assert_eq!(design["contract"], 1);
    let mark = design["checks"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["id"] == "cdsq.brand.min-size-px"))
        .expect("the code check that no check of cgsw answers");
    assert_eq!(mark["who"], "code");
    assert_eq!(mark["value"], 24);
    assert_eq!(mark["measure"], "ui.target_size");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// The root answers it; this program chooses its commands itself and must pass the word on.
#[test]
fn the_program_says_its_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_cgsw"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("cgsw "),
        "{out:?}"
    );
}
