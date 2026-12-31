#![forbid(unsafe_code)]

//! Output-measured quality checks (`w.*`) for `web.page`: pure-Rust checks, the three that `cwbq`
//! answers (private strings, secrets, the page in a browser and against its design) and the closed
//! yes/no classifier.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cgs::kit::{Check, Fault, Finding, Made, MadeOutput, Make};
use cgs::noun::{CdsqAnswer, CheckDecl, MarkKind, MarkPosition};
use cgs::reason::{Judged, ReasonCode};
use cgs::{Refusal, Result};
use cgs_colour::{Rgba, contrast};
use cgs_convert::picture_size;
use cgs_design::DesignReader;
use cgswpages::build::contact_values;
use cgswpages::classify::{self, Classifier};
use cgswpages::cwbq;
use cgswpages::gate::{self, FORBID, Scanners};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::assets;
use crate::brief::WebPageBrief;
use crate::manifest::{WebManifest, check_manifest, sha256_digest};
use crate::plan::{WebPagePlan, effective_project_handle, effective_work_name};
use crate::style::ResolvedWebStyle;

pub const CHECKS: [(&str, ReasonCode); 13] = [
    ("w.format", ReasonCode::Format),
    ("w.form", ReasonCode::OffBrief),
    ("w.size", ReasonCode::Size),
    ("w.dimensions", ReasonCode::Dimensions),
    ("w.layout", ReasonCode::OffStyle),
    ("w.contrast", ReasonCode::Contrast),
    ("w.palette", ReasonCode::Palette),
    ("w.brand_text", ReasonCode::TextWrong),
    ("w.marks", ReasonCode::Mark),
    ("w.leak_scan", ReasonCode::Unsafe),
    ("w.secrets", ReasonCode::Unsafe),
    ("w.render", ReasonCode::OffStyle),
    ("w.classifier", ReasonCode::OffStyle),
];

fn ans(category: &str, field: &str, measure: &str) -> CdsqAnswer {
    CdsqAnswer {
        category: category.to_owned(),
        field: field.to_owned(),
        measure: Some(measure.to_owned()),
    }
}

pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    match id {
        "w.dimensions" => vec![ans("web", "share-card", "image.dimensions")],
        "w.size" => vec![ans("web", "weight-budget", "web.weight")],
        "w.layout" => vec![
            ans("web", "content-width", "layout.width"),
            ans("web", "measure", "type.line_measure"),
            ans("web", "section-budget", "web.sections"),
            ans("web", "cta-cap", "web.cta"),
            ans("web", "small-screen", "web.responsive"),
            ans("ui", "target-size", "ui.target_size"),
            ans("ui", "reduced-motion", "ui.motion"),
        ],
        "w.contrast" => vec![
            ans("look", "contrast-min", "colour.contrast"),
            ans("look", "accent-ink", "colour.contrast"),
            ans("graphic", "mark-contrast-min", "colour.contrast"),
        ],
        "w.palette" => vec![
            ans("brand", "polarity", "colour.polarity"),
            ans("look", "polarity", "colour.polarity"),
            ans("look", "ground", "colour.srgb"),
            ans("look", "ink", "colour.srgb"),
            ans("look", "accent", "colour.srgb"),
        ],
        "w.brand_text" => vec![
            ans("brand", "display-name", "text.exact_match"),
            ans("brand", "short-name", "text.exact_match"),
            ans("brand", "slogan", "text.exact_match"),
        ],
        _ => Vec::new(),
    }
}

pub fn declared() -> Vec<CheckDecl> {
    CHECKS
        .iter()
        .map(|(id, code)| CheckDecl {
            id: (*id).to_owned(),
            code: *code,
            answers: cdsq_answers(id),
        })
        .collect()
}

pub fn all() -> Vec<Box<dyn Check>> {
    let page = Arc::new(PageGate::default());
    let cwbq_check = |id, code| -> Box<dyn Check> {
        Box::new(CwbqCheck {
            id,
            code,
            page: page.clone(),
        })
    };
    vec![
        Box::new(FormatCheck),
        Box::new(FormCheck),
        Box::new(SizeCheck),
        Box::new(DimensionsCheck),
        Box::new(LayoutCheck),
        Box::new(ContrastCheck),
        Box::new(PaletteCheck),
        Box::new(BrandTextCheck),
        Box::new(MarksCheck),
        cwbq_check("w.leak_scan", ReasonCode::Unsafe),
        cwbq_check("w.secrets", ReasonCode::Unsafe),
        cwbq_check("w.render", ReasonCode::OffStyle),
        Box::new(ClassifierCheck),
    ]
}

/// Unique `0o700` temporary directory removed on drop, shared across `generator` and `checks`.
pub(crate) struct UniqueTempDir(PathBuf);

impl UniqueTempDir {
    pub(crate) fn new(label: &str) -> Result<Self> {
        use std::os::unix::fs::DirBuilderExt as _;

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("cgsw-{label}-{}-{id}", std::process::id()));
            let mut builder = std::fs::DirBuilder::new();
            builder.mode(0o700);
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for UniqueTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn output_by_role<'a>(made: &'a Made, role: &str) -> Option<&'a MadeOutput> {
    made.outputs.iter().find(|o| o.role == role)
}

