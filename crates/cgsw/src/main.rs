//! `cgsw`: the pages platform's command.
//!
//!   cgsw facts  --site DIR --state DIR                 read the forge for every toggled page (network)
//!   cgsw prove  --site DIR --state DIR [--wrap CMD]    run every page's `run` steps and record the proof
//!   cgsw check  --site DIR --state DIR --design DIR --catalogue DIR --page NAME [--file FILE]
//!   cgsw build  --site DIR --state DIR --design DIR --catalogue DIR --out DIR [--metrics FILE]
//!   cgsw render --dir DIR                              layer c on one built host folder
//!   cgsw skill  --design DIR --catalogue DIR --meta NAME --check CMD
//!   cgsw index  --catalogue DIR
//!   cgsw serve  --dir DIR --port N [--host NAME]       local preview: files and POST /mcp
//!
//! The gate of `build` and `render` is `cwbq` (CGSW_CWBQ, default `cwbq` on PATH), which brings
//! its own tools; CGSW_LEAK_PATTERNS names the private patterns file of `leak-scan`; for the
//! classifier layer CGSW_CLASSIFIER (a command; without one every page is held). The forge token
//! for `facts` is read from the file named by CGSW_FORGE_TOKEN_FILE.
//!
//! `--metrics FILE` writes the build's gate refusals per layer and reason as an OTLP/JSON counter
//! (`pages.gate.refusals`); the file is only written, nothing is sent.
//!
//! Exit codes of `build`: 0 every page passed, 1 a page was refused, 3 no page was refused but
//! at least one is held for the classifier, 2 the command itself failed.

use cgswedge::mcp::{self, Answers};
use cgswedge::visitor;
use cgswpages::build::{self, Inputs, Proof, ProvenStep, Sibling};
use cgswpages::facts::{self, Facts};
use cgswpages::gate::{self, Scanners};
use cgswpages::model::{self, Catalogue, Design};
use cgswpages::{skill, Error};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn need(args: &[String], name: &str) -> Result<PathBuf, Error> {
    arg(args, name)
        .map(PathBuf::from)
        .ok_or_else(|| Error::new("usage", format!("{name} is required")))
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T, Error> {
    let s = std::fs::read_to_string(p)
        .map_err(|e| Error::new("read", format!("{}: {e}", p.display())))?;
    serde_json::from_str(&s).map_err(|e| Error::new("parse", format!("{}: {e}", p.display())))
}

fn write_json<T: serde::Serialize>(p: &Path, v: &T) -> Result<(), Error> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::new("write", e.to_string()))?;
    }
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap_or_default())
        .map_err(|e| Error::new("write", e.to_string()))
}

fn facts_of(state: &Path, name: &str) -> Result<Facts, Error> {
    read_json(&state.join("facts").join(format!("{name}.json")))
}

fn cmd_facts(args: &[String]) -> Result<bool, Error> {
    let site_dir = need(args, "--site")?;
    let state = need(args, "--state")?;
    let token_file = std::env::var("CGSW_FORGE_TOKEN_FILE")
        .map_err(|_| Error::new("usage", "CGSW_FORGE_TOKEN_FILE is not set".into()))?;
    let token =
        std::fs::read_to_string(&token_file).map_err(|e| Error::new("read", e.to_string()))?;
    let site = model::load_site(&site_dir)?;
    for p in &site.page {
        let raw = facts::fetch(&p.repo, token.trim())?;
        let f = facts::derive(&raw)?;
        write_json(&state.join("facts").join(format!("{}.json", p.name)), &f)?;
        println!(
            "facts {}: {} at {}",
            p.name,
            f.version,
            f.commit.get(..12).unwrap_or(&f.commit)
        );
    }
    Ok(true)
}

