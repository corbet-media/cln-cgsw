//! Putting a page together: fields, variation, rendering, outputs, MCP answers, gate.

use cgswedge::mcp::{Answers, ServerInfo};
use minijinja::Environment;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::card;
use crate::classify;
use crate::facts::{Facts, Step};
use crate::gate::{self, Finding, Scanners};
use crate::model::{Catalogue, Contacts, Design, Meta, PageData, PageEntry, Site};
use crate::vary::{self, Variation};
use crate::Error;

/// The record of a CI run of a project's `run` steps at one commit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Proof {
    pub commit: String,
    pub at: String,
    pub steps: Vec<ProvenStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProvenStep {
    pub code: String,
    pub exit: i32,
}

/// The steps that may be served: `run` steps with a passing proof at the facts' commit, and the
/// `config` snippets of a project whose run steps all passed. Unproven steps are never served.
pub fn proven_steps(facts: &Facts, proof: Option<&Proof>) -> Vec<Step> {
    let Some(p) = proof.filter(|p| p.commit == facts.commit && !facts.commit.is_empty()) else {
        return vec![];
    };
    let passed = |code: &str| p.steps.iter().any(|s| s.code == code && s.exit == 0);
    let runs: Vec<&Step> = facts.steps.iter().filter(|s| s.kind == "run").collect();
    let all_runs_pass = !runs.is_empty() && runs.iter().all(|s| passed(&s.code));
    facts
        .steps
        .iter()
        .filter(|s| {
            if s.kind == "run" {
                passed(&s.code)
            } else {
                all_runs_pass
            }
        })
        .cloned()
        .collect()
}

/// The facts as published: without the README (it is the source, not the page) and without the
/// last-change date (activity dates are private; the leak scan refuses them).
pub fn public_facts(facts: &Facts) -> Map<String, Value> {
    let mut m = match serde_json::to_value(facts) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    };
    m.remove("readme");
    m.remove("updated");
    m
}

/// A sibling page of the same group, for the family sections.
#[derive(Debug, Clone, Serialize)]
pub struct Sibling {
    pub name: String,
    pub url: String,
    pub description: String,
}

/// A page that only the classifier layer stopped: everything else passed, it waits for a judge.
pub fn held(findings: &[Finding]) -> bool {
    !findings.is_empty() && findings.iter().all(|f| f.rule == "classifier")
}

/// What one page build produced.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub name: String,
    pub host: String,
    pub variation: Option<Variation>,
    pub findings: Vec<Finding>,
    pub published: bool,
}

/// The contacts declaration as sections, MCP and llms.txt read it: the project mail, the booking
/// link, the person's lines (phone, mail, location) and the channels, each with label and icon.
pub fn contact_view(contacts: &Contacts, design: &Design, project: &str) -> Result<Value, Error> {
    let kind = |k: &str| {
        design.kinds.get(k).ok_or_else(|| {
            Error::new(
                "contact",
                format!("channel kind {k} has no label and icon in the design"),
            )
        })
    };
    let icon =
        |k: &str| -> Result<String, Error> { Ok(format!("/assets/icons/{}", kind(k)?.icon)) };
    let link = |k: &str, v: &str| -> Result<Value, Error> {
        Ok(match &kind(k)?.link {
            Some(p) => json!(format!("{p}{v}")),
            None => Value::Null,
        })
    };
    let mut all = Vec::new();
    let project = match &contacts.project {
        Some(p) => {
            let addr = p.email.replace("{project}", project);
            let v = json!({ "kind": "email", "label": "Project mail", "text": addr, "url": format!("mailto:{addr}"), "icon": icon("email")? });
            all.push(v.clone());
            v
        }
        None => Value::Null,
    };
    let booking = match contacts.social.get("calendar") {
        Some(url) => {
            let v = json!({ "kind": "calendar", "label": kind("calendar")?.label, "text": url, "url": url, "icon": icon("calendar")? });
            all.push(v.clone());
            v
        }
        None => Value::Null,
    };
    let h = &contacts.header;
    let mut people = Vec::new();
    for (k, v) in [
        ("phone", &h.phone),
        ("email", &h.email),
        ("location", &h.location),
    ] {
        let item = json!({ "kind": k, "label": kind(k)?.label, "text": v, "url": link(k, v)?, "icon": icon(k)? });
        all.push(item.clone());
        people.push(item);
    }
    let mut channels = Vec::new();
    for (k, url) in contacts
        .social
        .iter()
        .filter(|(k, _)| k.as_str() != "calendar")
    {
        let item = json!({ "kind": k, "label": kind(k)?.label, "text": url, "url": url, "icon": icon(k)? });
        all.push(item.clone());
        channels.push(item);
    }
    Ok(
        json!({ "project": project, "booking": booking, "people": people, "channels": channels, "all": all }),
    )
}

