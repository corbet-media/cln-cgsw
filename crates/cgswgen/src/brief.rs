//! Brief types, JSON Schema, and all-faults-at-once validation for `web.page`.

use std::collections::{BTreeMap, BTreeSet};

use cgs::noun::{Rights, ThirdParty, is_work_path};
use cgs::{Refusal, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::assets;
use crate::manifest;

pub const KIND_WEB: &str = "web.page";

pub const VALID_GRAPHIC_KINDS: [&str; 5] = [
    "graphic.chart",
    "graphic.diagram",
    "graphic.icon",
    "graphic.card",
    "graphic.markup",
];

pub const VALID_TEXT_KINDS: [&str; 3] = ["text.passage", "text.short", "text.script"];

pub const VALID_PAGE_ROLES: [&str; 6] = [
    "landing",
    "product",
    "docs",
    "article",
    "directory",
    "profile",
];

fn is_plain_role(role: &str) -> bool {
    !role.contains('/') && is_work_path(role)
}

/// Third-party rights entry declared on the brief.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefThirdParty {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub what: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub source: String,
}

/// Rights carried into `CreationInfo.rights`, stated explicitly by whoever orders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefRights {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub holder: String,
    /// An SPDX licence expression.
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    /// ISO 3166-1 alpha-2 codes, or `001` for the world.
    #[schemars(length(min = 1))]
    pub territories: Vec<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub audience: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<BriefThirdParty>,
}

impl BriefRights {
    fn collect_faults(&self, faults: &mut Vec<String>) {
        if self.holder.trim().is_empty() {
            faults.push("rights.holder: must not be blank (state the rights holder)".to_owned());
        }
        if self.license.trim().is_empty() {
            faults.push("rights.license: must not be blank (state an SPDX licence)".to_owned());
        }
        if self.audience.trim().is_empty() {
            faults.push("rights.audience: must not be blank (state intended audience)".to_owned());
        }
        if self.territories.is_empty() || self.territories.iter().any(|t| t.trim().is_empty()) {
            faults.push(
                "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
            );
        }
        for (i, tp) in self.third_party.iter().enumerate() {
            if tp.what.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].what: must not be blank"));
            }
            if tp.license.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].license: must not be blank"));
            }
            if tp.source.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].source: must not be blank"));
            }
        }
    }

    pub fn to_cgs_rights(&self) -> Rights {
        Rights {
            holder: self.holder.clone(),
            license: self.license.clone(),
            territories: self.territories.clone(),
            audience: self.audience.clone(),
            third_party: self
                .third_party
                .iter()
                .map(|tp| ThirdParty {
                    what: tp.what.clone(),
                    license: tp.license.clone(),
                    source: tp.source.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefShare {
    #[schemars(regex(pattern = r"^(0|[1-9][0-9]*)(\.[0-9]+)?$"))]
    pub amount: String,
    #[schemars(length(min = 3, max = 3))]
    pub currency: String,
}

impl BriefShare {
    pub fn to_cgs_money(&self) -> Result<cgs::noun::Money> {
        let amt = cgs::noun::Amount::parse(&self.amount)
            .map_err(|r| Refusal::invalid(format!("share.amount: {}", r.reason)))?;
        if self.currency != "USD" {
            return Err(Refusal::invalid("share.currency: must be USD"));
        }
        Ok(cgs::noun::Money {
            amount: amt,
            currency: self.currency.clone(),
        })
    }
}

fn default_text_kind() -> String {
    "text.passage".to_owned()
}

/// Contracted `text.*` part specification (`text.passage`, `text.short`, or `text.script`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextPartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[serde(default = "default_text_kind")]
    pub kind: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
}

/// Contracted `image.picture` part specification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImagePartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
}

/// Contracted `graphic.*` part specification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GraphicPartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub kind: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_part: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
}

fn default_redirect_status() -> u16 {
    308
}

/// One HTTP redirect rule carried into the host-agnostic `manifest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RedirectSpec {
    #[schemars(length(min = 1), regex(pattern = r"^/"))]
    pub from: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub to: String,
    #[serde(default = "default_redirect_status")]
    pub status: u16,
}

fn default_primary_cta() -> bool {
    true
}

