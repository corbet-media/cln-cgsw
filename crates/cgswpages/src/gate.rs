//! The mechanical layer of the gate. Every page passes it before it is published; any finding
//! refuses the page, and the last good version stays live (fail closed).
//!
//! [`check_form`] judges a page file against its meta-design's sections and the facts; it is the
//! `check` the low model runs. [`check_output`] holds every built file to the rules only this
//! platform has: forbidden words and placeholders. Everything any finished web page has to keep,
//! private strings and secrets included, is checked by `cwbq` ([`check_site`], [`crate::cwbq`]).
//! A tool that is missing is itself a finding.

use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::cwbq;
use crate::facts::Facts;
use crate::model::{Catalogue, Meta, PageData, Rule, Source};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Finding {
    /// A stable rule id: missing, unknown, length, option, items, evidence, noname, code,
    /// typedfact, forbid, placeholder, css; from `cwbq`: link, leak, secret, overflow, offscreen,
    /// empty, image, axe, console, request, csp, render, design, and scanner or unproven for what
    /// stayed open; from the classifier layer: classifier.
    pub rule: String,
    pub at: String,
    pub detail: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REFUSED: {} at {}: {}", self.rule, self.at, self.detail)
    }
}

impl Finding {
    /// The gate layer that refused: `a` (form and output files), `b` (classifier) or `c` (browser).
    pub fn layer(&self) -> &'static str {
        match self.rule.as_str() {
            "classifier" => "b",
            "overflow" | "offscreen" | "empty" | "image" | "axe" | "console" | "request"
            | "csp" | "render" | "design" => "c",
            "scanner" | "unproven"
                if !matches!(self.at.as_str(), "leak-scan" | "cwbq.leak" | "cwbq.secret") =>
            {
                "c"
            }
            _ => "a",
        }
    }

    /// A short stable reason for the refusal counter: the rule, and for the classifier whether it
    /// said yes, was not sure, or was not there at all.
    pub fn reason(&self) -> String {
        if self.rule != "classifier" {
            return self.rule.clone();
        }
        let how = if self.detail.contains("not sure") {
            "uncertain"
        } else if self.detail.contains("says yes") {
            "yes"
        } else {
            "unconfigured"
        };
        format!("classifier.{how}")
    }
}

fn find(rule: &str, at: &str, detail: String) -> Finding {
    Finding {
        rule: rule.into(),
        at: at.into(),
        detail,
    }
}

/// Words that never appear on a page; the design's tone list is added by the caller.
pub const FORBID: &[&str] = &[
    "revolutionary",
    "game-changing",
    "game changer",
    "blazing",
    "cutting-edge",
    "seamless",
    "seamlessly",
    "effortless",
    "effortlessly",
    "world-class",
    "next-gen",
    "supercharge",
    "unleash",
    "best-in-class",
    "simply",
    "magic",
    "magical",
    "delightful",
    "robust",
    "powerful",
];

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The fields a page of this meta must carry in its file: the decide and fill fields of the union
/// of its sections' needs, plus the MCP-only fields (the MCP is a superset of the page).
pub fn form_fields(cat: &Catalogue, meta: &Meta) -> Vec<String> {
    let mut set = BTreeSet::new();
    for s in &meta.sections {
        if let Some(sec) = cat.sections.get(s) {
            set.extend(sec.decl.needs.iter().cloned());
        }
    }
    for (name, f) in &cat.fields {
        if f.mcp_only || f.mcp {
            set.insert(name.clone());
        }
    }
    set.into_iter()
        .filter(|n| {
            cat.fields
                .get(n)
                .map(|f| f.source != Source::Derive)
                .unwrap_or(false)
        })
        .collect()
}

fn check_text(name: &str, text: &str, rule: &Rule, readme: &str, out: &mut Vec<Finding>) {
    let n = text.chars().count();
    if let Some(min) = rule.min {
        if n < min {
            out.push(find(
                "length",
                name,
                format!("{n} characters, at least {min} needed"),
            ));
        }
    }
    if let Some(max) = rule.max {
        if n > max {
            out.push(find(
                "length",
                name,
                format!("{n} characters, at most {max} allowed"),
            ));
        }
    }
    if rule.verbatim.as_deref() == Some("readme") && !squash(readme).contains(&squash(text)) {
        out.push(find(
            "evidence",
            name,
            format!("not a verbatim phrase of the README: {text:?}"),
        ));
    }
}