/// Every value the contacts declaration makes public on a page: the leak scan allows exactly these.
pub fn contact_values(contacts: &Contacts, project: &str) -> Vec<String> {
    let h = &contacts.header;
    let mut v = vec![h.phone.clone(), h.email.clone(), h.location.clone()];
    v.extend(contacts.social.values().cloned());
    if let Some(p) = &contacts.project {
        v.push(p.email.replace("{project}", project));
    }
    v
}

/// All derived values a section may need, under their field names.
fn derived(facts: &Facts, site: &Site, contact: Value, siblings: &[Sibling]) -> Map<String, Value> {
    let mut m = Map::new();
    let host = site.host(&facts.name, &facts.family);
    for (k, v) in [
        ("name", json!(facts.name)),
        ("family", json!(facts.family)),
        ("family_title", json!(facts.family_title)),
        ("description", json!(facts.description)),
        ("version", json!(facts.version)),
        ("released", json!(facts.released)),
        ("licence", json!(facts.licence)),
        ("language", json!(facts.language)),
        ("platforms", json!(facts.platforms)),
        ("provides", json!(facts.provides)),
        ("source", json!(facts.source)),
        ("mirrors", json!(facts.mirrors)),
        ("family_url", json!(facts.family_url)),
        ("siblings", json!(siblings)),
        ("contact", json!(contact)),
        ("mcp_url", json!(format!("https://{host}/mcp"))),
    ] {
        m.insert(k.into(), v);
    }
    m
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// The MCP answers of one project page: the page's what, why, where and who, plus how to apply.
pub fn answers(
    facts: &Facts,
    f: &Map<String, Value>,
    steps: &[Step],
    proof: Option<&Proof>,
    version: &str,
) -> Answers {
    let name = &facts.name;
    let points: Vec<String> = f["points"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| format!("- {}: {}", text(&p["title"]), text(&p["text"])))
                .collect()
        })
        .unwrap_or_default();
    let reasons: Vec<String> = f["reasons"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| format!("- {}", text(&r["text"])))
                .collect()
        })
        .unwrap_or_default();
    let what = format!(
        "{name}: {}\n\n{}\n\nWhat it gives you:\n{}\n\nWhy use it: {}\n{}",
        text(&f["tagline"]),
        text(&f["what"]),
        points.join("\n"),
        text(&f["problem"]),
        reasons.join("\n")
    );
    let steps_text = if steps.is_empty() {
        format!(
            "No proven steps at commit {} yet; read the README at {}.",
            facts.commit, facts.source
        )
    } else {
        let at = proof
            .map(|p| format!(" (proven by a run at commit {} on {})", p.commit, p.at))
            .unwrap_or_default();
        let body: Vec<String> = steps
            .iter()
            .map(|s| format!("{}:\n```\n{}\n```", s.title, s.code))
            .collect();
        format!("Steps{at}:\n\n{}", body.join("\n\n"))
    };
    let apply = format!(
        "How to apply {name}\n\n{}\n\n{steps_text}\n\nNot for: {}",
        text(&f["apply"]),
        text(&f["notfor"])
    );
    let mirrors: Vec<String> = facts
        .mirrors
        .iter()
        .map(|m| format!("- {}: {}", m.name, m.url))
        .collect();
    let sibs: Vec<String> = f["siblings"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    format!(
                        "- {}: {} ({})",
                        text(&s["name"]),
                        text(&s["description"]),
                        text(&s["url"])
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let where_ = format!(
        "Source: {}\nCopies:\n{}\nFamily: {} ({})\nSiblings:\n{}",
        facts.source,
        mirrors.join("\n"),
        facts.family_title,
        facts.family_url,
        sibs.join("\n")
    );
    let contact: Vec<String> = f["contact"]["all"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| format!("- {}: {}", text(&c["label"]), text(&c["text"])))
                .collect()
        })
        .unwrap_or_default();
    let mut m = public_facts(facts);
    m.insert("steps".into(), json!(steps));
    let machine = Value::Object(m);
    let tool = |n: &str, d: &str| json!({ "name": n, "title": d, "description": d, "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }, "annotations": { "readOnlyHint": true, "openWorldHint": false } });
    let res = |t: String, s: Value| {
        BTreeMap::from([(
            String::new(),
            json!({ "content": [{ "type": "text", "text": t }], "structuredContent": s, "isError": false }),
        )])
    };
    let mut results = BTreeMap::new();
    results.insert("what".to_owned(), res(what, json!({ "name": name, "tagline": f["tagline"], "what": f["what"], "points": f["points"], "problem": f["problem"], "reasons": f["reasons"] })));
    results.insert(
        "apply".to_owned(),
        res(
            apply,
            json!({ "apply": f["apply"], "notfor": f["notfor"], "steps": steps, "proof": proof }),
        ),
    );
    results.insert("where".to_owned(), res(where_, json!({ "source": facts.source, "mirrors": facts.mirrors, "family": facts.family_title, "family_url": facts.family_url, "siblings": f["siblings"] })));
    results.insert("contact".to_owned(), res(format!("Contact for {name}:\n{}", contact.join("\n")), json!({ "channels": f["contact"]["all"].as_array().map(|a| a.iter().map(|c| json!({ "kind": c["kind"], "label": c["label"], "value": c["text"], "url": c["url"] })).collect::<Vec<_>>()).unwrap_or_default() })));
    results.insert(
        "facts".to_owned(),
        res(
            serde_json::to_string_pretty(&machine).unwrap_or_default(),
            machine,
        ),
    );
    Answers {
        server: ServerInfo { name: name.clone(), title: format!("{name}: {}", text(&f["tagline"])), version: version.into() },
        instructions: format!("Answers about {name}. Ask in this order: `what` (what it is and why use it), `apply` (how to install and use it, with steps proven by CI), `where` (source, copies, family), `contact` (who answers). `facts` gives the machine form."),
        tools: vec![
            tool("what", &format!("What {name} is and why you would use it")),
            tool("apply", &format!("How to apply {name}: install, use, configuration, and the proven steps")),
            tool("where", &format!("Where {name} lives: source, public copies, family and sibling projects")),
            tool("contact", &format!("How to reach the author of {name}")),
            tool("facts", &format!("The facts of {name} in machine form")),
        ],
        results,
    }
}

fn env(cat: &Catalogue) -> Result<Environment<'static>, Error> {
    let mut env = Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    let err = |e: minijinja::Error| Error::new("template", e.to_string());
    env.add_template_owned("skeleton.html".to_owned(), cat.skeleton.clone())
        .map_err(err)?;
    env.add_template_owned("twin.md".to_owned(), cat.twin.clone())
        .map_err(err)?;
    for s in cat.sections.values() {
        env.add_template_owned(format!("section/{}.html", s.name), s.template.clone())
            .map_err(err)?;
    }
    Ok(env)
}