/// Call-to-action button or link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebCta {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub label: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub href: String,
    #[serde(default = "default_primary_cta")]
    pub primary: bool,
}

/// Visual figure placed in the hero or a body section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebFigure {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_part: Option<ImagePartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphic_part: Option<GraphicPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
}

/// Bullet or card item inside a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebItem {
    pub title: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

/// Numeric metric callout inside a section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebMetric {
    pub label: String,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Opening hero content block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeroSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyebrow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcopy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_part: Option<TextPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_part: Option<ImagePartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphic_part: Option<GraphicPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cta: Vec<WebCta>,
}

/// Body section inside `<main>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebSectionSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<WebItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Vec<WebMetric>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cta: Vec<WebCta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_part: Option<TextPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_part: Option<TextPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<WebFigure>,
}

/// Project-page fields matching `cgsw`'s `fields.toml` and `catalogue/` templates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectPoint {
    pub title: String,
    pub text: String,
    pub evidence: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectReason {
    pub text: String,
    pub evidence: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectMirror {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectSibling {
    pub name: String,
    pub url: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectStep {
    pub title: String,
    pub code: String,
    pub kind: String,
    #[serde(default)]
    pub proof: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectSpec {
    pub name: String,
    #[serde(default = "default_project_kind")]
    pub kind: String,
    #[serde(default = "default_family")]
    pub family: String,
    #[serde(default = "default_family_title")]
    pub family_title: String,
    #[serde(default)]
    pub family_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_licence")]
    pub licence: String,
    #[serde(default)]
    pub language: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<String>,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<ProjectMirror>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub siblings: Vec<ProjectSibling>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ProjectStep>,
    #[serde(default)]
    pub proof_commit: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub what: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<ProjectPoint>,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<ProjectReason>,
    #[serde(default)]
    pub apply: Option<String>,
    #[serde(default)]
    pub notfor: Option<String>,
    #[serde(default)]
    pub readme: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbid: Vec<String>,
}

fn default_project_kind() -> String {
    "tool".to_owned()
}
fn default_family() -> String {
    "house".to_owned()
}
fn default_family_title() -> String {
    "House".to_owned()
}
fn default_version() -> String {
    "unreleased".to_owned()
}
fn default_licence() -> String {
    "LGPL-3.0-only".to_owned()
}

/// Complete brief payload for `web.page`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebPageBrief {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalogue: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<HeroSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<WebSectionSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirects: Vec<RedirectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_max_age_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<BTreeMap<String, String>>,
    pub rights: BriefRights,
}

impl WebPageBrief {
    /// Parses and validates `order.brief`, reporting all faults at once.
    pub fn from_map(map: &Map<String, Value>, rough: bool) -> Result<Self> {
        let brief: WebPageBrief = serde_json::from_value(Value::Object(map.clone()))
            .map_err(|e| Refusal::invalid(format!("web.page brief: {e}")))?;

        let mut faults = Vec::new();
        brief.rights.collect_faults(&mut faults);

        let has_title = brief.title.as_deref().is_some_and(|t| !t.trim().is_empty())
            || brief
                .project
                .as_ref()
                .is_some_and(|p| !p.name.trim().is_empty());
        if !has_title {
            faults.push("title (or project.name): must not be blank".to_owned());
        }

        if let Some(role) = &brief.page_role
            && !VALID_PAGE_ROLES.contains(&role.as_str())
        {
            faults.push(format!(
                "pageRole: {role:?} must be one of {:?}",
                VALID_PAGE_ROLES
            ));
        }

        let known_catalogue = catalogue_section_names();
        for name in &brief.catalogue {
            if !known_catalogue.contains(name) {
                faults.push(format!(
                    "catalogue: unknown section {name:?} (not in catalogue/)"
                ));
            }
        }

        if !rough
            && brief.sections.is_empty()
            && brief.catalogue.is_empty()
            && brief.project.is_none()
            && brief.hero.is_none()
        {
            faults.push(
                "brief must provide sections, catalogue, project, or hero when rough is false"
                    .to_owned(),
            );
        }

        for (i, red) in brief.redirects.iter().enumerate() {
            if !red.from.starts_with('/') {
                faults.push(format!("redirects[{i}].from: must start with '/'"));
            }
            faults.extend(manifest::validate_redirect_target(
                &format!("redirects[{i}].to"),
                &red.to,
            ));
            if !matches!(red.status, 301 | 302 | 307 | 308) {
                faults.push(format!(
                    "redirects[{i}].status: {} must be 301, 302, 307, or 308",
                    red.status
                ));
            }
        }

        let mut seen_roles = BTreeSet::new();
        // Track visual part declarations (`role -> (kind, has_input_part)`) to validate `inputPart` before batch 1 runs.
        let mut visual_parts: BTreeMap<String, (String, bool)> = BTreeMap::new();
        let mut pending_input_parts: Vec<(String, String, String)> = Vec::new();

        if let Some(hero) = &brief.hero {
            let mut hero_visuals = 0u8;
            if hero.image_part.is_some() {
                hero_visuals += 1;
            }
            if hero.graphic_part.is_some() {
                hero_visuals += 1;
            }
            if hero.input_role.is_some() {
                hero_visuals += 1;
            }
            if hero_visuals > 1 {
                faults.push(
                    "hero: specify at most one of imagePart, graphicPart, or inputRole".to_owned(),
                );
            }
            if let Some(sp) = &hero.short_part {
                check_part_role("hero.shortPart", &sp.role, &mut seen_roles, &mut faults);
                if rough && sp.rough == Some(false) {
                    faults
                        .push("hero.shortPart.rough: cannot be false on a rough order".to_owned());
                }
                if !VALID_TEXT_KINDS.contains(&sp.kind.as_str()) {
                    faults.push(format!("hero.shortPart.kind: invalid kind {:?}", sp.kind));
                }
                if let Some(sh) = &sp.share
                    && let Err(r) = sh.to_cgs_money()
                {
                    faults.push(format!("hero.shortPart.{}", r.reason));
                }
            }
            if let Some(ip) = &hero.image_part {
                check_part_role("hero.imagePart", &ip.role, &mut seen_roles, &mut faults);
                visual_parts.insert(ip.role.clone(), ("image.picture".to_owned(), false));
                if rough && ip.rough == Some(false) {
                    faults
                        .push("hero.imagePart.rough: cannot be false on a rough order".to_owned());
                }
                if let Some(sh) = &ip.share
                    && let Err(r) = sh.to_cgs_money()
                {
                    faults.push(format!("hero.imagePart.{}", r.reason));
                }
            }
            if let Some(gp) = &hero.graphic_part {
                check_part_role("hero.graphicPart", &gp.role, &mut seen_roles, &mut faults);
                visual_parts.insert(gp.role.clone(), (gp.kind.clone(), gp.input_part.is_some()));
                if let Some(dep) = &gp.input_part {
                    pending_input_parts.push((
                        "hero.graphicPart.inputPart".to_owned(),
                        gp.role.clone(),
                        dep.clone(),
                    ));
                }
                if rough && gp.rough == Some(false) {
                    faults.push(
                        "hero.graphicPart.rough: cannot be false on a rough order".to_owned(),
                    );
                }
                if !VALID_GRAPHIC_KINDS.contains(&gp.kind.as_str()) {
                    faults.push(format!("hero.graphicPart.kind: invalid kind {:?}", gp.kind));
                }
                if let Some(sh) = &gp.share
                    && let Err(r) = sh.to_cgs_money()
                {
                    faults.push(format!("hero.graphicPart.{}", r.reason));
                }
            }
            for (ci, cta) in hero.cta.iter().enumerate() {
                if !manifest::is_safe_cta_href(&cta.href) {
                    faults.push(format!(
                        "hero.cta[{ci}].href {:?}: unsafe or blank href",
                        cta.href
                    ));
                }
            }
        }

        let mut seen_sections = BTreeSet::new();
        for (idx, sec) in brief.sections.iter().enumerate() {
            if sec.id == "section" {
                faults.push(format!(
                    "sections[{idx}].id: \"section\" is reserved for the <main> landmark"
                ));
            } else if sec.id.trim().is_empty() || !is_plain_role(&sec.id) {
                faults.push(format!(
                    "sections[{idx}].id: {:?} must be a single lowercase slug segment",
                    sec.id
                ));
            } else if !seen_sections.insert(sec.id.clone()) {
                faults.push(format!("sections[{idx}].id: duplicate id {:?}", sec.id));
            }
            if sec.title.trim().is_empty() {
                faults.push(format!("sections[{idx}].title: must not be blank"));
            }
            if let Some(tp) = &sec.text_part {
                check_part_role(
                    &format!("sections[{idx}].textPart"),
                    &tp.role,
                    &mut seen_roles,
                    &mut faults,
                );
                if rough && tp.rough == Some(false) {
                    faults.push(format!(
                        "sections[{idx}].textPart.rough: cannot be false on a rough order"
                    ));
                }
                if !VALID_TEXT_KINDS.contains(&tp.kind.as_str()) {
                    faults.push(format!(
                        "sections[{idx}].textPart.kind: invalid kind {:?}",
                        tp.kind
                    ));
                }
                if let Some(sh) = &tp.share
                    && let Err(r) = sh.to_cgs_money()
                {
                    faults.push(format!("sections[{idx}].textPart.{}", r.reason));
                }
            }
            if let Some(sp) = &sec.short_part {
                check_part_role(
                    &format!("sections[{idx}].shortPart"),
                    &sp.role,
                    &mut seen_roles,
                    &mut faults,
                );
                if rough && sp.rough == Some(false) {
                    faults.push(format!(
                        "sections[{idx}].shortPart.rough: cannot be false on a rough order"
                    ));
                }
                if !VALID_TEXT_KINDS.contains(&sp.kind.as_str()) {
                    faults.push(format!(
                        "sections[{idx}].shortPart.kind: invalid kind {:?}",
                        sp.kind
                    ));
                }
                if let Some(sh) = &sp.share
                    && let Err(r) = sh.to_cgs_money()
                {
                    faults.push(format!("sections[{idx}].shortPart.{}", r.reason));
                }
            }
            for (fi, fig) in sec.figures.iter().enumerate() {
                if fig.id.trim().is_empty() || !is_plain_role(&fig.id) {
                    faults.push(format!(
                        "sections[{idx}].figures[{fi}].id: {:?} must be a single lowercase slug segment",
                        fig.id
                    ));
                }
                let mut fig_sources = 0u8;
                if fig.image_part.is_some() {
                    fig_sources += 1;
                }
                if fig.graphic_part.is_some() {
                    fig_sources += 1;
                }
                if fig.input_role.is_some() {
                    fig_sources += 1;
                }
                if fig_sources > 1 {
                    faults.push(format!(
                        "sections[{idx}].figures[{fi}]: specify at most one of imagePart, graphicPart, or inputRole"
                    ));
                }
                if let Some(ip) = &fig.image_part {
                    check_part_role(
                        &format!("sections[{idx}].figures[{fi}].imagePart"),
                        &ip.role,
                        &mut seen_roles,
                        &mut faults,
                    );
                    visual_parts.insert(ip.role.clone(), ("image.picture".to_owned(), false));
                    if rough && ip.rough == Some(false) {
                        faults.push(format!(
                            "sections[{idx}].figures[{fi}].imagePart.rough: cannot be false on a rough order"
                        ));
                    }
                    if let Some(sh) = &ip.share
                        && let Err(r) = sh.to_cgs_money()
                    {
                        faults.push(format!(
                            "sections[{idx}].figures[{fi}].imagePart.{}",
                            r.reason
                        ));
                    }
                }
                if let Some(gp) = &fig.graphic_part {
                    check_part_role(
                        &format!("sections[{idx}].figures[{fi}].graphicPart"),
                        &gp.role,
                        &mut seen_roles,
                        &mut faults,
                    );
                    visual_parts
                        .insert(gp.role.clone(), (gp.kind.clone(), gp.input_part.is_some()));
                    if let Some(dep) = &gp.input_part {
                        pending_input_parts.push((
                            format!("sections[{idx}].figures[{fi}].graphicPart.inputPart"),
                            gp.role.clone(),
                            dep.clone(),
                        ));
                    }
                    if rough && gp.rough == Some(false) {
                        faults.push(format!(
                            "sections[{idx}].figures[{fi}].graphicPart.rough: cannot be false on a rough order"
                        ));
                    }
                    if !VALID_GRAPHIC_KINDS.contains(&gp.kind.as_str()) {
                        faults.push(format!(
                            "sections[{idx}].figures[{fi}].graphicPart.kind: invalid kind {:?}",
                            gp.kind
                        ));
                    }
                    if let Some(sh) = &gp.share
                        && let Err(r) = sh.to_cgs_money()
                    {
                        faults.push(format!(
                            "sections[{idx}].figures[{fi}].graphicPart.{}",
                            r.reason
                        ));
                    }
                }
            }
            for (ci, cta) in sec.cta.iter().enumerate() {
                if !manifest::is_safe_cta_href(&cta.href) {
                    faults.push(format!(
                        "sections[{idx}].cta[{ci}].href {:?}: unsafe or blank href",
                        cta.href
                    ));
                }
            }
        }

        for (where_at, own_role, dep_role) in pending_input_parts {
            if dep_role.trim().is_empty() || !is_plain_role(&dep_role) {
                faults.push(format!(
                    "{where_at}: {dep_role:?} must be a single lowercase slug segment"
                ));
                continue;
            }
            if dep_role == own_role {
                faults.push(format!(
                    "{where_at}: part {own_role:?} cannot reference itself"
                ));
                continue;
            }
            match visual_parts.get(&dep_role) {
                None => faults.push(format!(
                    "{where_at}: references unknown part role {dep_role:?}"
                )),
                Some((_, true)) => faults.push(format!(
                    "{where_at}: chained dependency on {dep_role:?} is not supported; reference an independent graphic.* part"
                )),
                Some((kind, false)) if !VALID_GRAPHIC_KINDS.contains(&kind.as_str()) => {
                    faults.push(format!(
                        "{where_at}: cannot reference cross-store {kind} part {dep_role:?}; reference a graphic.* part in the same store"
                    ));
                }
                Some((_, false)) => {}
            }
        }

        if let Some(alt) = &brief.alt {
            for (lang, text) in alt {
                if !cgs::noun::is_language(lang) {
                    faults.push(format!("alt[{lang:?}]: invalid BCP 47 tag"));
                }
                if text.trim().is_empty() {
                    faults.push(format!("alt[{lang:?}]: must not be blank"));
                }
            }
        }

        if !faults.is_empty() {
            return Err(Refusal::invalid(faults.join("; ")));
        }
        Ok(brief)
    }

    pub fn effective_title(&self) -> String {
        self.title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.project.as_ref().map(|p| p.name.as_str()))
            .unwrap_or("Untitled")
            .trim()
            .to_owned()
    }

    pub fn effective_tagline(&self) -> String {
        self.tagline
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.project
                    .as_ref()
                    .and_then(|p| p.tagline.as_deref())
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| self.summary.as_deref().filter(|s| !s.trim().is_empty()))
            .unwrap_or("Generated web page")
            .trim()
            .to_owned()
    }
}

fn check_part_role(
    where_at: &str,
    role: &str,
    seen_roles: &mut BTreeSet<String>,
    faults: &mut Vec<String>,
) {
    if role.trim().is_empty() || !is_plain_role(role) {
        faults.push(format!(
            "{where_at}.role: {role:?} must be a single lowercase slug segment"
        ));
    } else if !seen_roles.insert(role.to_owned()) {
        faults.push(format!(
            "{where_at}.role: duplicate part role {role:?} in brief"
        ));
    }
}

pub fn catalogue_section_names() -> BTreeSet<String> {
    assets::catalogue_section_names()
}

pub fn schema_for(kind: &str) -> Result<Value> {
    if kind != KIND_WEB {
        return Err(Refusal::not_found(format!("unknown kind {kind:?}")));
    }
    let schema = schemars::schema_for!(WebPageBrief);
    serde_json::to_value(schema)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize schema: {e}")))
}

pub fn schema_files() -> [(&'static str, String); 1] {
    let val = schema_for(KIND_WEB).expect("valid web.page brief schema");
    let mut text = serde_json::to_string_pretty(&val).expect("pretty schema json");
    text.push('\n');
    [("web.page.brief.json", text)]
}
