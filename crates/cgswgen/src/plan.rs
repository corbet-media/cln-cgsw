//! Compile a `web.page` order, `cds` entries, inputs, and contracted parts into a [`WebPagePlan`].

use std::collections::BTreeMap;

use cgs::descriptions::{EntryView, FieldAdjustment, MadeNotFollowed};
use cgs::door::Usual;
use cgs::kit::{InputBlob, Make, PartsCall};
use cgs::noun::{Mark, MarkKind, MarkPosition, Order, PersonNote};
use cgs::parts::{PartOrder, PartResults};
use cgs::{Refusal, Result};
use cgs_design::number::{Form, Habit, Numbers};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::brief::{
    GraphicPartSpec, ImagePartSpec, ProjectSpec, RedirectSpec, TextPartSpec, WebCta, WebMetric,
    WebPageBrief,
};
use crate::design_files::{Held, Listed};
use crate::style::ResolvedWebStyle;
use crate::tone;

/// Resolved figure ready for rendering inside `index.html` and `twin.md`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFigure {
    pub id: String,
    pub caption: String,
    pub alt: String,
    pub media_type: String,
    /// Raw bytes for SVG or PNG figure artwork.
    pub data_base64: String,
}

/// Resolved hero block ready for rendering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedHero {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyebrow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcopy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<PlannedFigure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cta: Vec<WebCta>,
}

/// Resolved card item inside a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedItem {
    pub title: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

/// Resolved body section inside `<main>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSection {
    pub id: String,
    pub title: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PlannedItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metrics: Vec<WebMetric>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cta: Vec<WebCta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<PlannedFigure>,
}

/// Deterministic plan handed to `<tool> build --plan <plan.json> --out <dir>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPagePlan {
    pub work_name: String,
    pub version: String,
    pub title: String,
    pub tagline: String,
    pub summary: String,
    pub language: String,
    pub page_role: String,
    pub style: ResolvedWebStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalogue_sections: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<PlannedHero>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<PlannedSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirects: Vec<RedirectSpec>,
    pub cache_max_age_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<BTreeMap<String, String>>,
    pub card_eyebrow: String,
    pub card_title: String,
    pub card_tagline: String,
    pub card_footer: String,
    pub marks: Vec<Mark>,
    /// The fonts and logo files that lie beside the plan.
    #[serde(default)]
    pub files: Listed,
    /// The same, read.
    #[serde(skip)]
    pub held: Held,
}

impl WebPagePlan {
    /// The writer of the page's numbers, and what to tell where its language cannot be written
    /// as the design asks.
    #[must_use]
    pub fn numbers(&self) -> (Numbers, Option<FieldAdjustment>) {
        let form = match self.style.graphic.number_format.as_str() {
            // A description's older word for the same.
            "comma-thousands" => Form::Grouped,
            word => Form::named(word).unwrap_or(Form::Plain),
        };
        Numbers::new(form, Habit::USUAL, Some(&self.language))
    }

    /// A metric's value as the page shows it. What is no decimal number is the orderer's wording
    /// and stays.
    #[must_use]
    pub fn metric_text(&self, value: &Value) -> String {
        let raw = match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        self.numbers().0.write(raw.trim()).unwrap_or(raw)
    }
}

/// Compiled plan plus provenance records returned to `Generator::assemble`.
pub struct PlanOutcome {
    pub plan: WebPagePlan,
    pub contracted_parts: Vec<(String, String)>,
    pub skipped_parts: Vec<(String, String, String)>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
    pub tone_guidance: tone::ToneGuidance,
}

enum PartSlot {
    HeroShort,
    HeroVisual {
        id: String,
        alt: String,
        caption: String,
    },
    SectionText(usize),
    SectionShort(usize),
    SectionFigure {
        sec_idx: usize,
        fig_idx: usize,
        id: String,
        alt: String,
        caption: String,
    },
}

struct PendingOrder {
    slot: PartSlot,
    role: String,
    kind: String,
    optional: bool,
    depends_on_part: Option<String>,
    order: PartOrder,
}