fn plan_from_made(made: &Made) -> Option<WebPagePlan> {
    made.settings
        .get("plan")
        .and_then(|v| serde_json::from_value::<WebPagePlan>(v.clone()).ok())
}

fn style_from_make(make: &Make<'_>) -> ResolvedWebStyle {
    ResolvedWebStyle::resolve_with_usual(make.entries, make.person_words, make.design.usual())
}

fn extract_title_from_brief(make: &Make<'_>) -> Option<String> {
    WebPageBrief::from_map(&make.order.brief, make.order.rough)
        .ok()
        .map(|b| b.effective_title())
        .or_else(|| {
            make.order
                .brief
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
        })
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&middot;", "\u{00b7}")
}

fn extract_css_block<'a>(html: &'a str, selector: &str) -> Option<&'a str> {
    let needle = format!("{selector} {{");
    let start = html.find(&needle)?;
    let rest = &html[start + needle.len()..];
    let end = rest.find('}')?;
    Some(&rest[..end])
}

fn extract_css_token(css_slice: &str, token: &str) -> Option<String> {
    let pat = format!("{token}:");
    let pos = css_slice.find(&pat)?;
    let rest = &css_slice[pos + pat.len()..];
    let end = rest.find([';', '\n', '}'])?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| val.to_owned())
}

fn count_body_sections(html: &str) -> Option<u32> {
    let main_start = html.find("<main")?;
    let main_end = html[main_start..].find("</main>")?;
    let main_slice = &html[main_start..main_start + main_end];
    let total_sections = main_slice.matches("<section").count();
    let hero_sections = main_slice.matches("<section class=\"hero\"").count();
    Some(u32::try_from(total_sections.saturating_sub(hero_sections)).unwrap_or(u32::MAX))
}

fn safe_stage_dir(label: &str, made: &Made) -> std::result::Result<UniqueTempDir, String> {
    let tmp = UniqueTempDir::new(label).map_err(|e| e.reason)?;
    let listed = output_by_role(made, "manifest")
        .and_then(|man| serde_json::from_slice::<WebManifest>(&man.bytes).ok());
    for out in &made.outputs {
        let name = match out.role.as_str() {
            "page" => "index.html",
            "twin" => "twin.md",
            "card" => "card.png",
            "answers" => "answers.json",
            "manifest" => "manifest.json",
            // A face the page brings lies where the manifest says, or the staged page does not
            // find it.
            "font" => {
                let digest = sha256_digest(&out.bytes);
                let path = listed
                    .iter()
                    .flat_map(|manifest| &manifest.files)
                    .find(|file| file.digest == digest)
                    .map(|file| &file.path)
                    .ok_or("a font output the manifest does not list")?;
                let name = path
                    .strip_prefix("fonts/")
                    .filter(|name| !name.contains(['/', '\\']) && !name.starts_with('.'))
                    .ok_or_else(|| format!("unsafe font path {path:?}"))?;
                let folder = tmp.path().join("fonts");
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                std::fs::write(folder.join(name), &out.bytes).map_err(|e| e.to_string())?;
                continue;
            }
            other => {
                if other.is_empty()
                    || other.contains('/')
                    || other.contains('\\')
                    || other == ".."
                    || other == "."
                {
                    return Err(format!("unsafe output role {other:?}"));
                }
                other
            }
        };
        std::fs::write(tmp.path().join(name), &out.bytes).map_err(|e| e.to_string())?;
    }
    Ok(tmp)
}

/// What failed is the maker's fault. What stayed open is unproven: never passed.
fn findings_to_cgs(list: Vec<gate::Finding>) -> Finding {
    let (open, faults): (Vec<_>, Vec<_>) = list
        .into_iter()
        .partition(|f| matches!(f.rule.as_str(), "scanner" | "unproven"));
    if !faults.is_empty() {
        Finding::Faults(
            faults
                .into_iter()
                .map(|f| Fault::new(format!("[{}] {}", f.rule, f.detail), "").with_place(f.at))
                .collect(),
        )
    } else if !open.is_empty() {
        let notes: Vec<String> = open
            .iter()
            .map(|f| format!("{}: {}", f.at, f.detail))
            .collect();
        Finding::unproven(notes.join("; "))
    } else {
        Finding::Pass
    }
}

fn has_nested_tag(html: &str, tag: &str) -> bool {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut depth = 0usize;
    let mut idx = 0;
    while idx < html.len() {
        let rest = &html[idx..];
        let next_open = rest.find(&open);
        let next_close = rest.find(&close);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                let after = rest.as_bytes().get(o + open.len()).copied();
                if matches!(after, Some(b' ' | b'>' | b'\n' | b'\t')) {
                    depth += 1;
                    if depth > 1 {
                        return true;
                    }
                }
                idx += o + open.len();
            }
            (_, Some(c)) => {
                depth = depth.saturating_sub(1);
                idx += c + close.len();
            }
            _ => break,
        }
    }
    false
}

