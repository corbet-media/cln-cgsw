//! The gate's own test: a corpus of deliberately bad pages that must all be refused, a good page
//! that must pass, and the fail-closed rule (a refused build leaves the last good page in place).
//!
//! The built pages go through the real `cwbq` (CGSW_CWBQ or on PATH) with the corpus' invented leak
//! patterns, and through the tools it takes from its own variables and the PATH (`.ci/gate.sh` sets
//! them all up). A missing one fails the test. What `cwbq` holds a page to is tested in `cwbq`.

use cgswpages::build::{self, Inputs};
use cgswpages::classify::Classifier;
use cgswpages::cwbq;
use cgswpages::facts::Facts;
use cgswpages::gate::{self, Scanners};
use cgswpages::model::{self, Catalogue, Design, PageEntry, Site, SiteHead};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn corpus() -> PathBuf {
    root().join("gate/corpus")
}

fn facts() -> Facts {
    Facts {
        name: "nixdemo".into(),
        repo: "nixdemo-corbet-ch".into(),
        org: "corbet-demo".into(),
        family: "demo".into(),
        family_title: "Corbet Demo".into(),
        description: "Bounded journals and weekly cleanup for small machines.".into(),
        version: "unreleased".into(),
        released: None,
        licence: "MIT".into(),
        language: "Nix".into(),
        platforms: vec!["x86_64-linux".into()],
        provides: vec!["NixOS module small".into()],
        updated: "2000-01-01".into(),
        commit: "c0ffee".into(),
        source: "https://git.example.org/corbet-demo/nixdemo-corbet-ch".into(),
        mirrors: vec![],
        family_url: "https://git.example.org/corbet-demo".into(),
        steps: vec![],
        readme: std::fs::read_to_string(corpus().join("README.fixture.md"))
            .expect("fixture readme"),
    }
}

fn page(path: &Path) -> model::PageData {
    let text = std::fs::read_to_string(path).expect("page file");
    let token = ["ghp", "_", "R7xK2mQ9vL4pT8wN3bY6cH1jF5dS0aZ2eG7u"].concat();
    model::parse_page(&text.replace("@@TOKEN@@", &token)).expect("yaml")
}

fn expect(path: &Path) -> String {
    let first = std::fs::read_to_string(path)
        .expect("page file")
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    first.trim_start_matches("# expect: ").trim().to_owned()
}

fn site() -> Site {
    Site {
        site: SiteHead {
            address: "{name}.{family}.dev.example".into(),
            short: vec![],
            design_rev: String::new(),
        },
        page: vec![entry()],
    }
}

fn entry() -> PageEntry {
    PageEntry {
        name: "nixdemo".into(),
        repo: "corbet-demo/nixdemo-corbet-ch".into(),
        meta: "demo".into(),
    }
}

fn scanners() -> Scanners {
    Scanners {
        cwbq: Some(cwbq::program().expect("cwbq must be on PATH or in CGSW_CWBQ")),
        patterns: Some(corpus().join("leak-patterns.test.txt")),
        classifier: Classifier::Command(corpus().join("classifier/no.sh")),
        allow_values: vec![],
    }
}

fn sorted(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(corpus().join(dir))
        .expect("dir")
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

#[test]
fn the_good_page_passes_the_form_gate() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let f = gate::check_form(
        &cat,
        &design.metas["demo"],
        &facts(),
        &page(&corpus().join("good.yaml")),
        &design.shapes.forbid,
    );
    assert!(f.is_empty(), "{f:#?}");
}

#[test]
fn every_bad_page_of_the_corpus_is_refused_for_its_own_reason() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let bad = sorted("bad");
    assert!(bad.len() >= 14);
    for p in bad {
        let f = gate::check_form(
            &cat,
            &design.metas["demo"],
            &facts(),
            &page(&p),
            &design.shapes.forbid,
        );
        let want = expect(&p);
        assert!(
            f.iter().any(|x| x.rule == want),
            "{}: expected {want}, got {f:#?}",
            p.display()
        );
    }
}