fn now() -> String {
    std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn cmd_prove(args: &[String]) -> Result<bool, Error> {
    let site = model::load_site(&need(args, "--site")?)?;
    let state = need(args, "--state")?;
    let wrap = arg(args, "--wrap");
    let only = arg(args, "--page");
    let mut ok = true;
    for p in site
        .page
        .iter()
        .filter(|p| only.as_deref().is_none_or(|o| o == p.name))
    {
        let f = facts_of(&state, &p.name)?;
        let mut steps = Vec::new();
        for s in f.steps.iter().filter(|s| s.kind == "run") {
            let mut c = match &wrap {
                Some(w) => {
                    let mut c = std::process::Command::new(w);
                    c.args(["sh", "-c", &s.proof]);
                    c
                }
                None => {
                    let mut c = std::process::Command::new("sh");
                    c.args(["-c", &s.proof]);
                    c
                }
            };
            let status = c
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map_err(|e| Error::new("prove", e.to_string()))?;
            let exit = status.code().unwrap_or(-1);
            ok &= exit == 0;
            println!("prove {}: exit {exit}: {}", p.name, s.proof);
            steps.push(ProvenStep {
                code: s.code.clone(),
                exit,
            });
        }
        write_json(
            &state.join("proofs").join(format!("{}.json", p.name)),
            &Proof {
                commit: f.commit.clone(),
                at: now(),
                steps,
            },
        )?;
    }
    Ok(ok)
}

fn cmd_check(args: &[String]) -> Result<bool, Error> {
    let site = model::load_site(&need(args, "--site")?)?;
    let cat = Catalogue::load(&need(args, "--catalogue")?)?;
    let design = Design::load(&need(args, "--design")?)?;
    let name =
        arg(args, "--page").ok_or_else(|| Error::new("usage", "--page is required".into()))?;
    let entry = site
        .page
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| Error::new("usage", format!("{name} is not toggled in site.toml")))?;
    let f = facts_of(&need(args, "--state")?, &name)?;
    let page: model::PageData = match arg(args, "--file") {
        Some(file) => {
            let text =
                std::fs::read_to_string(&file).map_err(|e| Error::new("read", e.to_string()))?;
            match serde_saphyr_from(&text) {
                Ok(p) => p,
                Err(e) => {
                    println!("REFUSED: yaml at page.yaml: {e}");
                    return Ok(false);
                }
            }
        }
        None => model::load_page(&need(args, "--site")?, &name)?,
    };
    let inp = Inputs {
        cat: &cat,
        design: &design,
        site: &site,
        scanners: &Scanners::default(),
        version: "check",
    };
    let meta = build::meta_for(&inp, entry)?;
    let findings = gate::check_form(&cat, meta, &f, &page, &design.shapes.forbid);
    for x in &findings {
        println!("{x}");
    }
    if findings.is_empty() {
        println!("OK: {name} passes the form gate");
    }
    Ok(findings.is_empty())
}

fn serde_saphyr_from(text: &str) -> Result<model::PageData, String> {
    cgswpages::model::parse_page(text)
}

fn cmd_build(args: &[String]) -> Result<u8, Error> {
    let site_dir = need(args, "--site")?;
    let site = model::load_site(&site_dir)?;
    let cat = Catalogue::load(&need(args, "--catalogue")?)?;
    let design = Design::load(&need(args, "--design")?)?;
    let state = need(args, "--state")?;
    let out = need(args, "--out")?;
    let sc = Scanners::from_env();
    let version = env!("CARGO_PKG_VERSION");
    let inp = Inputs {
        cat: &cat,
        design: &design,
        site: &site,
        scanners: &sc,
        version,
    };
    let all: Vec<(model::PageEntry, Facts)> = site
        .page
        .iter()
        .map(|p| Ok((p.clone(), facts_of(&state, &p.name)?)))
        .collect::<Result<_, Error>>()?;
    let (mut refused, mut held) = (false, false);
    let mut refusals: BTreeMap<(String, String), u64> = BTreeMap::new();
    type FrontPages = Vec<(Facts, serde_json::Map<String, serde_json::Value>, Answers)>;
    let mut fronts: BTreeMap<(String, String), FrontPages> = BTreeMap::new();
    for (entry, f) in &all {
        let siblings: Vec<Sibling> = all
            .iter()
            .filter(|(e, o)| e.meta == entry.meta && o.name != f.name)
            .map(|(_, o)| Sibling {
                name: o.name.clone(),
                url: format!("https://{}/", site.host(&o.name, &o.family)),
                description: o.description.clone(),
            })
            .collect();
        let page = model::load_page(&site_dir, &entry.name)?;
        let proof: Option<Proof> =
            read_json(&state.join("proofs").join(format!("{}.json", entry.name))).ok();
        let r = build::build_page(&inp, entry, f, &page, proof.as_ref(), &siblings, &out)?;
        let is_held = build::held(&r.findings);
        println!(
            "{} {} -> {} (hue {:?})",
            if r.published {
                "PASSED"
            } else if is_held {
                "HELD"
            } else {
                "REFUSED"
            },
            r.name,
            r.host,
            r.variation.as_ref().map(|v| v.hue)
        );
        for x in &r.findings {
            println!(
                "  {}",
                if is_held {
                    x.to_string().replacen("REFUSED", "HELD", 1)
                } else {
                    x.to_string()
                }
            );
        }
        for x in &r.findings {
            *refusals
                .entry((x.layer().to_owned(), x.reason()))
                .or_default() += 1;
        }
        held |= is_held;
        refused |= !r.published && !is_held;
        if r.published {
            let ans: Answers = read_json(&out.join(&r.host).join("mcp/answers.json"))?;
            let mut m = serde_json::Map::new();
            for (k, v) in &page {
                m.insert(k.clone(), v.clone());
            }
            m.insert(
                "mcp_url".into(),
                serde_json::json!(format!("https://{}/mcp", r.host)),
            );
            fronts
                .entry((f.family.clone(), f.family_title.clone()))
                .or_default()
                .push((f.clone(), m, ans));
        }
    }
    for ((family, title), pages) in &fronts {
        let dir = build::family_front(
            family,
            title,
            pages,
            site.site.short.contains(family),
            version,
            &out,
        )?;
        println!("FRONT {family} -> {}", dir.display());
    }
    if let Some(file) = arg(args, "--metrics") {
        let ns = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or_default();
        write_json(
            Path::new(&file),
            &visitor::otlp_refusals(&refusals, ns, ns + 1),
        )?;
    }
    Ok(if refused {
        1
    } else if held {
        3
    } else {
        0
    })
}