/// Pure-Rust format verification (`page`, `twin`, `card`, `answers`, `manifest` digests & purity).
struct FormatCheck;
impl Check for FormatCheck {
    fn id(&self) -> &str {
        "w.format"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Format
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let mut faults = Vec::new();
        for role in ["page", "twin", "card", "answers", "manifest"] {
            if output_by_role(made, role).is_none() {
                faults.push(Fault::new(
                    format!("missing required output role {role:?}"),
                    "emit all five web.page roles",
                ));
            }
        }
        let style = style_from_make(make);
        if let Some(page) = output_by_role(made, "page") {
            match std::str::from_utf8(&page.bytes) {
                Ok(html) => {
                    if !html.trim_start().starts_with("<!DOCTYPE html>") {
                        faults.push(
                            Fault::new("page HTML missing <!DOCTYPE html>", "start with DOCTYPE")
                                .with_place("page"),
                        );
                    }
                    if html.contains("<link rel=\"stylesheet\"") {
                        faults.push(
                            Fault::new(
                                "standalone page contains external <link rel=\"stylesheet\">",
                                "inline CSS in <style>",
                            )
                            .with_place("page"),
                        );
                    }
                    if style.web.script_budget == "zero-js" {
                        let script_re = Regex::new(r"(?is)<script\b([^>]*)>").unwrap();
                        for cap in script_re.captures_iter(html) {
                            let attrs = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                            let is_json_ld = attrs.contains("application/ld+json");
                            if !is_json_ld {
                                faults.push(
                                    Fault::new(
                                        "standalone page contains executable <script> while script-budget is zero-js",
                                        "remove inline/external scripts",
                                    )
                                    .with_place("page"),
                                );
                            }
                        }
                    }
                }
                Err(e) => {
                    faults
                        .push(Fault::new(format!("page is not UTF-8: {e}"), "").with_place("page"));
                }
            }
        }
        if let Some(twin) = output_by_role(made, "twin")
            && std::str::from_utf8(&twin.bytes).is_err()
        {
            faults.push(Fault::new("twin Markdown is not UTF-8", "").with_place("twin"));
        }
        if let Some(ans) = output_by_role(made, "answers")
            && let Err(e) = serde_json::from_slice::<cgswedge::mcp::Answers>(&ans.bytes)
        {
            faults.push(
                Fault::new(format!("answers is not valid Answers JSON: {e}"), "")
                    .with_place("answers"),
            );
        }
        if let Some(man) = output_by_role(made, "manifest") {
            match serde_json::from_slice::<WebManifest>(&man.bytes) {
                Ok(m) => {
                    for f in check_manifest(&m) {
                        faults.push(Fault::new(f, "").with_place("manifest"));
                    }
                    let role_to_bytes: BTreeMap<&str, &[u8]> = [
                        (
                            "index.html",
                            output_by_role(made, "page").map(|o| o.bytes.as_slice()),
                        ),
                        (
                            "twin.md",
                            output_by_role(made, "twin").map(|o| o.bytes.as_slice()),
                        ),
                        (
                            "card.png",
                            output_by_role(made, "card").map(|o| o.bytes.as_slice()),
                        ),
                        (
                            "answers.json",
                            output_by_role(made, "answers").map(|o| o.bytes.as_slice()),
                        ),
                    ]
                    .into_iter()
                    .filter_map(|(path, opt)| opt.map(|b| (path, b)))
                    .collect();
                    for file in &m.files {
                        if file.path.starts_with("fonts/")
                            && !made.outputs.iter().any(|out| {
                                out.role == "font" && sha256_digest(&out.bytes) == file.digest
                            })
                        {
                            faults.push(
                                Fault::new(
                                    format!(
                                        "manifest lists {}: no output has its bytes",
                                        file.path
                                    ),
                                    "emit every face the manifest lists",
                                )
                                .with_place("manifest"),
                            );
                        }
                        if let Some(actual_bytes) = role_to_bytes.get(file.path.as_str()) {
                            let expected_digest = sha256_digest(actual_bytes);
                            if file.digest != expected_digest {
                                faults.push(
                                    Fault::new(
                                        format!(
                                            "manifest digest mismatch for {}: manifest has {}, emitted bytes hash to {}",
                                            file.path, file.digest, expected_digest
                                        ),
                                        "regenerate manifest.json alongside emitted outputs",
                                    )
                                    .with_place("manifest"),
                                );
                            }
                        }
                    }
                }
                Err(e) => {
                    faults.push(
                        Fault::new(format!("manifest is not valid WebManifest JSON: {e}"), "")
                            .with_place("manifest"),
                    );
                }
            }
        }
        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Pure-Rust placeholder, hype/forbid word, and internal anchor check (gate layer a).
struct FormCheck;
impl Check for FormCheck {
    fn id(&self) -> &str {
        "w.form"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::OffBrief
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let mut faults = Vec::new();
        let placeholder =
            Regex::new(r"\{\{|\}\}|\{%|\bTODO\b|\blorem\b|\bundefined\b|\bNaN\b").unwrap();
        let markup = Regex::new(r"<[^>]*>").unwrap();
        let anchor_ref = Regex::new(r##"href="#([^"]+)""##).unwrap();

        let mut extra_forbid: Vec<String> = Vec::new();
        if let Some(forbid_arr) = make
            .order
            .brief
            .get("project")
            .and_then(|p| p.get("forbid"))
            .and_then(Value::as_array)
        {
            for item in forbid_arr {
                if let Some(s) = item.as_str() {
                    extra_forbid.push(s.to_owned());
                }
            }
        }

        for role in ["page", "twin"] {
            let Some(out) = output_by_role(made, role) else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(&out.bytes) else {
                continue;
            };
            if let Some(m) = placeholder.find(text) {
                faults.push(
                    Fault::new(
                        format!("leftover placeholder {:?}", m.as_str()),
                        "replace template marker",
                    )
                    .with_place(role),
                );
            }
            let visible = if role == "page" {
                markup.replace_all(text, " ").into_owned()
            } else {
                text.to_owned()
            };
            let lower = visible.to_lowercase();
            for word in FORBID
                .iter()
                .copied()
                .chain(extra_forbid.iter().map(String::as_str))
            {
                let re = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(word))).unwrap();
                if re.is_match(&lower) {
                    faults.push(
                        Fault::new(
                            format!("forbidden word {word:?}"),
                            "replace hype or banned phrasing",
                        )
                        .with_place(role),
                    );
                }
            }
            if role == "page" {
                for cap in anchor_ref.captures_iter(text) {
                    let target = &cap[1];
                    if !text.contains(&format!("id=\"{target}\"")) {
                        faults.push(
                            Fault::new(
                                format!("fragment link #{target} has no matching id"),
                                "add section/figure id",
                            )
                            .with_place("page"),
                        );
                    }
                }
            }
        }

        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Checks standalone page weight against `web.weight-budget` when specified, plus non-empty outputs.
struct SizeCheck;
impl Check for SizeCheck {
    fn id(&self) -> &str {
        "w.size"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Size
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let mut faults = Vec::new();
        for out in &made.outputs {
            if out.bytes.is_empty() {
                faults.push(Fault::new("empty output", "").with_place(&out.role));
            }
        }
        let style = style_from_make(make);
        if let Some(budget_kb) = style.web.weight_budget_kb
            && let Some(page) = output_by_role(made, "page")
        {
            let max_bytes = usize::try_from(budget_kb).unwrap_or(usize::MAX) * 1024;
            // The faces the page brings are part of what a reader loads.
            let faces = made.outputs.iter().filter(|out| out.role == "font");
            let size = page.bytes.len() + faces.map(|out| out.bytes.len()).sum::<usize>();
            if size > max_bytes {
                faults.push(
                    Fault::new(
                        format!(
                            "page size {size} bytes exceeds web.weight-budget ({} KB = {max_bytes} bytes)",
                            budget_kb
                        ),
                        "reduce inline asset weight or raise budget",
                    )
                    .with_place("page"),
                );
            }
        }
        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Verifies card PNG dimensions are exact 1200x630 via `cgs_convert::picture_size`.
struct DimensionsCheck;
impl Check for DimensionsCheck {
    fn id(&self) -> &str {
        "w.dimensions"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Dimensions
    }
    fn run(&self, made: &Made, _make: &Make<'_>) -> Finding {
        let Some(card) = output_by_role(made, "card") else {
            return Finding::fail("missing card output");
        };
        match picture_size(&card.bytes) {
            Ok((1200, 630)) => Finding::Pass,
            Ok((w, h)) => Finding::Faults(vec![
                Fault::new(
                    format!("card size is {w}x{h}, expected 1200x630"),
                    "render 1200x630 PNG",
                )
                .with_place("card"),
            ]),
            Err(r) => Finding::Faults(vec![
                Fault::new(format!("invalid card PNG: {}", r.reason), "").with_place("card"),
            ]),
        }
    }
}

/// Verifies semantic landmarks, `--measure`, `--measure-text`, budgets, target-size, and reduced-motion.
struct LayoutCheck;
impl Check for LayoutCheck {
    fn id(&self) -> &str {
        "w.layout"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::OffStyle
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let Some(page) = output_by_role(made, "page") else {
            return Finding::fail("missing page output");
        };
        let Ok(html) = std::str::from_utf8(&page.bytes) else {
            return Finding::fail("page is not UTF-8");
        };
        let style = style_from_make(make);
        let mut faults = Vec::new();
        for tag in ["<main", "name=\"viewport\""] {
            if !html.contains(tag) {
                faults.push(Fault::new(format!("page HTML missing {tag}"), "").with_place("page"));
            }
        }
        if style.web.header_behaviour != "none" && !html.contains("<header") {
            faults.push(Fault::new("page HTML missing <header landmark", "").with_place("page"));
        }
        if style.web.footer_layout != "none" && !html.contains("<footer") {
            faults.push(Fault::new("page HTML missing <footer landmark", "").with_place("page"));
        }
        if has_nested_tag(html, "header") {
            faults.push(
                Fault::new(
                    "nested <header> landmark found in HTML",
                    "emit single top header",
                )
                .with_place("page"),
            );
        }
        if has_nested_tag(html, "footer") {
            faults.push(
                Fault::new(
                    "nested <footer> landmark found in HTML",
                    "emit single bottom footer",
                )
                .with_place("page"),
            );
        }
        let measure_decl = format!("--measure: {}px;", style.content_width_px);
        if !html.contains(&measure_decl) {
            faults.push(Fault::new(format!("missing CSS {measure_decl}"), "").with_place("page"));
        }
        let measure_text_decl = format!("--measure-text: {}ch;", style.web.measure[1].max(30));
        if !html.contains(&measure_text_decl) {
            faults.push(
                Fault::new(format!("missing CSS {measure_text_decl}"), "").with_place("page"),
            );
        }
        let target_min = style.ui.target_size_px.max(16);
        let min_h_decl = format!("min-height: {target_min}px;");
        let min_w_decl = format!("min-width: {target_min}px;");
        if !html.contains(&min_h_decl) || !html.contains(&min_w_decl) {
            faults.push(
                Fault::new(
                    format!("missing target-size CSS rules ({min_h_decl} / {min_w_decl})"),
                    "",
                )
                .with_place("page"),
            );
        }
        if !style.web.small_screen.is_empty() && !html.contains("@media (max-width:") {
            faults.push(
                Fault::new("missing responsive @media rule for web.small-screen", "")
                    .with_place("page"),
            );
        }
        if style.ui.reduced_motion != "none" && !html.contains("prefers-reduced-motion: reduce") {
            faults.push(Fault::new("missing prefers-reduced-motion rule", "").with_place("page"));
        }
        if let Some([min_s, max_s]) = style.web.section_budget {
            let count = count_body_sections(html).unwrap_or_else(|| {
                plan_from_made(made)
                    .map(|p| u32::try_from(p.sections.len()).unwrap_or(u32::MAX))
                    .unwrap_or(0)
            });
            if count < min_s || count > max_s {
                faults.push(
                    Fault::new(
                        format!(
                            "section count {count} outside web.section-budget [{min_s}, {max_s}]"
                        ),
                        "adjust body sections to fit budget",
                    )
                    .with_place("page"),
                );
            }
        }
        if let Some(cap) = style.web.cta_cap
            && let Some(p) = plan_from_made(made)
        {
            let primary_hero = p
                .hero
                .as_ref()
                .map(|h| h.cta.iter().filter(|c| c.primary).count())
                .unwrap_or(0);
            if primary_hero > cap as usize {
                faults.push(
                    Fault::new(
                        format!("hero primary CTA count {primary_hero} exceeds web.cta-cap {cap}"),
                        "trim primary buttons per cluster",
                    )
                    .with_place("page"),
                );
            }
            for sec in &p.sections {
                let c = sec.cta.iter().filter(|x| x.primary).count();
                if c > cap as usize {
                    faults.push(
                        Fault::new(
                            format!(
                                "section {:?} primary CTA count {c} exceeds web.cta-cap {cap}",
                                sec.id
                            ),
                            "trim primary buttons per cluster",
                        )
                        .with_place("page"),
                    );
                }
            }
        }
        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Checks emitted HTML colour tokens (`--fg`/`--bg`, `--accent-text`/`--accent`, `--accent`/`--bg`)
/// against `look.contrast-min` and `graphic.mark-contrast-min`.
struct ContrastCheck;
impl Check for ContrastCheck {
    fn id(&self) -> &str {
        "w.contrast"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Contrast
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let style = style_from_make(make);
        let html = output_by_role(made, "page")
            .and_then(|o| std::str::from_utf8(&o.bytes).ok())
            .unwrap_or("");

        let active_sel = format!(":root[data-theme=\"{}\"]", style.polarity);
        let active_block = extract_css_block(html, &active_sel)
            .or_else(|| extract_css_block(html, ":root"))
            .unwrap_or(html);

        let mut faults = Vec::new();
        let check_theme_block = |label: &str,
                                 block: &str,
                                 min_text: f64,
                                 check_marks: bool,
                                 faults: &mut Vec<Fault>| {
            let bg_str = extract_css_token(block, "--bg").unwrap_or_else(|| style.ground.clone());
            let fg_str = extract_css_token(block, "--fg").unwrap_or_else(|| style.ink.clone());
            let acc_str =
                extract_css_token(block, "--accent").unwrap_or_else(|| style.accent.clone());
            let acc_txt_str = extract_css_token(block, "--accent-text")
                .unwrap_or_else(|| style.look.accent_ink.clone());

            match (Rgba::parse(&bg_str), Rgba::parse(&fg_str)) {
                (Ok(ground), Ok(ink)) => {
                    let ratio = contrast(ink, ground);
                    if ratio < min_text {
                        faults.push(
                            Fault::new(
                                format!(
                                    "{label} ink {fg_str} on ground {bg_str} has contrast {ratio:.2}, below min {min_text:.2}"
                                ),
                                "pick higher-contrast ink/ground",
                            )
                            .with_place("page"),
                        );
                    }
                }
                _ => faults.push(Fault::new(
                    format!(
                        "{label} invalid hex colour in emitted --bg ({bg_str:?}) or --fg ({fg_str:?})"
                    ),
                    "",
                )),
            }

            if let (Ok(acc), Ok(acc_ink), Ok(ground)) = (
                Rgba::parse(&acc_str),
                Rgba::parse(&acc_txt_str),
                Rgba::parse(&bg_str),
            ) {
                let banner_ratio = contrast(acc_ink, acc);
                if banner_ratio < min_text {
                    faults.push(
                        Fault::new(
                            format!(
                                "{label} accent-text {acc_txt_str} on accent {acc_str} has contrast {banner_ratio:.2}, below min {min_text:.2}"
                            ),
                            "adjust look.accent-ink for readability on accent",
                        )
                        .with_place("page"),
                    );
                }
                if check_marks {
                    let mark_ratio = contrast(acc, ground);
                    let min_mark = style.graphic.mark_contrast_min.max(1.0);
                    let has_figures = plan_from_made(made)
                        .map(|p| {
                            p.hero.as_ref().is_some_and(|h| h.figure.is_some())
                                || p.sections.iter().any(|s| !s.figures.is_empty())
                        })
                        .unwrap_or(false);
                    if has_figures && mark_ratio < min_mark {
                        faults.push(
                            Fault::new(
                                format!(
                                    "graphic mark accent {acc_str} on ground {bg_str} has contrast {mark_ratio:.2}, below mark-contrast-min {min_mark:.2}"
                                ),
                                "increase graphic accent contrast against ground",
                            )
                            .with_place("page"),
                        );
                    }
                }
            }
        };

        check_theme_block(
            &format!("theme {}", style.polarity),
            active_block,
            style.contrast_min,
            true,
            &mut faults,
        );
        let alt_theme = if style.polarity == "dark" {
            "light"
        } else {
            "dark"
        };
        if let Some(alt_block) =
            extract_css_block(html, &format!(":root[data-theme=\"{alt_theme}\"]"))
        {
            check_theme_block(
                &format!("alternate theme {alt_theme}"),
                alt_block,
                style.contrast_min.min(4.5),
                false,
                &mut faults,
            );
        }

        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Checks palette & polarity tokens match HTML CSS custom properties and data-theme/color-scheme.
struct PaletteCheck;
impl Check for PaletteCheck {
    fn id(&self) -> &str {
        "w.palette"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Palette
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let Some(page) = output_by_role(made, "page") else {
            return Finding::fail("missing page output");
        };
        let Ok(html) = std::str::from_utf8(&page.bytes) else {
            return Finding::fail("page is not UTF-8");
        };
        let style = style_from_make(make);
        let mut faults = Vec::new();
        let active_sel = format!(":root[data-theme=\"{}\"]", style.polarity);
        let active_block = extract_css_block(html, &active_sel);
        let root_block = extract_css_block(html, ":root");
        for (prop, val) in [
            ("--bg:", style.ground.as_str()),
            ("--fg:", style.ink.as_str()),
            ("--accent:", style.accent.as_str()),
            ("--accent-ink:", style.look.accent_ink.as_str()),
        ] {
            let expected = format!("{prop} {val};");
            let in_active = active_block.is_some_and(|b| b.contains(&expected));
            let in_root = root_block.is_some_and(|b| b.contains(&expected));
            if !in_active && !in_root {
                faults.push(
                    Fault::new(format!("HTML missing resolved active token {expected}"), "")
                        .with_place("page"),
                );
            } else if active_block.is_some() && !in_active {
                faults.push(
                    Fault::new(
                        format!("{active_sel} block missing resolved token {expected}"),
                        "ensure [data-theme] overrides match active polarity",
                    )
                    .with_place("page"),
                );
            }
        }
        if !html.contains(&format!("data-theme=\"{}\"", style.polarity)) {
            faults.push(
                Fault::new(
                    format!(
                        "HTML root data-theme does not match polarity {:?}",
                        style.polarity
                    ),
                    "",
                )
                .with_place("page"),
            );
        }
        if !html.contains(&format!("content=\"{}\"", style.polarity)) {
            faults.push(
                Fault::new(
                    format!(
                        "HTML color-scheme does not match polarity {:?}",
                        style.polarity
                    ),
                    "",
                )
                .with_place("page"),
            );
        }
        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Checks page title, `brand.display-name`, `brand.short-name`, and `brand.slogan` in rendered text.
struct BrandTextCheck;
impl Check for BrandTextCheck {
    fn id(&self) -> &str {
        "w.brand_text"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::TextWrong
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let mut faults = Vec::new();
        let expected_title = plan_from_made(made)
            .map(|p| p.title)
            .or_else(|| extract_title_from_brief(make));
        let html_decoded = output_by_role(made, "page")
            .and_then(|o| std::str::from_utf8(&o.bytes).ok())
            .map(decode_html_entities);
        let twin_text =
            output_by_role(made, "twin").and_then(|o| std::str::from_utf8(&o.bytes).ok());

        if let Some(title) = expected_title {
            if let Some(ref html) = html_decoded
                && !html.contains(&title)
            {
                faults.push(
                    Fault::new(format!("page HTML missing title {title:?}"), "").with_place("page"),
                );
            }
            if let Some(md) = twin_text
                && !md.contains(&title)
            {
                faults.push(
                    Fault::new(format!("Markdown twin missing title {title:?}"), "")
                        .with_place("twin"),
                );
            }
        }

        let style = style_from_make(make);
        if let Some(display_name) = &style.brand.display_name {
            if let Some(ref html) = html_decoded
                && !html.contains(display_name)
            {
                faults.push(
                    Fault::new(
                        format!("page HTML missing brand.display-name {display_name:?}"),
                        "render brand display-name in header or hero",
                    )
                    .with_place("page"),
                );
            }
            if let Some(md) = twin_text
                && !md.contains(display_name)
            {
                faults.push(
                    Fault::new(
                        format!("Markdown twin missing brand.display-name {display_name:?}"),
                        "include brand display-name in Markdown twin",
                    )
                    .with_place("twin"),
                );
            }
        }
        if let Some(short_name) = &style.brand.short_name
            && style.web.header_behaviour != "none"
            && let Some(ref html) = html_decoded
            && !html.contains(short_name)
        {
            faults.push(
                Fault::new(
                    format!("page HTML missing brand.short-name {short_name:?}"),
                    "render brand short-name in nav bar",
                )
                .with_place("page"),
            );
        }
        if let Some(slogan) = &style.brand.slogan {
            if let Some(ref html) = html_decoded
                && !html.contains(slogan)
            {
                faults.push(
                    Fault::new(
                        format!("page HTML missing brand.slogan {slogan:?}"),
                        "render brand slogan in hero or intro",
                    )
                    .with_place("page"),
                );
            }
            if let Some(md) = twin_text
                && !md.contains(slogan)
            {
                faults.push(
                    Fault::new(
                        format!("Markdown twin missing brand.slogan {slogan:?}"),
                        "include brand slogan in Markdown twin",
                    )
                    .with_place("twin"),
                );
            }
        }

        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// Checks every declared section Place mark exists as `id="..."` in the standalone HTML.
struct MarksCheck;
impl Check for MarksCheck {
    fn id(&self) -> &str {
        "w.marks"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::Mark
    }
    fn run(&self, made: &Made, _make: &Make<'_>) -> Finding {
        let Some(page) = output_by_role(made, "page") else {
            return Finding::fail("missing page output");
        };
        let Ok(html) = std::str::from_utf8(&page.bytes) else {
            return Finding::fail("page is not UTF-8");
        };
        let mut faults = Vec::new();
        for mark in &made.marks {
            if mark.kind == MarkKind::Place {
                let target_id = match &mark.position {
                    MarkPosition::Text(s) => s.trim_start_matches('#').to_owned(),
                    _ => mark.id.clone(),
                };
                if !html.contains(&format!("id=\"{target_id}\""))
                    && !html.contains(&format!("id=\"{}\"", mark.id))
                {
                    faults.push(
                        Fault::new(
                            format!("mark {:?} missing HTML target id", mark.id),
                            "render section id",
                        )
                        .with_place("page"),
                    );
                }
            }
        }
        if faults.is_empty() {
            Finding::Pass
        } else {
            Finding::Faults(faults)
        }
    }
}

/// The design in the shape `cds checks --json` writes, put together from what the round already
/// holds of the door's answer, so that `cds` is not asked a second time.
fn design_of(make: &Make<'_>) -> Option<Value> {
    // Also the look a chosen page only points to, by the rule the page itself is built with.
    let design = DesignReader::new(make.entries, &[], None);
    let checks: Vec<Value> = make
        .entry_checks
        .iter()
        .filter_map(|check| {
            let entry = design.entry(&check.category)?;
            let mut out = serde_json::to_value(check).ok()?;
            let members = out.as_object_mut()?;
            members.retain(|_, v| !v.is_null());
            members.insert("id".into(), json!(check.check_id()));
            members.insert("entry".into(), json!(entry.resolved));
            if let Some(field) = entry.field(&check.field) {
                // Where an example shows the field it wins over the value, as in `cds checks`.
                if let Some(example) = &field.example {
                    members.insert("examples".into(), json!([{ "id": example.id }]));
                } else if let Some(value) = &field.value {
                    members.insert("value".into(), value.clone());
                }
                if let Some(unit) = &field.unit {
                    members.insert("unit".into(), json!(unit));
                }
            }
            Some(out)
        })
        .collect();
    if checks.is_empty() {
        return None;
    }
    let entries: Map<String, Value> = make
        .entries
        .keys()
        .chain(make.entry_checks.iter().map(|check| &check.category))
        .filter_map(|category| {
            let e = design.entry(category)?;
            let at = json!({ "piece": e.piece, "commit": e.commit, "digest": e.digest });
            Some((category.clone(), at))
        })
        .collect();
    Some(json!({
        "contract": 1,
        "kind": make.order.kind,
        "provenance": { "entries": entries },
        "checks": checks,
        "unchecked": [],
    }))
}

/// The declared contact values of this project: declared public, so no leak.
fn declared_values(made: &Made, make: &Make<'_>) -> Vec<String> {
    let Ok(cat) = assets::embedded_catalogue() else {
        return Vec::new();
    };
    let project = if let Some(p) = plan_from_made(made) {
        effective_project_handle(p.project.as_ref(), &p.work_name).to_owned()
    } else {
        WebPageBrief::from_map(&make.order.brief, make.order.rough)
            .ok()
            .map(|b| {
                let work = effective_work_name(make.order, &b);
                effective_project_handle(b.project.as_ref(), &work).to_owned()
            })
            .unwrap_or_default()
    };
    contact_values(&cat.contacts, &project)
}

type PageFindings = std::result::Result<Vec<gate::Finding>, String>;

/// One `cwbq` run answers `w.leak_scan`, `w.secrets` and `w.render`. It starts a browser, so the
/// three share it; the last run is kept under a name for everything that went into it.
#[derive(Default)]
struct PageGate(Mutex<Option<(String, PageFindings)>>);

impl PageGate {
    fn findings(&self, made: &Made, make: &Make<'_>) -> PageFindings {
        let mut scanners = Scanners::from_env();
        scanners.allow_values = declared_values(made, make);
        let design = design_of(make);
        let mut asked = json!([scanners.allow_values, design]).to_string();
        for out in &made.outputs {
            asked.push_str(&format!(" {} {}", out.role, sha256_digest(&out.bytes)));
        }
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((name, findings)) = last.as_ref()
            && *name == asked
        {
            return findings.clone();
        }
        let findings = safe_stage_dir("cwbq", made).and_then(|dir| {
            let mut report = gate::check_page(dir.path(), &scanners, design.as_ref())?;
            // What a model or a person judges is the root's to ask for and to record.
            let not_code: Vec<String> = make
                .entry_checks
                .iter()
                .filter(|c| c.who != Judged::Code)
                .map(|c| c.check_id())
                .collect();
            report.checks.retain(|c| !not_code.contains(&c.id));
            Ok(cwbq::findings(&report))
        });
        *last = Some((asked, findings.clone()));
        findings
    }
}

/// The check that a finding of `cwbq` belongs to.
fn answered_by(f: &gate::Finding) -> &'static str {
    match (f.rule.as_str(), f.at.as_str()) {
        ("leak", _) | ("scanner" | "unproven", "cwbq.leak") => "w.leak_scan",
        ("secret", _) | ("scanner" | "unproven", "cwbq.secret") => "w.secrets",
        _ => "w.render",
    }
}

/// `w.leak_scan`, `w.secrets` and `w.render`: what `cwbq` finds (Unproven without it).
struct CwbqCheck {
    id: &'static str,
    code: ReasonCode,
    page: Arc<PageGate>,
}

impl Check for CwbqCheck {
    fn id(&self) -> &str {
        self.id
    }
    fn code(&self) -> ReasonCode {
        self.code
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        match self.page.findings(made, make) {
            Err(why) => Finding::unproven(why),
            Ok(all) => findings_to_cgs(
                all.into_iter()
                    .filter(|f| answered_by(f) == self.id)
                    .collect(),
            ),
        }
    }
}

/// Wrapper over `cgswpages::classify::check` (`CGSW_CLASSIFIER`; Unproven when absent).
struct ClassifierCheck;
impl Check for ClassifierCheck {
    fn id(&self) -> &str {
        "w.classifier"
    }
    fn code(&self) -> ReasonCode {
        ReasonCode::OffStyle
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        let Some(cmd) = std::env::var_os("CGSW_CLASSIFIER") else {
            return Finding::unproven("CGSW_CLASSIFIER is not configured");
        };
        let cmd_path = PathBuf::from(cmd);
        if !cmd_path.is_file() {
            return Finding::unproven(format!(
                "CGSW_CLASSIFIER {} does not exist",
                cmd_path.display()
            ));
        }
        let page_val = match plan_from_made(made) {
            Some(p) => {
                let mut m = Map::new();
                m.insert("title".into(), json!(p.title));
                m.insert("tagline".into(), json!(p.tagline));
                m.insert("summary".into(), json!(p.summary));
                if let Some(note) = &p.footer_note {
                    m.insert("footerNote".into(), json!(note));
                }
                if let Some(h) = &p.hero {
                    m.insert(
                        "hero".into(),
                        json!({
                            "eyebrow": h.eyebrow,
                            "headline": h.headline,
                            "subcopy": h.subcopy,
                        }),
                    );
                }
                if !p.sections.is_empty() {
                    m.insert("sections".into(), json!(p.sections));
                }
                if let Some(proj) = &p.project {
                    m.insert(
                        "project".into(),
                        json!({
                            "what": proj.what,
                            "problem": proj.problem,
                            "apply": proj.apply,
                            "notfor": proj.notfor,
                            "points": proj.points,
                            "reasons": proj.reasons,
                        }),
                    );
                }
                Value::Object(m)
            }
            None => Value::Object(make.order.brief.clone()),
        };
        let readme = make
            .order
            .brief
            .get("project")
            .and_then(|p| p.get("readme"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let hits = classify::check(&page_val, readme, &Classifier::Command(cmd_path));
        findings_to_cgs(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(rule: &str, at: &str) -> gate::Finding {
        gate::Finding {
            rule: rule.into(),
            at: at.into(),
            detail: "why".into(),
        }
    }

    #[test]
    fn each_finding_of_the_gate_reaches_its_own_check() {
        for (rule, at, check) in [
            ("leak", "index.html:3: host", "w.leak_scan"),
            ("scanner", "cwbq.leak", "w.leak_scan"),
            ("secret", "output", "w.secrets"),
            ("scanner", "cwbq.secret", "w.secrets"),
            ("overflow", "index.html at 360px", "w.render"),
            ("design", "output", "w.render"),
            ("unproven", "cdsq.look.ink", "w.render"),
        ] {
            assert_eq!(answered_by(&found(rule, at)), check, "{rule} at {at}");
        }
    }

    #[test]
    fn what_stayed_open_is_unproven_and_what_failed_is_a_fault() {
        let open = found("scanner", "cwbq.a11y");
        assert!(matches!(
            findings_to_cgs(vec![open.clone()]),
            Finding::Unproven { .. }
        ));
        assert!(matches!(
            findings_to_cgs(vec![open, found("axe", "index.html")]),
            Finding::Faults(faults) if faults.len() == 1
        ));
        assert_eq!(findings_to_cgs(Vec::new()), Finding::Pass);
    }
}