fn push_text_part(
    pending: &mut Vec<PendingOrder>,
    spec: &TextPartSpec,
    slot: PartSlot,
    entries: &BTreeMap<String, EntryView>,
    rough: bool,
) -> Result<()> {
    let mut po = PartOrder::new(&spec.role, &spec.kind).with_brief(spec.brief.clone());
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    if !spec.entries.contains_key("tone")
        && let Some(tv) = entries.get("tone")
    {
        po = po.with_entry("tone", &tv.resolved);
    }
    if let Some(sh) = &spec.share {
        po = po.with_share(sh.to_cgs_money()?);
    }
    if rough || spec.rough.unwrap_or(false) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    pending.push(PendingOrder {
        slot,
        role: spec.role.clone(),
        kind: spec.kind.clone(),
        optional: spec.optional,
        depends_on_part: None,
        order: po,
    });
    Ok(())
}

fn push_image_part(
    pending: &mut Vec<PendingOrder>,
    spec: &ImagePartSpec,
    slot: PartSlot,
    entries: &BTreeMap<String, EntryView>,
    rough: bool,
) -> Result<()> {
    let mut po = PartOrder::new(&spec.role, "image.picture").with_brief(spec.brief.clone());
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    if !spec.entries.contains_key("image")
        && let Some(iv) = entries.get("image")
    {
        po = po.with_entry("image", &iv.resolved);
    }
    if let Some(sh) = &spec.share {
        po = po.with_share(sh.to_cgs_money()?);
    }
    if rough || spec.rough.unwrap_or(false) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    pending.push(PendingOrder {
        slot,
        role: spec.role.clone(),
        kind: "image.picture".to_owned(),
        optional: spec.optional,
        depends_on_part: None,
        order: po,
    });
    Ok(())
}

fn push_graphic_part(
    pending: &mut Vec<PendingOrder>,
    spec: &GraphicPartSpec,
    slot: PartSlot,
    entries: &BTreeMap<String, EntryView>,
    rough: bool,
) -> Result<()> {
    let mut po = PartOrder::new(&spec.role, &spec.kind).with_brief(spec.brief.clone());
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    if !spec.entries.contains_key("graphic")
        && let Some(gv) = entries.get("graphic")
    {
        po = po.with_entry("graphic", &gv.resolved);
    }
    if let Some(sh) = &spec.share {
        po = po.with_share(sh.to_cgs_money()?);
    }
    if rough || spec.rough.unwrap_or(false) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    pending.push(PendingOrder {
        slot,
        role: spec.role.clone(),
        kind: spec.kind.clone(),
        optional: spec.optional,
        depends_on_part: spec.input_part.clone(),
        order: po,
    });
    Ok(())
}

/// Resolved part payload fed into [`compile_with_resolved`].
#[derive(Clone, Debug)]
pub struct ResolvedPart {
    pub role: String,
    pub kind: String,
    pub work: cgs::noun::VersionRef,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

/// Returns a stable work slug from `order.work` or, when unnamed, `brief.effective_title()`.
pub fn effective_work_name(order: &Order, brief: &WebPageBrief) -> String {
    order.work.clone().unwrap_or_else(|| {
        brief
            .effective_title()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_owned()
    })
}

/// Shared public contact handle slug (`project.name` when non-empty, else `work_name`).
pub fn effective_project_handle<'a>(
    project: Option<&'a ProjectSpec>,
    work_name: &'a str,
) -> &'a str {
    project
        .map(|p| p.name.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(work_name)
}

fn select_part_output(
    work: &cgs::parts::PartWork,
    kind: &str,
    role: &str,
) -> Result<(String, String)> {
    let preferred: &[&str] = match kind {
        "text.short" | "text.passage" => &["text"],
        "text.script" => &["script", "text"],
        "image.picture" => &["picture"],
        k if k.starts_with("graphic.") => &["svg", "png"],
        _ => &[],
    };
    for wanted in preferred {
        if let Some(found) = work.outputs.iter().find(|o| o.role == *wanted) {
            return Ok((found.role.clone(), found.media_type.clone()));
        }
    }
    Err(Refusal::unavailable(format!(
        "part {role:?} ({kind}) has no output with expected KINDS role {:?}",
        preferred
    )))
}

fn decode_text_part_bytes(role: &str, kind: &str, bytes: &[u8]) -> Result<String> {
    let raw = String::from_utf8(bytes.to_vec())
        .map_err(|_| Refusal::invalid(format!("part {role:?} output is not UTF-8")))?;
    if kind == "text.script"
        && let Ok(val) = serde_json::from_str::<Value>(&raw)
    {
        let lines_arr = val
            .as_array()
            .or_else(|| val.get("lines").and_then(Value::as_array));
        if let Some(lines) = lines_arr {
            let mut rendered = Vec::new();
            for item in lines {
                let speaker = item
                    .get("speaker")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let text = item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if !text.is_empty() {
                    if speaker.is_empty() {
                        rendered.push(text.to_owned());
                    } else {
                        rendered.push(format!("{speaker}: {text}"));
                    }
                }
            }
            if !rendered.is_empty() {
                return Ok(rendered.join("\n\n"));
            }
        }
    }
    Ok(raw.trim().to_owned())
}
pub fn compile(make: &Make<'_>) -> Result<PlanOutcome> {
    compile_inputs(
        make.order,
        make.entries,
        make.design.usual(),
        make.inputs,
        make.person_words,
        make.preset,
        make.parts,
    )
}