fn cmd_render(args: &[String]) -> Result<bool, Error> {
    let dir = need(args, "--dir")?;
    let mut findings = gate::check_site(&dir, &Scanners::from_env());
    // Only what the browser shows: without the site's contacts the leak scan would report them.
    findings.retain(|f| f.layer() == "c");
    for x in &findings {
        println!("{x}");
    }
    if findings.is_empty() {
        println!("OK: {} passes layer c", dir.display());
    }
    Ok(findings.is_empty())
}

fn cmd_skill(args: &[String]) -> Result<bool, Error> {
    let cat = Catalogue::load(&need(args, "--catalogue")?)?;
    let design = Design::load(&need(args, "--design")?)?;
    let name =
        arg(args, "--meta").ok_or_else(|| Error::new("usage", "--meta is required".into()))?;
    let meta = design
        .metas
        .get(&name)
        .ok_or_else(|| Error::new("meta", format!("no meta {name}")))?;
    let check = arg(args, "--check").unwrap_or_else(|| "./check".into());
    print!(
        "{}",
        skill::skill(
            &cat,
            meta,
            &design.shapes.forbid,
            "context.md",
            "exemplar.yaml",
            &check
        )
    );
    Ok(true)
}

/// A local preview server: one request per connection, files by path, POST /mcp by the edge code.
fn cmd_serve(args: &[String]) -> Result<bool, Error> {
    let dir = need(args, "--dir")?;
    let port = arg(args, "--port").unwrap_or_else(|| "8471".into());
    let host_override = arg(args, "--host");
    let listener = std::net::TcpListener::bind(format!("127.0.0.1:{port}"))
        .map_err(|e| Error::new("serve", e.to_string()))?;
    eprintln!("serving {} on http://127.0.0.1:{port}/", dir.display());
    for stream in listener.incoming().flatten() {
        if let Err(e) = serve_one(stream, &dir, host_override.as_deref()) {
            eprintln!("serve: {e}");
        }
    }
    Ok(true)
}