fn all_text(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| all_text(x, out)),
        Value::Object(o) => o.values().for_each(|x| all_text(x, out)),
        _ => {}
    }
}

fn forbid_hits(text: &str, extra: &[String]) -> Vec<String> {
    let lower = text.to_lowercase();
    FORBID
        .iter()
        .map(|s| s.to_string())
        .chain(extra.iter().cloned())
        .filter(|w| {
            let re = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(w)));
            re.map(|r| r.is_match(&lower)).unwrap_or(false)
        })
        .collect()
}

/// Judges a page file. `extra_forbid` is the design's tone list.
pub fn check_form(
    cat: &Catalogue,
    meta: &Meta,
    facts: &Facts,
    page: &PageData,
    extra_forbid: &[String],
) -> Vec<Finding> {
    let mut out = Vec::new();
    let wanted = form_fields(cat, meta);
    for key in page.keys() {
        match cat.fields.get(key) {
            None => out.push(find(
                "unknown",
                key,
                "not a field of the vocabulary; write only the fields the skill lists".into(),
            )),
            Some(f) if f.source == Source::Derive => out.push(find(
                "typedfact",
                key,
                "a derived fact; it is read by machine, never written".into(),
            )),
            Some(_) if !wanted.contains(key) => out.push(find(
                "unknown",
                key,
                format!("not used by the sections of {}", meta.name),
            )),
            _ => {}
        }
    }
    let readme = &facts.readme;
    let code = Regex::new(r"`([^`]+)`").expect("literal regex");
    // What a page may cite: the README and every derived value as plain text (not JSON-escaped).
    let mut fact_texts = Vec::new();
    all_text(
        &serde_json::to_value(facts).unwrap_or(Value::Null),
        &mut fact_texts,
    );
    let known = format!("{readme}\n{}", fact_texts.join("\n"));
    for name in &wanted {
        let Some(field) = cat.fields.get(name) else {
            continue;
        };
        let Some(value) = page.get(name) else {
            out.push(find(
                "missing",
                name,
                format!("required by the meta {}: {}", meta.name, field.help),
            ));
            continue;
        };
        if let Some(count) = field.items {
            let Some(items) = value.as_array() else {
                out.push(find(
                    "items",
                    name,
                    format!("must be a list of {count} items"),
                ));
                continue;
            };
            if items.len() != count {
                out.push(find(
                    "items",
                    name,
                    format!("{} items, exactly {count} needed", items.len()),
                ));
            }
            for (i, item) in items.iter().enumerate() {
                for (k, rule) in &field.item {
                    let at = format!("{name}[{}].{k}", i + 1);
                    match item.get(k).and_then(Value::as_str) {
                        Some(t) => check_text(&at, t, rule, readme, &mut out),
                        None => out.push(find("missing", &at, "needed".into())),
                    }
                }
            }
            continue;
        }
        let Some(text) = value.as_str() else {
            out.push(find("length", name, "must be text".into()));
            continue;
        };
        if !field.options.is_empty() && !field.options.iter().any(|o| o == text) {
            out.push(find(
                "option",
                name,
                format!("{text:?} is not one of {:?}", field.options),
            ));
        }
        check_text(
            name,
            text,
            &Rule {
                min: field.min,
                max: field.max,
                verbatim: None,
            },
            readme,
            &mut out,
        );
        if field.no_name && text.to_lowercase().contains(&facts.name.to_lowercase()) {
            out.push(find(
                "noname",
                name,
                format!("must not name the project ({})", facts.name),
            ));
        }
        if field.code_verbatim {
            for c in code.captures_iter(text) {
                if !squash(&known).contains(&squash(&c[1])) {
                    out.push(find(
                        "code",
                        name,
                        format!("`{}` occurs neither in the README nor in the facts", &c[1]),
                    ));
                }
            }
        }
    }
    // Facts never typed: a version or a link in filled text must be the derived one or the README's.
    let mut texts = Vec::new();
    page.values().for_each(|v| all_text(v, &mut texts));
    let joined = texts.join("\n");
    let ver = Regex::new(r"\bv?\d+\.\d+(?:\.\d+)?\b").expect("literal regex");
    for m in ver.find_iter(&joined) {
        if !known.contains(m.as_str()) {
            out.push(find(
                "typedfact",
                "text",
                format!(
                    "the version or number {:?} is not in the facts or the README",
                    m.as_str()
                ),
            ));
        }
    }
    let url = Regex::new(r#"https?://[^\s)"'`]+"#).expect("literal regex");
    for m in url.find_iter(&joined) {
        if !known.contains(m.as_str().trim_end_matches(['.', ','])) {
            out.push(find(
                "typedfact",
                "text",
                format!("the link {} is not in the facts or the README", m.as_str()),
            ));
        }
    }
    let names = Regex::new(r"\bnix[a-z0-9]+\b").expect("literal regex");
    for m in names.find_iter(&joined.to_lowercase()) {
        if !known.to_lowercase().contains(m.as_str()) {
            out.push(find(
                "names",
                "text",
                format!(
                    "{} is named, but neither the README nor the facts mention it",
                    m.as_str()
                ),
            ));
        }
    }
    for w in forbid_hits(&joined, extra_forbid) {
        out.push(find("forbid", "text", format!("forbidden word {w:?}")));
    }
    out.sort();
    out.dedup();
    out
}

/// What the gate needs beyond its own rules. A missing tool is a finding: the gate fails closed.
#[derive(Debug, Clone, Default)]
pub struct Scanners {
    /// `cwbq`, which looks at the built folder ([`crate::cwbq`]).
    pub cwbq: Option<PathBuf>,
    /// The private patterns file of `leak-scan`, handed on to `cwbq`.
    pub patterns: Option<PathBuf>,
    /// Exact values the leak scan must not report, for any kind: generated from what is
    /// declared public (the contacts declaration), never typed by hand.
    pub allow_values: Vec<String>,
    /// Who judges the texts, layer b ([`crate::classify`]); the default refuses.
    pub classifier: crate::classify::Classifier,
}

impl Scanners {
    /// `CGSW_CWBQ` or `cwbq` on the PATH, `CGSW_LEAK_PATTERNS` (else `CWBQ_LEAK_PATTERNS`, which
    /// `cwbq` itself reads) and `CGSW_CLASSIFIER`.
    pub fn from_env() -> Self {
        let file = |name: &str| std::env::var_os(name).map(PathBuf::from);
        Self {
            cwbq: cwbq::program(),
            patterns: file("CGSW_LEAK_PATTERNS").or_else(|| file("CWBQ_LEAK_PATTERNS")),
            allow_values: Vec::new(),
            classifier: file("CGSW_CLASSIFIER")
                .map(crate::classify::Classifier::Command)
                .unwrap_or_default(),
        }
    }
}

/// The private patterns plus the declared allowances, in a 0600 temporary file removed on drop.
struct MergedPatterns(PathBuf);

impl MergedPatterns {
    fn new(patterns: &Path, allow: &[String]) -> std::io::Result<Self> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        let mut text = std::fs::read_to_string(patterns)?;
        let kinds: BTreeSet<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('@'))
            .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
            .collect();
        text.push('\n');
        for value in allow {
            for kind in &kinds {
                text.push_str(&format!("@allow-line {kind} {}\n", regex::escape(value)));
            }
        }
        // Counted: two checks at once in one process had the same name, and the first to end took
        // the file away from the other, whose page was then refused for a scanner that failed.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!(
            "cgsw-patterns-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&p)?;
        f.write_all(text.as_bytes())?;
        Ok(Self(p))
    }
}