/// Lower-level compilation helper callable both by `Generator::assemble` and integration tests.
pub fn compile_inputs(
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    usual: &Usual,
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    person_words: &[PersonNote],
    _preset: Option<&Map<String, Value>>,
    parts_call: Option<&PartsCall<'_>>,
) -> Result<PlanOutcome> {
    let brief = WebPageBrief::from_map(&order.brief, order.rough)?;
    let pending = collect_pending_orders(
        &brief,
        &order_language(&brief, order, entries),
        entries,
        order.rough,
    )?;
    let mut resolved = BTreeMap::new();
    let mut skipped = Vec::new();
    if !pending.is_empty() {
        let Some(pc) = parts_call else {
            return Err(Refusal::unavailable(
                "part orders present in brief, but no PartsCall router was provided",
            ));
        };
        let (independent, mut dependent): (Vec<PendingOrder>, Vec<PendingOrder>) = pending
            .into_iter()
            .partition(|p| p.depends_on_part.is_none());

        let record_batch = |batch: &[PendingOrder],
                            resolved: &mut BTreeMap<String, ResolvedPart>,
                            skipped: &mut Vec<(String, String, String)>,
                            refs: &mut BTreeMap<String, cgs::noun::VersionRef>|
         -> Result<()> {
            if batch.is_empty() {
                return Ok(());
            }
            let reqs: Vec<PartOrder> = batch.iter().map(|p| p.order.clone()).collect();
            let results: PartResults = pc.order(&reqs)?;
            for item in batch {
                if let Some(work) = results.works.get(&item.role) {
                    let (out_role, out_media) = select_part_output(work, &item.kind, &item.role)?;
                    let bytes = work.read_output(&out_role)?;
                    let vref = work.version_ref();
                    refs.insert(item.role.clone(), vref);
                    resolved.insert(
                        item.role.clone(),
                        ResolvedPart {
                            role: item.role.clone(),
                            kind: item.kind.clone(),
                            work: vref,
                            media_type: out_media,
                            bytes,
                        },
                    );
                } else if let Some(err) = results.missing.get(&item.role) {
                    if item.optional {
                        skipped.push((item.role.clone(), item.kind.clone(), err.reason.clone()));
                    } else {
                        return Err(err.clone());
                    }
                }
            }
            Ok(())
        };

        let mut work_refs = BTreeMap::new();
        record_batch(&independent, &mut resolved, &mut skipped, &mut work_refs)?;
        for item in &mut dependent {
            if let Some(dep_role) = &item.depends_on_part {
                let vref = work_refs.get(dep_role).copied().ok_or_else(|| {
                    Refusal::not_found(format!(
                        "part {:?}: inputPart {dep_role:?} was not built cleanly before dependent part",
                        item.role
                    ))
                })?;
                item.order.inputs.push(cgs::noun::Input::Creation {
                    role: "picture".to_owned(),
                    creation: vref.creation,
                    version: vref.version,
                });
            }
        }
        record_batch(&dependent, &mut resolved, &mut skipped, &mut work_refs)?;
    }
    compile_with_resolved(
        order,
        entries,
        usual,
        inputs,
        person_words,
        &resolved,
        skipped,
    )
}

fn order_language(
    _brief: &WebPageBrief,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
) -> String {
    if let Some(lang) = &order.language {
        return lang.clone();
    }
    let tg = tone::resolve_tone(entries);
    tg.language_tag.unwrap_or_else(|| "en".to_owned())
}

/// Collects the list of `PartOrder` specifications declared by `brief`.
pub fn part_orders_for(
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
) -> Result<Vec<PartOrder>> {
    let brief = WebPageBrief::from_map(&order.brief, order.rough)?;
    let lang = order_language(&brief, order, entries);
    Ok(collect_pending_orders(&brief, &lang, entries, order.rough)?
        .into_iter()
        .map(|p| p.order)
        .collect())
}