/// Everything a page build needs besides the page itself.
pub struct Inputs<'a> {
    pub cat: &'a Catalogue,
    pub design: &'a Design,
    pub site: &'a Site,
    pub scanners: &'a Scanners,
    pub version: &'a str,
}

fn write(p: &Path, s: &str) -> Result<(), Error> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::new("write", e.to_string()))?;
    }
    std::fs::write(p, s).map_err(|e| Error::new("write", format!("{}: {e}", p.display())))
}

/// The meta of an entry, with its bounds checked against the look.
pub fn meta_for<'a>(inp: &Inputs<'a>, entry: &PageEntry) -> Result<&'a Meta, Error> {
    let meta = inp
        .design
        .metas
        .get(&entry.meta)
        .ok_or_else(|| Error::new("meta", format!("no meta {}", entry.meta)))?;
    vary::check_bounds(&meta.bounds, &inp.design.shapes)?;
    for s in &meta.sections {
        if !inp.cat.sections.contains_key(s) {
            return Err(Error::new(
                "meta",
                format!("{} takes {s}, which is not in the catalogue", meta.name),
            ));
        }
    }
    Ok(meta)
}

/// Builds one page into `out/.stage/<host>`, gates it, and only on a clean gate replaces
/// `out/<host>`. A refused page leaves the last good version in place.
#[allow(clippy::too_many_arguments)]
pub fn build_page(
    inp: &Inputs,
    entry: &PageEntry,
    facts: &Facts,
    page: &PageData,
    proof: Option<&Proof>,
    siblings: &[Sibling],
    out: &Path,
) -> Result<Report, Error> {
    if inp.design.revision != inp.site.site.design_rev {
        return Err(Error::new(
            "pin",
            format!(
                "the site pins cdsw {} but the checkout is at {}",
                inp.site.site.design_rev, inp.design.revision
            ),
        ));
    }
    let meta = meta_for(inp, entry)?;
    let host = inp.site.host(&facts.name, &facts.family);
    let mut report = Report {
        name: facts.name.clone(),
        host: host.clone(),
        variation: None,
        findings: vec![],
        published: false,
    };
    let forbid = &inp.design.shapes.forbid;
    report.findings = gate::check_form(inp.cat, meta, facts, page, forbid);
    for s in &meta.sections {
        if let Some(sec) = inp.cat.sections.get(s) {
            report.findings.extend(gate::check_section_css(s, &sec.css));
        }
    }
    if !report.findings.is_empty() {
        return Ok(report);
    }
    let v = vary::vary(&meta.name, &facts.name, &meta.bounds, &inp.design.shapes)?;
    let contact = contact_view(&inp.cat.contacts, inp.design, &facts.name)?;
    let mut f = derived(facts, inp.site, contact, siblings);
    for (k, val) in page {
        f.insert(k.clone(), val.clone());
    }
    let steps = proven_steps(facts, proof);
    let env = env(inp.cat)?;
    let terr = |e: minijinja::Error| Error::new("template", format!("{e:#}"));
    // A page has a top (navigation and header), a main (every other section) and a bottom (the footer), so it carries the landmarks a screen reader needs.
    let (mut top, mut main, mut bottom) = (Vec::new(), Vec::new(), Vec::new());
    for s in &meta.sections {
        let t = env
            .get_template(&format!("section/{s}.html"))
            .map_err(terr)?;
        let html = t
            .render(minijinja::Value::from(minijinja::value::Serde(
                json!({ "f": f }),
            )))
            .map_err(terr)?;
        match inp.cat.sections.get(s).map(|x| x.decl.kind.as_str()) {
            Some("nav" | "header") => top.push(html),
            Some("footer") => bottom.push(html),
            _ => main.push(html),
        }
    }
    let url = format!("https://{host}/");
    let jsonld = json!({ "@context": "https://schema.org", "@type": "SoftwareSourceCode", "name": facts.name,
        "description": f["tagline"], "codeRepository": facts.source, "license": facts.licence,
        "programmingLanguage": facts.language, "version": facts.version, "url": url });
    let ctx = json!({ "f": f, "page": { "url": url, "host": host, "top": top, "main": main, "bottom": bottom, "jsonld": jsonld.to_string().replace('<', "\\u003c") } });
    let html = env
        .get_template("skeleton.html")
        .map_err(terr)?
        .render(minijinja::Value::from(minijinja::value::Serde(&ctx)))
        .map_err(terr)?;
    let twin = env
        .get_template("twin.md")
        .map_err(terr)?
        .render(minijinja::Value::from(minijinja::value::Serde(&ctx)))
        .map_err(terr)?;
    let mut machine = public_facts(facts);
    machine.insert("page".into(), json!(page));
    machine.insert("variation".into(), json!(v));
    machine.insert("steps".into(), json!(steps));
    machine.insert("contact".into(), f["contact"]["all"].clone());
    let ans = answers(facts, &f, &steps, proof, inp.version);
    let mut css = format!("/* platform */\n{}\n", inp.cat.platform_css);
    for s in &meta.sections {
        if let Some(sec) = inp.cat.sections.get(s) {
            css.push_str(&format!("/* {s} */\n{}\n", sec.css));
        }
    }
    let stage = out.join(".stage").join(&host);
    let _ = std::fs::remove_dir_all(&stage);
    write(&stage.join("index.html"), &html)?;
    write(&stage.join("index.md"), &twin)?;
    write(
        &stage.join("project.json"),
        &serde_json::to_string_pretty(&machine).unwrap_or_default(),
    )?;
    write(
        &stage.join("mcp/answers.json"),
        &serde_json::to_string_pretty(&ans).unwrap_or_default(),
    )?;
    write(&stage.join("llms.txt"), &llms(&facts.name, &f, &url))?;
    write(&stage.join("robots.txt"), &robots(&url))?;
    write(&stage.join("sitemap.xml"), &format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>{url}</loc></url></urlset>\n"))?;
    write(&stage.join("assets/base.css"), &inp.design.base_css)?;
    write(&stage.join("assets/sections.css"), &css)?;
    write(
        &stage.join("assets/look.css"),
        &vary::css(&v, &inp.design.shapes),
    )?;
    let mark = inp
        .design
        .marks
        .get(&facts.org)
        .or_else(|| inp.design.marks.get(&facts.family))
        .cloned()
        .unwrap_or_default();
    write(&stage.join("assets/mark.svg"), &mark)?;
    std::fs::create_dir_all(stage.join("assets/icons"))
        .map_err(|e| Error::new("write", e.to_string()))?;
    for k in inp.design.kinds.values() {
        std::fs::copy(
            inp.design.path("rules/contact/icons").join(&k.icon),
            stage.join("assets/icons").join(&k.icon),
        )
        .map_err(|e| Error::new("write", e.to_string()))?;
    }
    report.variation = Some(v);
    // The declared contact values are declared public: the leak scan allows exactly them.
    let mut scanners = inp.scanners.clone();
    scanners
        .allow_values
        .extend(contact_values(&inp.cat.contacts, &facts.name));
    // Our own rules on every output file, then `cwbq` on the folder, then the classifier on the texts: each runs only when
    // the one before it found nothing.
    report.findings = gate::check_output(&stage, forbid);
    if report.findings.is_empty() {
        report.findings = gate::check_site(&stage, &scanners);
    }
    if report.findings.is_empty() {
        report.findings = classify::check(
            &serde_json::to_value(page).unwrap_or(Value::Null),
            &facts.readme,
            &scanners.classifier,
        );
    }
    // The preview card is drawn last and only from text the gated page already shows; the scanners do not read a picture.
    if report.findings.is_empty() {
        let card = card::Card {
            name: &facts.name,
            family_title: &facts.family_title,
            tagline: f["tagline"].as_str().unwrap_or_default(),
            host: &host,
            accent: &report
                .variation
                .as_ref()
                .map(|v| v.accent_dark.clone())
                .unwrap_or_default(),
            background: &inp.design.shapes.background.dark,
        };
        match card::render(&inp.cat.card_svg, &inp.cat.fonts, &card).and_then(|png| {
            std::fs::write(stage.join("card.png"), png)
                .map_err(|e| Error::new("write", e.to_string()))
        }) {
            Ok(()) => {}
            Err(e) => report.findings.push(Finding {
                rule: "card".into(),
                at: "card.png".into(),
                detail: e.to_string(),
            }),
        }
    }
    if report.findings.is_empty() {
        let live = out.join(&host);
        let _ = std::fs::remove_dir_all(&live);
        std::fs::rename(&stage, &live).map_err(|e| Error::new("write", e.to_string()))?;
        report.published = true;
    }
    Ok(report)
}

fn llms(name: &str, f: &Map<String, Value>, url: &str) -> String {
    let contact: Vec<String> = f["contact"]["all"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| format!("- {}: {}", text(&c["label"]), text(&c["text"])))
                .collect()
        })
        .unwrap_or_default();
    format!(
        "# {name}\n\n> {}\n\n{}\n\n## MCP\n\n- [MCP endpoint]({url}mcp): tools `what`, `apply`, `where`, `contact`, `facts`; ask `what` first, then `apply`\n\n## Pages\n\n- [{name}]({url}): {}\n- [This page as Markdown]({url}index.md)\n- [Facts as JSON]({url}project.json)\n\n## Contact\n\n{}\n",
        text(&f["tagline"]), text(&f["what"]), text(&f["tagline"]), contact.join("\n")
    )
}