impl Drop for MergedPatterns {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}

/// Holds every built file of one host directory to the rules only this platform has. `cwbq` looks
/// for placeholders too, but only in what a visitor reads of a page; here the whole source of
/// every file counts, so the Markdown twin, the machine form and the meta tags are covered.
pub fn check_output(dir: &Path, extra_forbid: &[String]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut all = Vec::new();
    files(dir, &mut all);
    all.sort();
    let placeholder = Regex::new(r"\{\{|\}\}|\{%|\bTODO\b|\blorem\b|\bundefined\b|\bNaN\b")
        .expect("literal regex");
    let markup = Regex::new(r"<[^>]*>").expect("literal regex");
    for p in &all {
        let rel = p.strip_prefix(dir).unwrap_or(p).display().to_string();
        let Ok(text) = std::fs::read_to_string(p) else {
            continue;
        };
        if rel.ends_with(".css") {
            continue; // our own stylesheets: checked in the catalogue, not here
        }
        if let Some(m) = placeholder.find(&text) {
            out.push(find(
                "placeholder",
                &rel,
                format!("leftover {:?}", m.as_str()),
            ));
        }
        // Words: only the readable text, not markup, so attribute names cannot trip it.
        let visible = markup.replace_all(&text, " ");
        for w in forbid_hits(&visible, extra_forbid) {
            out.push(find("forbid", &rel, format!("forbidden word {w:?}")));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Runs `cwbq` on a built folder, with the declared allowances merged into the private patterns.
/// An error means nothing was looked at.
pub fn check_page(
    dir: &Path,
    scanners: &Scanners,
    design: Option<&Value>,
) -> Result<cwbq::Report, String> {
    let Some(program) = &scanners.cwbq else {
        return Err(
            "cwbq is not installed (CGSW_CWBQ, or `cwbq` on PATH); nothing is published without it"
                .into(),
        );
    };
    let merged = scanners
        .patterns
        .as_deref()
        .map(|p| MergedPatterns::new(p, &scanners.allow_values))
        .transpose()
        .map_err(|e| format!("the leak patterns cannot be read: {e}"))?;
    cwbq::run(program, dir, merged.as_ref().map(|m| m.0.as_path()), design)
}

/// [`check_page`] for a built host folder, as findings. `cwbq` takes any page; a host needs its
/// front page.
pub fn check_site(dir: &Path, scanners: &Scanners) -> Vec<Finding> {
    if !dir.join("index.html").exists() {
        return vec![find(
            "render",
            "index.html",
            "the host folder has no page to render".into(),
        )];
    }
    match check_page(dir, scanners, None) {
        Ok(report) => cwbq::findings(&report),
        Err(why) => vec![find("scanner", "cwbq", why)],
    }
}

/// A section's stylesheet may only read the look's custom properties: no literal colours.
pub fn check_section_css(name: &str, css: &str) -> Vec<Finding> {
    let lit =
        Regex::new(r"#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(|\boklch\(").expect("literal regex");
    lit.find_iter(css)
        .map(|m| {
            find(
                "css",
                name,
                format!("literal colour {:?}; use a look token", m.as_str()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_knows_its_layer_and_a_reason_for_the_counter() {
        let f = |rule: &str, at: &str, detail: &str| Finding {
            rule: rule.into(),
            at: at.into(),
            detail: detail.into(),
        };
        assert_eq!(
            (
                f("leak", "output", "").layer(),
                f("evidence", "what", "").layer()
            ),
            ("a", "a")
        );
        assert_eq!(
            (
                f("axe", "375px light", "").layer(),
                f("scanner", "cwbq.overflow", "").layer(),
                f("scanner", "cwbq.secret", "").layer()
            ),
            ("c", "c", "a")
        );
        assert_eq!(
            f("classifier", "tagline", "The classifier is not sure (tone)").reason(),
            "classifier.uncertain"
        );
        assert_eq!(
            f("classifier", "tagline", "The classifier says yes (tone)").reason(),
            "classifier.yes"
        );
        assert_eq!(
            f("classifier", "classifier", "no classifier is configured").reason(),
            "classifier.unconfigured"
        );
        assert_eq!(f("leak", "output", "").reason(), "leak");
    }
}