fn collect_pending_orders(
    brief: &WebPageBrief,
    _language: &str,
    entries: &BTreeMap<String, EntryView>,
    rough: bool,
) -> Result<Vec<PendingOrder>> {
    let mut pending = Vec::new();
    if let Some(hero) = &brief.hero {
        if let Some(sp) = &hero.short_part {
            push_text_part(&mut pending, sp, PartSlot::HeroShort, entries, rough)?;
        }
        if let Some(ip) = &hero.image_part {
            push_image_part(
                &mut pending,
                ip,
                PartSlot::HeroVisual {
                    id: "hero-visual".to_owned(),
                    alt: format!("{} illustration", brief.effective_title()),
                    caption: String::new(),
                },
                entries,
                rough,
            )?;
        } else if let Some(gp) = &hero.graphic_part {
            push_graphic_part(
                &mut pending,
                gp,
                PartSlot::HeroVisual {
                    id: "hero-visual".to_owned(),
                    alt: format!("{} diagram", brief.effective_title()),
                    caption: String::new(),
                },
                entries,
                rough,
            )?;
        }
    }

    for (sec_idx, sec) in brief.sections.iter().enumerate() {
        if let Some(tp) = &sec.text_part {
            push_text_part(
                &mut pending,
                tp,
                PartSlot::SectionText(sec_idx),
                entries,
                rough,
            )?;
        }
        if let Some(sp) = &sec.short_part {
            push_text_part(
                &mut pending,
                sp,
                PartSlot::SectionShort(sec_idx),
                entries,
                rough,
            )?;
        }
        for (fig_idx, fig) in sec.figures.iter().enumerate() {
            let alt = fig
                .alt
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if fig.caption.trim().is_empty() {
                        format!("Figure {}", fig.id)
                    } else {
                        fig.caption.clone()
                    }
                });
            if let Some(ip) = &fig.image_part {
                push_image_part(
                    &mut pending,
                    ip,
                    PartSlot::SectionFigure {
                        sec_idx,
                        fig_idx,
                        id: fig.id.clone(),
                        alt,
                        caption: fig.caption.clone(),
                    },
                    entries,
                    rough,
                )?;
            } else if let Some(gp) = &fig.graphic_part {
                push_graphic_part(
                    &mut pending,
                    gp,
                    PartSlot::SectionFigure {
                        sec_idx,
                        fig_idx,
                        id: fig.id.clone(),
                        alt,
                        caption: fig.caption.clone(),
                    },
                    entries,
                    rough,
                )?;
            }
        }
    }
    Ok(pending)
}