fn serve_one(
    mut stream: std::net::TcpStream,
    dir: &Path,
    host_override: Option<&str>,
) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::new("serve", e.to_string());
    let mut reader = BufReader::new(stream.try_clone().map_err(io)?);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(io)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (
        parts.next().unwrap_or("").to_owned(),
        parts.next().unwrap_or("/").to_owned(),
    );
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).map_err(io)?;
        let h = h.trim_end().to_owned();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let len: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).map_err(io)?;
    let host = host_override
        .map(str::to_owned)
        .or_else(|| {
            headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("host"))
                .map(|(_, v)| v.split(':').next().unwrap_or("").to_owned())
        })
        .unwrap_or_default();
    let ua = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let root = dir.join(&host);
    let path_only = path.split('?').next().unwrap_or("/").to_owned();
    let (status, ctype, out, allow, tool) = if path_only == "/mcp" {
        let answers: Answers = read_json(&root.join("mcp/answers.json"))?;
        let text = String::from_utf8_lossy(&body).into_owned();
        let tool = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .filter(|v| v["method"] == "tools/call")
            .and_then(|v| v["params"]["name"].as_str().map(str::to_owned));
        let req = mcp::Request {
            method: method.clone(),
            host: host.clone(),
            headers: headers.clone(),
            body: text,
        };
        let r = mcp::handle(&req, &answers);
        (
            r.status,
            "application/json",
            r.body.into_bytes(),
            r.allow,
            tool,
        )
    } else {
        let rel = path_only.trim_start_matches('/');
        let mut p = root.join(rel);
        if path_only.ends_with('/') {
            p = p.join("index.html");
        }
        let safe = !rel.split('/').any(|c| c == "..");
        match std::fs::read(&p).ok().filter(|_| safe) {
            Some(b) => {
                let ct = match p.extension().and_then(|e| e.to_str()) {
                    Some("html") => "text/html; charset=utf-8",
                    Some("css") => "text/css",
                    Some("svg") => "image/svg+xml",
                    Some("json") => "application/json",
                    Some("md") => "text/markdown; charset=utf-8",
                    Some("xml") => "application/xml",
                    _ => "text/plain; charset=utf-8",
                };
                (200, ct, b, None, None)
            }
            None => (404, "text/plain", b"not found".to_vec(), None, None),
        }
    };
    let event = visitor::CounterEvent {
        project: host.split('.').next().unwrap_or("").to_owned(),
        output: visitor::output_of(&path_only),
        visitor: visitor::classify(&ua, path_only == "/mcp"),
        tool,
    };
    eprintln!("{}", serde_json::to_string(&event).unwrap_or_default());
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        if status == 202 { 0 } else { out.len() }
    );
    if status != 202 && !out.is_empty() {
        head.push_str(&format!("Content-Type: {ctype}\r\n"));
    }
    if let Some(a) = allow {
        head.push_str(&format!("Allow: {a}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).map_err(io)?;
    if status != 202 {
        stream.write_all(&out).map_err(io)?;
    }
    Ok(())
}

fn cmd_schema(args: &[String]) -> ExitCode {
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    match words.as_slice() {
        ["--write"] => {
            if let Err(e) = std::fs::create_dir_all("schema") {
                eprintln!("schema: {e}");
                return ExitCode::FAILURE;
            }
            for (name, text) in cgswgen::brief::schema_files() {
                let path = std::path::Path::new("schema").join(name);
                if let Err(e) = std::fs::write(&path, text) {
                    eprintln!("{}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        ["--check"] => {
            for (name, expected) in cgswgen::brief::schema_files() {
                let path = std::path::Path::new("schema").join(name);
                match std::fs::read_to_string(&path) {
                    Ok(actual) if actual == expected => {}
                    Ok(_) => {
                        eprintln!("stale schema: {}", path.display());
                        return ExitCode::from(3);
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            ExitCode::SUCCESS
        }
        [kind] => match cgswgen::brief::schema_for(kind) {
            Ok(val) => {
                println!("{val:#}");
                ExitCode::SUCCESS
            }
            Err(r) => {
                eprintln!("{}", serde_json::to_string(&r).unwrap_or(r.reason));
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: cgsw schema [--write | --check | <kind>]");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ok = |r: Result<bool, Error>| r.map(u8::from).map(|b| 1 - b);
    let res = match args.first().map(String::as_str) {
        Some(c) if cgs::cli::is_generator_command(c) => {
            return cgs::cli::main(cgswgen::generator::WebPage);
        }
        Some("schema") => return cmd_schema(&args),
        Some(
            "info" | "read" | "list" | "find" | "parts" | "note" | "offer" | "pick" | "plan"
            | "send" | "approve" | "manifest" | "reasons" | "propose" | "conform" | "heard"
            | "returns",
        ) => {
            return ExitCode::from(cgs::cli::run_root(
                &args,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            ));
        }
        Some("facts") => ok(cmd_facts(&args)),
        Some("prove") => ok(cmd_prove(&args)),
        Some("check") => ok(cmd_check(&args)),
        Some("build") => cmd_build(&args),
        Some("render") => ok(cmd_render(&args)),
        Some("skill") => ok(cmd_skill(&args)),
        Some("index") => Catalogue::load(&need(&args, "--catalogue").unwrap_or_default()).map(|c| {
            println!("{}", serde_json::to_string_pretty(&c.index()).unwrap_or_default());
            0
        }),
        Some("serve") => ok(cmd_serve(&args)),
        _ => Err(Error::new(
            "usage",
            "cgsw facts|prove|check|build|render|skill|index|serve | declaration|run|schema|info|read|list|find|parts|note|offer|pick|plan|send|approve|manifest|reasons|propose|conform|heard|returns (see the source header)".into(),
        )),
    };
    match res {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("cgsw: {e}");
            ExitCode::from(2)
        }
    }
}