/// Robots: every crawler is welcome, and the AI crawlers are named so no default blocks them.
pub fn robots(url: &str) -> String {
    let named = [
        "GPTBot",
        "OAI-SearchBot",
        "ChatGPT-User",
        "ClaudeBot",
        "Claude-User",
        "Claude-SearchBot",
        "PerplexityBot",
        "Perplexity-User",
        "Google-Extended",
        "Applebot-Extended",
        "CCBot",
        "Googlebot",
        "Bingbot",
    ];
    let mut s: String = named
        .iter()
        .map(|n| format!("User-agent: {n}\nAllow: /\n\n"))
        .collect();
    s.push_str(&format!(
        "User-agent: *\nAllow: /\n\nSitemap: {url}sitemap.xml\n"
    ));
    s
}

/// The family front: no page yet, but its llms.txt and an MCP `find` over the family's projects.
pub fn family_front(
    family: &str,
    title: &str,
    pages: &[(Facts, Map<String, Value>, Answers)],
    short: bool,
    version: &str,
    out: &Path,
) -> Result<PathBuf, Error> {
    let host = if short {
        format!("{family}.corbet.ch")
    } else {
        format!("{family}.dev.corbet.ch")
    };
    let dir = out.join(&host);
    let lines: Vec<String> = pages
        .iter()
        .map(|(fa, f, _)| {
            format!(
                "- {}: {} ({})",
                fa.name,
                text(&f["tagline"]),
                text(&f["mcp_url"])
            )
        })
        .collect();
    let names: Vec<String> = pages.iter().map(|(fa, _, _)| fa.name.clone()).collect();
    let mut results = BTreeMap::new();
    results.insert("find".to_owned(), BTreeMap::from([(String::new(), json!({ "content": [{ "type": "text", "text": format!("The projects of {title}. Pick the one whose line matches your problem, then ask it `what` and `apply` with `project`:\n{}", lines.join("\n")) }], "structuredContent": { "projects": pages.iter().map(|(fa, f, _)| json!({ "name": fa.name, "tagline": f["tagline"], "mcp": f["mcp_url"] })).collect::<Vec<_>>() }, "isError": false }))]));
    let mut tools = vec![
        json!({ "name": "find", "title": format!("Which project of {title} fits your problem"), "description": format!("Lists the projects of {title}, one line each, to pick the one that fits"), "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }, "annotations": { "readOnlyHint": true } }),
    ];
    for t in ["what", "apply", "where", "contact", "facts"] {
        let mut by = BTreeMap::new();
        for (fa, _, a) in pages {
            if let Some(r) = a.results.get(t).and_then(|m| m.get("")) {
                by.insert(fa.name.clone(), r.clone());
            }
        }
        results.insert(t.to_owned(), by);
        let desc = pages
            .first()
            .and_then(|(_, _, a)| a.tools.iter().find(|x| x["name"] == t))
            .and_then(|x| x["description"].as_str())
            .unwrap_or_default()
            .to_owned();
        tools.push(json!({ "name": t, "title": t, "description": desc.replacen(&pages.first().map(|p| p.0.name.clone()).unwrap_or_default(), "a project", 1),
            "inputSchema": { "type": "object", "properties": { "project": { "type": "string", "enum": names } }, "required": ["project"], "additionalProperties": false }, "annotations": { "readOnlyHint": true } }));
    }
    let ans = Answers { server: ServerInfo { name: family.into(), title: title.into(), version: version.into() },
        instructions: format!("The projects of {title}. Call `find` first to pick a project, then `what`, `apply`, `where`, `contact` with `project`."), tools, results };
    write(
        &dir.join("mcp/answers.json"),
        &serde_json::to_string_pretty(&ans).unwrap_or_default(),
    )?;
    write(&dir.join("llms.txt"), &format!("# {title}\n\n> The projects of the {family} family.\n\n## MCP\n\n- [MCP endpoint](https://{host}/mcp): `find`, then `what`, `apply`, `where`, `contact` by project\n\n## Projects\n\n{}\n", lines.join("\n")))?;
    write(
        &dir.join("robots.txt"),
        &robots(&format!("https://{host}/")),
    )?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            name: "x".into(),
            repo: "x-corbet-ch".into(),
            org: "corbet-nix".into(),
            family: "nix".into(),
            family_title: "Harbor Nix".into(),
            description: "d".into(),
            version: "unreleased".into(),
            released: None,
            licence: "MIT".into(),
            language: "Nix".into(),
            platforms: vec![],
            provides: vec![],
            updated: "2000-01-01".into(),
            commit: "abc".into(),
            source: "s".into(),
            mirrors: vec![],
            family_url: "u".into(),
            steps: crate::facts::steps("x", "git+s.git", &[], &["m".into()]),
            readme: String::new(),
        }
    }

    #[test]
    fn steps_without_a_proof_at_the_same_commit_are_never_served() {
        let f = facts();
        assert!(proven_steps(&f, None).is_empty());
        let old = Proof {
            commit: "old".into(),
            at: "t".into(),
            steps: vec![ProvenStep {
                code: f.steps[0].code.clone(),
                exit: 0,
            }],
        };
        assert!(proven_steps(&f, Some(&old)).is_empty());
    }

    #[test]
    fn a_passing_run_step_also_releases_the_config_snippet() {
        let f = facts();
        let p = Proof {
            commit: "abc".into(),
            at: "t".into(),
            steps: vec![ProvenStep {
                code: f.steps[0].code.clone(),
                exit: 0,
            }],
        };
        assert_eq!(proven_steps(&f, Some(&p)).len(), 2);
        let failed = Proof {
            steps: vec![ProvenStep {
                code: f.steps[0].code.clone(),
                exit: 1,
            }],
            ..p
        };
        assert!(proven_steps(&f, Some(&failed)).is_empty());
    }

    #[test]
    fn robots_names_the_ai_crawlers_and_points_at_the_sitemap() {
        let r = robots("https://h/");
        assert!(
            r.contains("User-agent: GPTBot\nAllow: /")
                && r.contains("Sitemap: https://h/sitemap.xml")
        );
    }
}