#[test]
fn bad_output_is_refused_by_the_scanners_and_the_last_good_page_stays() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let site = site();
    let sc = scanners();
    let inp = Inputs {
        cat: &cat,
        design: &design,
        site: &site,
        scanners: &sc,
        version: "test",
    };
    let out = std::env::temp_dir().join(format!("cgsw-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let good = build::build_page(
        &inp,
        &entry(),
        &facts(),
        &page(&corpus().join("good.yaml")),
        None,
        &[],
        &out,
    )
    .expect("builds");
    assert!(good.published, "{:#?}", good.findings);
    let card = std::fs::read(out.join(&good.host).join("card.png"))
        .expect("a published page has its preview card");
    assert_eq!(&card[..8], b"\x89PNG\r\n\x1a\n");
    assert!(
        std::fs::read_to_string(out.join(&good.host).join("index.html"))
            .expect("page")
            .contains(&format!("content=\"https://{}/card.png\"", good.host))
    );
    let live = out.join(&good.host).join("index.html");
    let before = std::fs::read_to_string(&live).expect("live page");
    for p in sorted("badout") {
        let r =
            build::build_page(&inp, &entry(), &facts(), &page(&p), None, &[], &out).expect("runs");
        let want = expect(&p);
        assert!(
            !r.published && r.findings.iter().any(|x| x.rule == want),
            "{}: expected {want}, got {:#?}",
            p.display(),
            r.findings
        );
        assert_eq!(
            std::fs::read_to_string(&live).expect("live page"),
            before,
            "{}: the last good page must stay",
            p.display()
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn the_report_of_cwbq_is_read_for_a_built_folder() {
    let sc = scanners();
    let good = gate::check_site(&corpus().join("render/good"), &sc);
    assert!(good.is_empty(), "{good:#?}");
    let bad = gate::check_site(&corpus().join("render/overflow"), &sc);
    assert!(
        bad.iter().any(|f| f.rule == "overflow" && f.layer() == "c"),
        "{bad:#?}"
    );
}

#[test]
fn a_page_without_a_classifier_is_held_and_nothing_else_stops_it() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let site = site();
    let sc = Scanners {
        classifier: Classifier::Refuse,
        ..scanners()
    };
    let inp = Inputs {
        cat: &cat,
        design: &design,
        site: &site,
        scanners: &sc,
        version: "test",
    };
    let out = std::env::temp_dir().join(format!("cgsw-held-{}", std::process::id()));
    let r = build::build_page(
        &inp,
        &entry(),
        &facts(),
        &page(&corpus().join("good.yaml")),
        None,
        &[],
        &out,
    )
    .expect("runs");
    assert!(
        !r.published && build::held(&r.findings),
        "{:#?}",
        r.findings
    );
    assert!(!out.join(&r.host).exists(), "a held page is not published");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_missing_scanner_refuses_the_page() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let site = site();
    let none = Scanners::default();
    let inp = Inputs {
        cat: &cat,
        design: &design,
        site: &site,
        scanners: &none,
        version: "test",
    };
    let out = std::env::temp_dir().join(format!("cgsw-noscan-{}", std::process::id()));
    let r = build::build_page(
        &inp,
        &entry(),
        &facts(),
        &page(&corpus().join("good.yaml")),
        None,
        &[],
        &out,
    )
    .expect("runs");
    assert!(!r.published && r.findings.iter().any(|x| x.rule == "scanner"));
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn every_section_of_the_catalogue_reads_only_look_tokens() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    assert!(cat.sections.len() >= 18);
    for s in cat.sections.values() {
        assert!(
            gate::check_section_css(&s.name, &s.css).is_empty(),
            "{}",
            s.name
        );
    }
    assert!(gate::check_section_css("platform", &cat.platform_css).is_empty());
}

#[test]
fn the_contacts_declaration_renders_every_declared_channel_and_the_project_mail() {
    let cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    let v = build::contact_view(&cat.contacts, &design, "nixdemo").expect("view");
    let mail = &cat.contacts.project.as_ref().expect("project mail").email;
    assert_eq!(
        v["project"]["text"],
        mail.replace("{project}", "nixdemo"),
        "the project name, never the forge suffix"
    );
    assert_eq!(v["booking"]["kind"], "calendar");
    let all = v["all"].as_array().expect("list");
    assert_eq!(
        all.len(),
        1 + cat.contacts.social.len() + 3,
        "project mail, every social channel, phone, mail, place"
    );
    for value in build::contact_values(&cat.contacts, "nixdemo") {
        assert!(
            all.iter().any(|c| c["text"] == value.as_str()),
            "{value} is declared but not rendered"
        );
    }
}

#[test]
fn a_channel_kind_the_design_does_not_know_is_refused() {
    let mut cat = Catalogue::load(&root()).expect("catalogue");
    let design = Design::load(&corpus().join("design")).expect("design");
    cat.contacts
        .social
        .insert("carrierpigeon".into(), "https://example.org/coo".into());
    assert_eq!(
        build::contact_view(&cat.contacts, &design, "x")
            .unwrap_err()
            .rule,
        "contact"
    );
}