/// Pure compiler given pre-resolved part payloads (usable both by [`compile_inputs`] and unit tests).
pub fn compile_with_resolved(
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    usual: &Usual,
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    person_words: &[PersonNote],
    resolved_parts: &BTreeMap<String, ResolvedPart>,
    skipped_parts: Vec<(String, String, String)>,
) -> Result<PlanOutcome> {
    let brief = WebPageBrief::from_map(&order.brief, order.rough)?;
    let work_name = effective_work_name(order, &brief);

    let style = ResolvedWebStyle::resolve_with_usual(entries, person_words, usual);
    let language = order
        .language
        .clone()
        .or_else(|| style.tone.language_tag.clone())
        .unwrap_or_else(|| "en".to_owned());

    let shape = |s: &str| tone::apply_prefer_words(s, &style.tone.prefer_words);
    let head_shape = |s: &str| {
        let swapped = tone::apply_prefer_words(s, &style.tone.prefer_words);
        tone::apply_heading_case(&swapped, &style.tone.heading_case)
    };

    let pending = collect_pending_orders(&brief, &language, entries, order.rough)?;

    let mut contracted_parts = Vec::new();
    let mut hero_subcopy_part: Option<String> = None;
    let mut hero_visual_part: Option<PlannedFigure> = None;
    let mut sec_text_parts: BTreeMap<usize, String> = BTreeMap::new();
    let mut sec_short_parts: BTreeMap<usize, String> = BTreeMap::new();
    let mut sec_fig_parts: BTreeMap<(usize, usize), PlannedFigure> = BTreeMap::new();

    for item in &pending {
        if let Some(rp) = resolved_parts.get(&item.role) {
            contracted_parts.push((item.role.clone(), item.kind.clone()));
            match &item.slot {
                PartSlot::HeroShort => {
                    hero_subcopy_part =
                        Some(decode_text_part_bytes(&item.role, &item.kind, &rp.bytes)?);
                }
                PartSlot::HeroVisual { id, alt, caption } => {
                    hero_visual_part = Some(PlannedFigure {
                        id: id.clone(),
                        caption: caption.clone(),
                        alt: alt.clone(),
                        media_type: rp.media_type.clone(),
                        data_base64: encode_base64(&rp.bytes),
                    });
                }
                PartSlot::SectionText(idx) => {
                    sec_text_parts.insert(
                        *idx,
                        decode_text_part_bytes(&item.role, &item.kind, &rp.bytes)?,
                    );
                }
                PartSlot::SectionShort(idx) => {
                    sec_short_parts.insert(
                        *idx,
                        decode_text_part_bytes(&item.role, &item.kind, &rp.bytes)?,
                    );
                }
                PartSlot::SectionFigure {
                    sec_idx,
                    fig_idx,
                    id,
                    alt,
                    caption,
                } => {
                    sec_fig_parts.insert(
                        (*sec_idx, *fig_idx),
                        PlannedFigure {
                            id: id.clone(),
                            caption: caption.clone(),
                            alt: alt.clone(),
                            media_type: rp.media_type.clone(),
                            data_base64: encode_base64(&rp.bytes),
                        },
                    );
                }
            }
        }
    }

    let read_input_figure =
        |where_at: &str, role: &str, id: &str, alt: &str, caption: &str| -> Result<PlannedFigure> {
            let blob = inputs
                .get(role)
                .and_then(|blobs| blobs.first())
                .ok_or_else(|| {
                    Refusal::not_found(format!(
                        "{where_at}: inputRole {role:?} not found in order.inputs"
                    ))
                })?;
            Ok(PlannedFigure {
                id: id.to_owned(),
                caption: caption.to_owned(),
                alt: blob
                    .creation
                    .alt
                    .values()
                    .find(|s| !s.trim().is_empty())
                    .cloned()
                    .unwrap_or_else(|| alt.to_owned()),
                media_type: blob.descriptor.media_type.clone(),
                data_base64: encode_base64(&blob.bytes),
            })
        };

    let read_input_text = |where_at: &str, role: &str| -> Result<String> {
        let blob = inputs
            .get(role)
            .and_then(|blobs| blobs.first())
            .ok_or_else(|| {
                Refusal::not_found(format!(
                    "{where_at}: inputRole {role:?} not found in order.inputs"
                ))
            })?;
        let text = std::str::from_utf8(&blob.bytes).map_err(|_| {
            Refusal::invalid(format!(
                "{where_at}: inputRole {role:?} bytes are not valid UTF-8"
            ))
        })?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(Refusal::invalid(format!(
                "{where_at}: inputRole {role:?} text input is blank"
            )));
        }
        Ok(trimmed.to_owned())
    };

    let title = head_shape(&brief.effective_title());
    let tagline = shape(&brief.effective_tagline());
    let summary = shape(
        brief
            .summary
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&tagline),
    );
    let page_role = brief
        .page_role
        .clone()
        .unwrap_or_else(|| style.web.page_role.clone());

    let planned_hero = match &brief.hero {
        Some(h) => {
            let subcopy = hero_subcopy_part
                .or_else(|| h.subcopy.clone())
                .map(|s| shape(&s));
            let figure = if let Some(fig) = hero_visual_part {
                Some(fig)
            } else if let Some(ir) = &h.input_role {
                Some(read_input_figure(
                    "hero.inputRole",
                    ir,
                    "hero-visual",
                    &format!("{title} visual"),
                    "",
                )?)
            } else {
                None
            };
            Some(PlannedHero {
                eyebrow: h.eyebrow.as_deref().map(shape),
                headline: h.headline.as_deref().map(head_shape),
                subcopy,
                figure,
                code: h.code.clone(),
                cta: h.cta.clone(),
            })
        }
        None => None,
    };

    let mut planned_sections = Vec::with_capacity(brief.sections.len());
    let mut marks = vec![Mark {
        id: "section".to_owned(),
        kind: MarkKind::Place,
        position: MarkPosition::Text("#section".to_owned()),
        length: None,
        words: Some(title.clone()),
    }];
    let mut tone_texts = vec![title.clone(), tagline.clone()];
    if let Some(hero) = &planned_hero {
        if let Some(hl) = &hero.headline {
            tone_texts.push(hl.clone());
        }
        if let Some(sc) = &hero.subcopy {
            tone_texts.push(sc.clone());
        }
    }

    for (sec_idx, sec) in brief.sections.iter().enumerate() {
        let sec_title = head_shape(&sec.title);
        tone_texts.push(sec_title.clone());
        let mut paragraphs: Vec<String> = sec.paragraphs.iter().map(|p| shape(p)).collect();
        if let Some(txt) = sec_text_parts.remove(&sec_idx) {
            for para in txt.split("\n\n").map(str::trim).filter(|s| !s.is_empty()) {
                paragraphs.push(shape(para));
            }
        }
        if let Some(short) = sec_short_parts.remove(&sec_idx) {
            paragraphs.insert(0, shape(&short));
        }
        if let Some(ir) = &sec.input_role {
            let txt = read_input_text(&format!("sections[{sec_idx}].inputRole"), ir)?;
            for para in txt.split("\n\n").map(str::trim).filter(|s| !s.is_empty()) {
                paragraphs.push(shape(para));
            }
        }
        for p in &paragraphs {
            tone_texts.push(p.clone());
        }

        let items: Vec<PlannedItem> = sec
            .items
            .iter()
            .map(|it| PlannedItem {
                title: head_shape(&it.title),
                text: shape(&it.text),
                evidence: it.evidence.clone(),
            })
            .collect();

        let mut figures = Vec::new();
        for (fig_idx, fig) in sec.figures.iter().enumerate() {
            if let Some(f) = sec_fig_parts.remove(&(sec_idx, fig_idx)) {
                figures.push(f);
            } else if let Some(ir) = &fig.input_role {
                let f = read_input_figure(
                    &format!("sections[{sec_idx}].figures[{fig_idx}].inputRole"),
                    ir,
                    &fig.id,
                    fig.alt.as_deref().unwrap_or(&fig.caption),
                    &fig.caption,
                )?;
                figures.push(f);
            }
        }

        marks.push(Mark {
            id: sec.id.clone(),
            kind: MarkKind::Place,
            position: MarkPosition::Text(format!("#{}", sec.id)),
            length: None,
            words: Some(sec_title.clone()),
        });

        planned_sections.push(PlannedSection {
            id: sec.id.clone(),
            title: sec_title,
            role: sec.role.clone().unwrap_or_else(|| "body".to_owned()),
            paragraphs,
            items,
            metrics: sec.metrics.clone().unwrap_or_default(),
            code: sec.code.clone(),
            cta: sec.cta.clone(),
            figures,
        });
    }

    // Add Place marks for catalogue section templates that render semantic anchor IDs.
    for sec_name in &brief.catalogue {
        let dom_id = match sec_name.split('.').next() {
            Some("does") => Some("what"),
            Some("why") => Some("why"),
            Some("where") => Some("where"),
            Some("who") => Some("contact"),
            _ => None,
        };
        if let Some(id) = dom_id
            && marks.iter().all(|m| m.id != id)
        {
            marks.push(Mark {
                id: id.to_owned(),
                kind: MarkKind::Place,
                position: MarkPosition::Text(format!("#{id}")),
                length: None,
                words: Some(title.clone()),
            });
        }
    }

    let card_eyebrow = brief
        .project
        .as_ref()
        .map(|p| p.family_title.clone())
        .or_else(|| style.brand.display_name.clone())
        .unwrap_or_else(|| page_role.to_ascii_uppercase());
    let card_title = title.clone();
    let card_tagline = tagline.clone();
    let card_footer = brief
        .project
        .as_ref()
        .map(|p| p.version.clone())
        .unwrap_or_else(|| page_role.clone());

    let tone_guidance = style.tone.clone();
    let not_followed = style.not_followed.clone();
    let used_fields = style.used_fields.clone();

    let plan = WebPagePlan {
        work_name,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        title,
        tagline,
        summary,
        language,
        page_role,
        style,
        catalogue_sections: brief.catalogue,
        project: brief.project,
        hero: planned_hero,
        sections: planned_sections,
        redirects: brief.redirects,
        cache_max_age_seconds: brief.cache_max_age_seconds.unwrap_or(300),
        footer_note: brief.footer_note,
        alt: brief.alt,
        card_eyebrow,
        card_title,
        card_tagline,
        card_footer,
        marks,
        files: Listed::default(),
        held: Held::default(),
    };

    Ok(PlanOutcome {
        plan,
        contracted_parts,
        skipped_parts,
        used_fields,
        not_followed,
        tone_guidance,
    })
}

/// Pure-Rust RFC 4648 standard base64 encoder (avoids extra dependencies).
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b2 & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}
