//! Resolved `cds` descriptions across all 9 categories of `web.page`:
//! `brand`, `look`, `web`, `ui`, `motion`, `journey`, `image`, `graphic`, `tone`.
//!
//! What counts when nothing is said comes from the door too (`cdsw/usual.toml` first), read by the
//! code that reads a described entry; person's verbatim `words` always win over derived fields.

use std::collections::{BTreeMap, BTreeSet};

use cgs::descriptions::{EntryView, MadeNotFollowed};
use cgs::door::Usual;
use cgs::noun::PersonNote;
use cgs_colour::Rgba;
use cgswpages::vary;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tone::{self, ToneGuidance};
use crate::usual;

pub const NEUTRAL_DESCRIPTION: &str = "cgsw-neutral-light";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandStyle {
    pub display_name: Option<String>,
    pub slogan: Option<String>,
    pub short_name: Option<String>,
    pub min_size_px: Option<u32>,
    /// Free space around the logo, in logo heights.
    pub clear_space: Option<f64>,
    pub accent: Option<String>,
    pub ground: Option<String>,
    pub ink: Option<String>,
    pub polarity: Option<String>,
    pub palette: Vec<String>,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookStyle {
    pub polarity: String,
    pub ground: String,
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    pub accent: String,
    pub accent_ink: String,
    pub border: String,
    pub dark_ground: String,
    pub dark_surface: String,
    pub dark_surface_alt: String,
    pub dark_ink: String,
    pub dark_ink_muted: String,
    pub dark_accent: String,
    pub dark_accent_ink: String,
    pub dark_border: String,
    pub palette: Vec<String>,
    pub info: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub contrast_min: f64,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub type_base_px: f64,
    pub type_ratio: f64,
    pub type_steps_px: Option<Vec<f64>>,
    pub weight_display: f64,
    pub weight_body: f64,
    pub line_height: f64,
    pub line_height_display: f64,
    pub tracking_display_em: f64,
    pub radius_px: f64,
    pub border_width_px: f64,
    pub border_style: String,
    pub pattern: String,
    pub elevation: String,
    pub shadow: Option<String>,
    pub space_base_px: f64,
    pub space_steps: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebStyle {
    pub page_role: String,
    pub content_width_px: u32,
    pub measure: [u32; 2],
    pub band_polarity: String,
    pub hero_layout: String,
    pub hero_promise: String,
    pub hero_anchor: String,
    pub fold_peek: String,
    pub section_flow: String,
    pub section_rhythm: String,
    pub section_budget: Option<[u32; 2]>,
    pub small_screen: Vec<String>,
    pub header_behaviour: String,
    pub header_slots: Vec<String>,
    pub sidebars: Vec<String>,
    pub footer_layout: String,
    pub footer_slots: Vec<String>,
    pub cta_placement: Vec<String>,
    pub cta_cap: Option<u32>,
    pub proof_kinds: Vec<String>,
    pub visual_share: String,
    pub visual_placement: Vec<String>,
    pub code_role: String,
    pub weight_budget_kb: Option<u32>,
    pub script_budget: String,
    pub font_loading: String,
    /// The design itself says `font-loading = "system-only"`: the page declares no face. That it
    /// is also the usual value bars nothing, or a look that names a family would never be seen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub faces_barred: bool,
    pub share_card: String,
    pub machine_views: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiStyle {
    pub navigation: String,
    pub grouping: String,
    pub density: String,
    pub signifiers: String,
    pub appearance: String,
    pub narrow_layout: String,
    pub focus_indicator: String,
    pub target_size_px: u32,
    pub reduced_motion: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionStyle {
    pub move_duration_ms: [u32; 2],
    pub easing: String,
    pub reveal: Vec<String>,
    pub stagger_ms: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JourneyStyle {
    pub actor: Option<String>,
    pub trigger: Option<String>,
    pub goal: Option<String>,
    pub progress_cue: Option<String>,
    pub prerequisites: Vec<String>,
    pub steps: Vec<JourneyStepCue>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JourneyStepCue {
    pub id: String,
    pub stage: Option<String>,
    pub user_action: Option<String>,
    pub system_response: Option<String>,
    pub choices: Vec<String>,
    pub exits: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageStyle {
    pub aspect: Option<String>,
    pub negative_space: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicStyle {
    pub polarity: Option<String>,
    pub mark_contrast_min: f64,
    pub stroke_width_px: f64,
    pub radius_px: Option<f64>,
    pub dash_style: String,
    pub element_gap_px: f64,
    pub number_format: String,
    pub canvas_ground: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedWebStyle {
    pub description_name: String,
    pub brand: BrandStyle,
    pub look: LookStyle,
    pub web: WebStyle,
    pub ui: UiStyle,
    pub motion: MotionStyle,
    pub journey: JourneyStyle,
    pub image: ImageStyle,
    pub graphic: GraphicStyle,
    pub tone: ToneGuidance,
    pub content_width_px: u32,
    pub contrast_min: f64,
    pub polarity: String,
    pub ground: String,
    pub ink: String,
    pub accent: String,
    pub person_words: Vec<String>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    pub not_followed: Vec<MadeNotFollowed>,
}

fn find_ref_entry<'a>(
    entries: &'a BTreeMap<String, EntryView>,
    target_cat: &str,
) -> Option<&'a EntryView> {
    for view in entries.values() {
        for (k, child) in &view.references {
            if k == target_cat
                || k.starts_with(&format!("{target_cat}/"))
                || child.category == target_cat
            {
                return Some(child);
            }
        }
        if let Some(found) = find_ref_entry(&view.references, target_cat) {
            return Some(found);
        }
    }
    None
}

fn entry_for<'a>(entries: &'a BTreeMap<String, EntryView>, cat: &str) -> Option<&'a EntryView> {
    entries.get(cat).or_else(|| find_ref_entry(entries, cat))
}

fn str_field(entry: &EntryView, id: &str) -> Option<String> {
    entry
        .value(id)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn str_list_field(entry: &EntryView, id: &str) -> Option<Vec<String>> {
    let arr = entry.value(id)?.as_array()?;
    let items: Vec<String> = arr
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    Some(items)
}

fn f64_field(entry: &EntryView, id: &str) -> Option<f64> {
    entry.value(id).and_then(Value::as_f64)
}

fn f64_list_field(entry: &EntryView, id: &str) -> Option<Vec<f64>> {
    let arr = entry.value(id)?.as_array()?;
    let items: Option<Vec<f64>> = arr.iter().map(Value::as_f64).collect();
    items
}

fn range_u32_field(entry: &EntryView, id: &str) -> Option<[u32; 2]> {
    let arr = entry.value(id)?.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let lo = arr[0].as_u64().and_then(|n| u32::try_from(n).ok())?;
    let hi = arr[1].as_u64().and_then(|n| u32::try_from(n).ok())?;
    (lo <= hi).then_some([lo, hi])
}

fn u32_field(entry: &EntryView, id: &str) -> Option<u32> {
    entry
        .value(id)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn valid_hex(s: &str) -> Option<String> {
    Rgba::parse(s).ok().map(|c| c.hex())
}

fn record_used(used: &mut BTreeMap<String, Vec<String>>, cat: &str, field: &str) {
    let list = used.entry(cat.to_owned()).or_default();
    if !list.iter().any(|x| x == field) {
        list.push(field.to_owned());
    }
}

fn push_nf(
    nf: &mut Vec<MadeNotFollowed>,
    cat: &str,
    field: &str,
    entry: &EntryView,
    reason: impl Into<String>,
) {
    if let Some(val) = entry.value(field) {
        nf.push(MadeNotFollowed {
            category: cat.to_owned(),
            field: field.to_owned(),
            value: val.clone(),
            reason: reason.into(),
        });
    }
}

/// Where every page starts: what `cds` calls usual, first from this generator's copy and then from
/// the door's answer.
#[derive(Default)]
struct Start {
    polarity: String,
    /// On light, with the colours of a dark ground in its `dark_*`.
    look: LookStyle,
    web: WebStyle,
    ui: UiStyle,
    motion: MotionStyle,
    graphic: GraphicStyle,
}

impl Start {
    fn from_usual(door: &Usual) -> Self {
        let mut start = Self::default();
        let mut dark = LookStyle::default();
        // Nobody asked for any of it, so nothing of it is followed.
        let (mut used, mut not_followed) = (BTreeMap::new(), Vec::new());
        for usual in [usual::copy(), door] {
            let (u, n) = (&mut used, &mut not_followed);
            let look = usual.entry("look");
            if let Some(polarity) = str_field(&look, "polarity") {
                start.polarity = polarity;
            }
            read_look(&look, false, &mut start.look, u, n);
            read_look(&usual.entry_on_dark("look"), false, &mut dark, u, n);
            read_web(&usual.entry("web"), false, &mut start.web, u, n);
            read_ui(&usual.entry("ui"), false, true, &mut start.ui, u, n);
            read_motion(&usual.entry("motion"), false, &mut start.motion, u, n);
            read_graphic(&usual.entry("graphic"), &mut start.graphic, u, n);
        }
        // A page writes these into its style sheet only when somebody asked for them.
        start.look.space_steps = None;
        start.look.type_steps_px = None;
        start.look.dark_ground = dark.ground;
        start.look.dark_surface = dark.surface;
        start.look.dark_surface_alt = dark.surface_alt;
        start.look.dark_ink = dark.ink;
        start.look.dark_ink_muted = dark.ink_muted;
        start.look.dark_accent = dark.accent;
        start.look.dark_accent_ink = dark.accent_ink;
        start.look.dark_border = dark.border;
        start
    }
}

fn read_look(
    l: &EntryView,
    from_top: bool,
    look: &mut LookStyle,
    used: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    let rec = |u: &mut BTreeMap<String, Vec<String>>, f: &str| {
        if from_top {
            record_used(u, "look", f);
        }
    };
    if l.value("brand").is_some() {
        rec(used, "brand");
    }
    for (fid, slot) in [
        ("ground", &mut look.ground),
        ("surface", &mut look.surface),
        ("surface-alt", &mut look.surface_alt),
        ("ink", &mut look.ink),
        ("ink-muted", &mut look.ink_muted),
        ("accent", &mut look.accent),
        ("accent-ink", &mut look.accent_ink),
        ("border", &mut look.border),
        ("info", &mut look.info),
        ("success", &mut look.success),
        ("warning", &mut look.warning),
        ("danger", &mut look.danger),
    ] {
        if let Some(raw) = str_field(l, fid) {
            if let Some(hx) = valid_hex(&raw) {
                *slot = hx;
                rec(used, fid);
            } else if from_top {
                push_nf(not_followed, "look", fid, l, "expected hex colour");
            }
        }
    }
    if str_field(l, "accent").is_some()
        && str_field(l, "accent-ink").is_none()
        && let Ok(acc_rgb) = Rgba::parse(&look.accent)
    {
        let bg_arr = [
            f64::from(acc_rgb.r) / 255.0,
            f64::from(acc_rgb.g) / 255.0,
            f64::from(acc_rgb.b) / 255.0,
        ];
        look.accent_ink = vary::hex(vary::readable_on(bg_arr));
    }
    if let Some(p) = str_list_field(l, "palette") {
        look.palette = p.iter().filter_map(|s| valid_hex(s)).collect();
        rec(used, "palette");
    }
    if let Some(cm) = f64_field(l, "contrast-min") {
        if (1.0..=21.0).contains(&cm) {
            look.contrast_min = cm;
            rec(used, "contrast-min");
        } else if from_top {
            push_nf(not_followed, "look", "contrast-min", l, "expected 1..=21");
        }
    }
    for (fid, dst) in [
        ("display-face", &mut look.display_face),
        ("body-face", &mut look.body_face),
        ("mono-face", &mut look.mono_face),
    ] {
        if let Some(v) = str_list_field(l, fid) {
            if v.iter().all(|s| is_safe_css_value(s)) {
                *dst = v;
                rec(used, fid);
            } else if from_top {
                push_nf(not_followed, "look", fid, l, "unsafe CSS font stack token");
            }
        }
    }
    if let Some(v) = f64_field(l, "type-base").filter(|&v| v > 0.0) {
        look.type_base_px = v;
        rec(used, "type-base");
    }
    if let Some(v) = f64_field(l, "type-ratio").filter(|&v| v >= 1.0) {
        look.type_ratio = v;
        rec(used, "type-ratio");
    }
    if let Some(v) = f64_list_field(l, "type-steps").filter(|v| !v.is_empty()) {
        look.type_steps_px = Some(v);
        rec(used, "type-steps");
    }
    if let Some(v) = f64_field(l, "weight-display").filter(|&v| (1.0..=1000.0).contains(&v)) {
        look.weight_display = v;
        rec(used, "weight-display");
    }
    if let Some(v) = f64_field(l, "weight-body").filter(|&v| (1.0..=1000.0).contains(&v)) {
        look.weight_body = v;
        rec(used, "weight-body");
    }
    if let Some(v) = f64_field(l, "line-height").filter(|&v| v > 0.0) {
        look.line_height = v;
        rec(used, "line-height");
    }
    if let Some(v) = f64_field(l, "line-height-display").filter(|&v| v > 0.0) {
        look.line_height_display = v;
        rec(used, "line-height-display");
    }
    if let Some(v) = f64_field(l, "tracking-display") {
        look.tracking_display_em = v;
        rec(used, "tracking-display");
    }
    if let Some(v) = f64_field(l, "radius").filter(|&v| v >= 0.0) {
        look.radius_px = v;
        rec(used, "radius");
    }
    if let Some(v) = f64_field(l, "border-width").filter(|&v| v >= 0.0) {
        look.border_width_px = v;
        rec(used, "border-width");
    }
    if let Some(v) = str_field(l, "border-style") {
        if matches!(
            v.as_str(),
            "solid" | "dashed" | "dotted" | "double" | "none"
        ) {
            look.border_style = v;
            rec(used, "border-style");
        } else if from_top {
            push_nf(
                not_followed,
                "look",
                "border-style",
                l,
                "expected solid, dashed, dotted, double, or none",
            );
        }
    }
    if let Some(v) = str_field(l, "pattern") {
        if matches!(v.as_str(), "none" | "dots" | "grid" | "lines") {
            look.pattern = v;
            rec(used, "pattern");
        } else if from_top {
            push_nf(
                not_followed,
                "look",
                "pattern",
                l,
                "expected none, dots, grid, or lines",
            );
        }
    }
    if let Some(v) = str_field(l, "elevation") {
        look.elevation = v;
        rec(used, "elevation");
    }
    if let Some(v) = str_field(l, "shadow") {
        if is_safe_css_value(&v) {
            look.shadow = Some(v);
            rec(used, "shadow");
        } else if from_top {
            push_nf(not_followed, "look", "shadow", l, "unsafe CSS value");
        }
    }
    if let Some(v) = f64_field(l, "space-base").filter(|&v| v > 0.0) {
        look.space_base_px = v;
        rec(used, "space-base");
    }
    if let Some(v) = f64_list_field(l, "space-steps").filter(|v| !v.is_empty()) {
        look.space_steps = Some(v);
        rec(used, "space-steps");
    }
}

fn read_web(
    w: &EntryView,
    from_top: bool,
    web: &mut WebStyle,
    used: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    let rec = |u: &mut BTreeMap<String, Vec<String>>, f: &str| {
        if from_top {
            record_used(u, "web", f);
        }
    };
    for ref_id in ["look", "ui"] {
        if w.value(ref_id).is_some() {
            rec(used, ref_id);
        }
    }
    if let Some(v) = str_field(w, "page-role") {
        web.page_role = v;
        rec(used, "page-role");
    }
    if let Some(cw) = u32_field(w, "content-width") {
        if cw >= 320 {
            web.content_width_px = cw;
            rec(used, "content-width");
        } else if from_top {
            push_nf(not_followed, "web", "content-width", w, "must be >= 320 px");
        }
    }
    if let Some(m) = range_u32_field(w, "measure") {
        web.measure = m;
        rec(used, "measure");
    }
    if let Some(v) = str_field(w, "band-polarity") {
        web.band_polarity = v;
        rec(used, "band-polarity");
    }
    if let Some(v) = str_field(w, "hero-layout") {
        web.hero_layout = v;
        rec(used, "hero-layout");
    }
    if let Some(v) = str_field(w, "fold-peek") {
        web.fold_peek = v;
        rec(used, "fold-peek");
    }
    if let Some(v) = str_field(w, "section-flow") {
        web.section_flow = v;
        rec(used, "section-flow");
    }
    if let Some(v) = str_field(w, "section-rhythm") {
        web.section_rhythm = v;
        rec(used, "section-rhythm");
    }
    if let Some(b) = range_u32_field(w, "section-budget") {
        web.section_budget = Some(b);
        rec(used, "section-budget");
    }
    if let Some(v) = str_list_field(w, "small-screen") {
        web.small_screen = v;
        rec(used, "small-screen");
    }
    if let Some(v) = str_field(w, "script-budget") {
        if v == "hydrated-app" {
            if from_top {
                push_nf(
                    not_followed,
                    "web",
                    "script-budget",
                    w,
                    "cgsw builds standalone static HTML without client app bundles",
                );
            }
        } else {
            web.script_budget = v;
            rec(used, "script-budget");
        }
    }
    if let Some(v) = str_field(w, "header-behaviour") {
        if v == "hide-on-scroll" {
            if from_top {
                push_nf(
                    not_followed,
                    "web",
                    "header-behaviour",
                    w,
                    "hide-on-scroll requires scroll JS; falling back to static/sticky",
                );
            }
        } else {
            web.header_behaviour = v;
            rec(used, "header-behaviour");
        }
    }
    if let Some(v) = str_list_field(w, "sidebars") {
        web.sidebars = v;
        rec(used, "sidebars");
    }
    if let Some(v) = str_field(w, "footer-layout") {
        web.footer_layout = v;
        rec(used, "footer-layout");
    }
    if let Some(v) = str_list_field(w, "cta-placement") {
        web.cta_placement = v;
        rec(used, "cta-placement");
    }
    if let Some(cap) = u32_field(w, "cta-cap") {
        web.cta_cap = Some(cap);
        rec(used, "cta-cap");
    }
    if let Some(v) = str_list_field(w, "visual-placement") {
        web.visual_placement = v;
        rec(used, "visual-placement");
    }
    if let Some(v) = str_field(w, "code-role") {
        web.code_role = v;
        rec(used, "code-role");
    }
    if let Some(kb) = u32_field(w, "weight-budget") {
        web.weight_budget_kb = Some(kb);
        rec(used, "weight-budget");
    }
    if let Some(v) = str_field(w, "font-loading") {
        if v == "external-cdn" {
            if from_top {
                push_nf(
                    not_followed,
                    "web",
                    "font-loading",
                    w,
                    "standalone page is offline and never fetches external CDN fonts",
                );
            }
        } else {
            web.font_loading = v;
            rec(used, "font-loading");
        }
    }
    if let Some(v) = str_field(w, "share-card") {
        web.share_card = v;
        rec(used, "share-card");
    }
    if let Some(v) = str_list_field(w, "machine-views") {
        web.machine_views = v;
        rec(used, "machine-views");
    }
}

fn read_ui(
    u: &EntryView,
    from_top: bool,
    zero_js: bool,
    ui: &mut UiStyle,
    used: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    let rec = |u_map: &mut BTreeMap<String, Vec<String>>, f: &str| {
        if from_top {
            record_used(u_map, "ui", f);
        }
    };
    for ref_id in ["look", "motion"] {
        if u.value(ref_id).is_some() {
            rec(used, ref_id);
        }
    }
    if let Some(v) = str_field(u, "navigation") {
        if matches!(v.as_str(), "split-panes" | "command-first") {
            if from_top {
                push_nf(
                    not_followed,
                    "ui",
                    "navigation",
                    u,
                    "static web.page uses top-bar, sidebar, breadcrumbs, or none",
                );
            }
        } else {
            ui.navigation = v;
            rec(used, "navigation");
        }
    }
    if let Some(v) = str_field(u, "grouping") {
        ui.grouping = v;
        rec(used, "grouping");
    }
    if let Some(v) = str_field(u, "density") {
        ui.density = v;
        rec(used, "density");
    }
    if let Some(v) = str_field(u, "signifiers") {
        ui.signifiers = v;
        rec(used, "signifiers");
    }
    if let Some(v) = str_field(u, "appearance") {
        if v == "user-toggle" && zero_js {
            if from_top {
                push_nf(
                    not_followed,
                    "ui",
                    "appearance",
                    u,
                    "user-toggle skipped under web.script-budget = zero-js",
                );
            }
        } else {
            ui.appearance = v;
            rec(used, "appearance");
        }
    }
    if let Some(v) = str_field(u, "narrow-layout") {
        ui.narrow_layout = v;
        rec(used, "narrow-layout");
    }
    if let Some(v) = str_field(u, "focus-indicator") {
        ui.focus_indicator = v;
        rec(used, "focus-indicator");
    }
    if let Some(v) = u32_field(u, "target-size") {
        ui.target_size_px = v;
        rec(used, "target-size");
    }
    if let Some(v) = str_field(u, "reduced-motion") {
        ui.reduced_motion = v;
        rec(used, "reduced-motion");
    }
}

fn read_motion(
    m: &EntryView,
    from_top: bool,
    motion: &mut MotionStyle,
    used: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    let rec = |u_map: &mut BTreeMap<String, Vec<String>>, f: &str| {
        if from_top {
            record_used(u_map, "motion", f);
        }
    };
    if let Some(r) = range_u32_field(m, "move-duration") {
        motion.move_duration_ms = r;
        rec(used, "move-duration");
    }
    if let Some(v) = str_field(m, "easing") {
        if is_safe_css_value(&v) {
            motion.easing = v;
            rec(used, "easing");
        } else if from_top {
            push_nf(not_followed, "motion", "easing", m, "unsafe CSS value");
        }
    }
    if let Some(v) = str_list_field(m, "reveal") {
        motion.reveal = v;
        rec(used, "reveal");
    }
    if let Some(v) = u32_field(m, "stagger") {
        motion.stagger_ms = v;
        rec(used, "stagger");
    }
}

fn read_graphic(
    g: &EntryView,
    graphic: &mut GraphicStyle,
    used: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    if g.value("look").is_some() {
        record_used(used, "graphic", "look");
    }
    if let Some(v) = str_field(g, "polarity") {
        graphic.polarity = Some(v);
        record_used(used, "graphic", "polarity");
    }
    if let Some(v) = f64_field(g, "mark-contrast-min").filter(|&v| (1.0..=21.0).contains(&v)) {
        graphic.mark_contrast_min = v;
        record_used(used, "graphic", "mark-contrast-min");
    }
    if let Some(v) = f64_field(g, "stroke-width").filter(|&v| v >= 0.0) {
        graphic.stroke_width_px = v;
        record_used(used, "graphic", "stroke-width");
    }
    if let Some(v) = f64_field(g, "radius").filter(|&v| v >= 0.0) {
        graphic.radius_px = Some(v);
        record_used(used, "graphic", "radius");
    }
    if let Some(v) = str_field(g, "dash-style") {
        if matches!(v.as_str(), "solid" | "dashed" | "dotted") {
            graphic.dash_style = v;
            record_used(used, "graphic", "dash-style");
        } else {
            push_nf(
                not_followed,
                "graphic",
                "dash-style",
                g,
                "expected solid, dashed, or dotted",
            );
        }
    }
    if let Some(v) = f64_field(g, "element-gap").filter(|&v| v >= 0.0) {
        graphic.element_gap_px = v;
        record_used(used, "graphic", "element-gap");
    } else if g.value("element-gap").is_some() {
        push_nf(
            not_followed,
            "graphic",
            "element-gap",
            g,
            "expected non-negative number",
        );
    }
    if let Some(v) = str_field(g, "number-format") {
        graphic.number_format = v;
        record_used(used, "graphic", "number-format");
    }
    if let Some(v) = str_field(g, "canvas-ground") {
        graphic.canvas_ground = v;
        record_used(used, "graphic", "canvas-ground");
    }
}

impl ResolvedWebStyle {
    /// The style from this generator's own copy of the usual values.
    pub fn resolve(entries: &BTreeMap<String, EntryView>, person_words: &[PersonNote]) -> Self {
        Self::resolve_with_usual(entries, person_words, usual::copy())
    }

    /// The same, from what the door says counts when nobody says anything.
    pub fn resolve_with_usual(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        usual: &Usual,
    ) -> Self {
        let start = Start::from_usual(usual);
        let mut used = BTreeMap::new();
        let mut not_followed = Vec::new();

        // 1. Brand
        let mut brand = BrandStyle::default();
        if let Some(b) = entry_for(entries, "brand") {
            let from_top = entries.contains_key("brand");
            let rec = |u: &mut BTreeMap<String, Vec<String>>, f: &str| {
                if from_top {
                    record_used(u, "brand", f);
                }
            };
            if let Some(v) = str_field(b, "display-name") {
                brand.display_name = Some(v);
                rec(&mut used, "display-name");
            }
            if let Some(v) = str_field(b, "slogan") {
                brand.slogan = Some(v);
                rec(&mut used, "slogan");
            }
            if let Some(v) = str_field(b, "short-name") {
                brand.short_name = Some(v);
                rec(&mut used, "short-name");
            }
            if let Some(v) = u32_field(b, "min-size-px") {
                brand.min_size_px = Some(v.max(12));
                rec(&mut used, "min-size-px");
            } else if b.value("min-size-px").is_some() && from_top {
                push_nf(
                    &mut not_followed,
                    "brand",
                    "min-size-px",
                    b,
                    "expected positive integer px",
                );
            }
            if let Some(v) = f64_field(b, "clear-space").filter(|v| (0.0..=4.0).contains(v)) {
                brand.clear_space = Some(v);
                rec(&mut used, "clear-space");
            }
            if let Some(v) = str_field(b, "accent").and_then(|s| valid_hex(&s)) {
                brand.accent = Some(v);
                rec(&mut used, "accent");
            } else if b.value("accent").is_some() && from_top {
                push_nf(
                    &mut not_followed,
                    "brand",
                    "accent",
                    b,
                    "expected hex colour",
                );
            }
            if let Some(v) = str_field(b, "ground").and_then(|s| valid_hex(&s)) {
                brand.ground = Some(v);
                rec(&mut used, "ground");
            }
            if let Some(v) = str_field(b, "ink").and_then(|s| valid_hex(&s)) {
                brand.ink = Some(v);
                rec(&mut used, "ink");
            }
            if let Some(v) = str_field(b, "polarity") {
                if matches!(v.as_str(), "light" | "dark" | "substrate") {
                    brand.polarity = Some(v);
                    rec(&mut used, "polarity");
                } else if from_top {
                    push_nf(
                        &mut not_followed,
                        "brand",
                        "polarity",
                        b,
                        "expected light, dark, or substrate",
                    );
                }
            }
            if let Some(v) = str_list_field(b, "palette") {
                brand.palette = v.iter().filter_map(|s| valid_hex(s)).collect();
                rec(&mut used, "palette");
            }
            for (fid, dst) in [
                ("display-face", &mut brand.display_face),
                ("body-face", &mut brand.body_face),
                ("mono-face", &mut brand.mono_face),
            ] {
                if let Some(v) = str_list_field(b, fid) {
                    if v.iter().all(|s| is_safe_css_value(s)) {
                        *dst = v;
                        rec(&mut used, fid);
                    } else if from_top {
                        push_nf(
                            &mut not_followed,
                            "brand",
                            fid,
                            b,
                            "unsafe CSS font stack token",
                        );
                    }
                }
            }
        }

        // 2. Look
        let mut polarity = brand
            .polarity
            .as_deref()
            .filter(|&p| p == "light" || p == "dark")
            .unwrap_or(&start.polarity)
            .to_owned();
        let mut look = start.look.clone();
        look.polarity.clone_from(&polarity);
        look.palette.clone_from(&brand.palette);
        for (said, face) in [
            (&brand.display_face, &mut look.display_face),
            (&brand.body_face, &mut look.body_face),
            (&brand.mono_face, &mut look.mono_face),
        ] {
            if !said.is_empty() {
                face.clone_from(said);
            }
        }
        if polarity == "dark" {
            look.ground = look.dark_ground.clone();
            look.surface = look.dark_surface.clone();
            look.surface_alt = look.dark_surface_alt.clone();
            look.ink = look.dark_ink.clone();
            look.ink_muted = look.dark_ink_muted.clone();
            look.border = look.dark_border.clone();
            look.accent = look.dark_accent.clone();
            look.accent_ink = look.dark_accent_ink.clone();
        }
        if let Some(bg) = &brand.ground {
            look.ground = bg.clone();
        }
        if let Some(ink) = &brand.ink {
            look.ink = ink.clone();
        }
        if let Some(acc) = &brand.accent {
            look.accent = acc.clone();
            look.dark_accent = acc.clone();
            look.accent_ink = readable_accent_ink(acc);
            look.dark_accent_ink = look.accent_ink.clone();
        }

        let mut explicit_look_accent_ink = false;
        let mut explicit_look_accent = false;

        if let Some(l) = entry_for(entries, "look") {
            let from_top = entries.contains_key("look");
            let rec = |u: &mut BTreeMap<String, Vec<String>>, f: &str| {
                if from_top {
                    record_used(u, "look", f);
                }
            };
            if let Some(p) = str_field(l, "polarity") {
                if matches!(p.as_str(), "light" | "dark") {
                    let changed = polarity != p;
                    polarity = p.clone();
                    look.polarity = p;
                    rec(&mut used, "polarity");
                    if changed {
                        if polarity == "dark" {
                            if brand.ground.is_none() {
                                look.ground = look.dark_ground.clone();
                            }
                            if brand.ink.is_none() {
                                look.ink = look.dark_ink.clone();
                            }
                            look.surface = look.dark_surface.clone();
                            look.surface_alt = look.dark_surface_alt.clone();
                            look.ink_muted = look.dark_ink_muted.clone();
                            look.border = look.dark_border.clone();
                            if brand.accent.is_none() {
                                look.accent = look.dark_accent.clone();
                                look.accent_ink = look.dark_accent_ink.clone();
                            }
                        } else {
                            if brand.ground.is_none() {
                                look.ground = start.look.ground.clone();
                            }
                            if brand.ink.is_none() {
                                look.ink = start.look.ink.clone();
                            }
                            look.surface = start.look.surface.clone();
                            look.surface_alt = start.look.surface_alt.clone();
                            look.ink_muted = start.look.ink_muted.clone();
                            look.border = start.look.border.clone();
                            if brand.accent.is_none() {
                                look.accent = start.look.accent.clone();
                                look.accent_ink = readable_accent_ink(&look.accent);
                            }
                        }
                    }
                } else if from_top {
                    push_nf(
                        &mut not_followed,
                        "look",
                        "polarity",
                        l,
                        "expected light or dark",
                    );
                }
            }
            explicit_look_accent = str_field(l, "accent").is_some();
            explicit_look_accent_ink = str_field(l, "accent-ink").is_some();
            read_look(
                l,
                entries.contains_key("look"),
                &mut look,
                &mut used,
                &mut not_followed,
            );
        }

        // 3. Web
        let mut web = start.web.clone();
        if let Some(w) = entry_for(entries, "web") {
            read_web(
                w,
                entries.contains_key("web"),
                &mut web,
                &mut used,
                &mut not_followed,
            );
            web.faces_barred = str_field(w, "font-loading").as_deref() == Some("system-only");
        }

        // 4. UI
        let mut ui = start.ui.clone();
        if let Some(u) = entry_for(entries, "ui") {
            read_ui(
                u,
                entries.contains_key("ui"),
                web.script_budget == "zero-js",
                &mut ui,
                &mut used,
                &mut not_followed,
            );
        }

        // 5. Motion
        let mut motion = start.motion.clone();
        if let Some(m) = entry_for(entries, "motion") {
            read_motion(
                m,
                entries.contains_key("motion"),
                &mut motion,
                &mut used,
                &mut not_followed,
            );
        }

        // 6. Journey
        let mut journey = JourneyStyle::default();
        if let Some(j) = entries.get("journey") {
            if let Some(v) = str_field(j, "actor") {
                journey.actor = Some(v);
                record_used(&mut used, "journey", "actor");
            }
            if let Some(v) = str_field(j, "trigger") {
                journey.trigger = Some(v);
                record_used(&mut used, "journey", "trigger");
            }
            if let Some(v) = str_field(j, "goal") {
                journey.goal = Some(v);
                record_used(&mut used, "journey", "goal");
            }
            if let Some(v) = str_field(j, "progress-cue") {
                journey.progress_cue = Some(v);
                record_used(&mut used, "journey", "progress-cue");
            }
            if let Some(v) = str_list_field(j, "prerequisites") {
                journey.prerequisites = v;
                record_used(&mut used, "journey", "prerequisites");
            }
            for p in &j.parts {
                let mut cue = JourneyStepCue {
                    id: p.id.clone(),
                    ..JourneyStepCue::default()
                };
                for f in &p.fields {
                    let Some(val) = &f.value else { continue };
                    match f.id.as_str() {
                        "stage" => {
                            if let Some(s) = val.as_str() {
                                cue.stage = Some(s.to_owned());
                                record_used(&mut used, "journey", "stage");
                            }
                        }
                        "user-action" => {
                            if let Some(s) = val.as_str() {
                                cue.user_action = Some(s.to_owned());
                                record_used(&mut used, "journey", "user-action");
                            }
                        }
                        "system-response" => {
                            if let Some(s) = val.as_str() {
                                cue.system_response = Some(s.to_owned());
                                record_used(&mut used, "journey", "system-response");
                            }
                        }
                        "choices" => {
                            if let Some(arr) = val.as_array() {
                                cue.choices = arr
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect();
                                record_used(&mut used, "journey", "choices");
                            }
                        }
                        "exits" => {
                            if let Some(arr) = val.as_array() {
                                cue.exits = arr
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect();
                                record_used(&mut used, "journey", "exits");
                            }
                        }
                        _ => {}
                    }
                }
                journey.steps.push(cue);
            }
        }

        // 7. Image
        let mut image = ImageStyle::default();
        if let Some(im) = entries.get("image") {
            if im.value("look").is_some() {
                record_used(&mut used, "image", "look");
            }
            if let Some(v) = str_field(im, "aspect") {
                image.aspect = Some(v);
                record_used(&mut used, "image", "aspect");
            }
            if let Some(v) = str_field(im, "negative-space") {
                image.negative_space = Some(v);
                record_used(&mut used, "image", "negative-space");
            }
        }

        // 8. Graphic
        let mut graphic = start.graphic.clone();
        if let Some(g) = entries.get("graphic") {
            read_graphic(g, &mut graphic, &mut used, &mut not_followed);
        }

        // Fields that `uses.toml` promises and nothing above took. A field it does not promise is
        // listed by the root itself, which refuses to hear of it a second time from here.
        let promised = cgs::descriptions::Uses::from_toml(crate::generator::USES_TOML)
            .expect("uses.toml is part of the program");
        for cat in [
            "brand", "look", "web", "ui", "motion", "journey", "image", "graphic",
        ] {
            if let Some(ev) = entries.get(cat) {
                for f in &ev.fields {
                    if !promised
                        .category
                        .get(cat)
                        .is_some_and(|fields| fields.contains_key(&f.id))
                    {
                        continue;
                    }
                    let is_used = used.get(cat).is_some_and(|u| u.contains(&f.id));
                    let is_nf = not_followed
                        .iter()
                        .any(|nf| nf.category == cat && nf.field == f.id);
                    if !is_used && !is_nf {
                        push_nf(
                            &mut not_followed,
                            cat,
                            &f.id,
                            ev,
                            "field is not followed by cgsw",
                        );
                    }
                }
            }
        }

        // 9. Tone
        // The shared reader takes every field of a tone. A page's words come with the order, so this kitchen follows only what
        // `uses.toml` promises (it checks, swaps and sets the case); of the rest, a character for one, the root tells the caller.
        let mut tone_guidance = tone::resolve_tone(entries);
        let promises = |field: &str| {
            promised
                .category
                .get("tone")
                .is_some_and(|fields| fields.contains_key(field))
        };
        tone_guidance.used_fields.retain(|field| promises(field));
        tone_guidance
            .not_followed
            .retain(|item| promises(&item.field));
        if !tone_guidance.used_fields.is_empty() {
            used.insert("tone".to_owned(), tone_guidance.used_fields.clone());
        }
        not_followed.extend(tone_guidance.not_followed.clone());

        // 10. Person's verbatim words override derived fields.
        let mut person_list = Vec::new();
        for note in person_words {
            let trimmed = note.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            person_list.push(trimmed.to_owned());
            let lower = trimmed.to_ascii_lowercase();
            match detect_polarity_override(&lower) {
                Some("dark") => {
                    polarity = "dark".to_owned();
                    look.polarity = "dark".to_owned();
                    look.ground = look.dark_ground.clone();
                    look.surface = look.dark_surface.clone();
                    look.surface_alt = look.dark_surface_alt.clone();
                    look.ink = look.dark_ink.clone();
                    look.ink_muted = look.dark_ink_muted.clone();
                    look.border = look.dark_border.clone();
                    if (!explicit_look_accent && brand.accent.is_none())
                        || !hex_contrast_ok(&look.accent, &look.ground, look.contrast_min.min(4.5))
                    {
                        look.accent = look.dark_accent.clone();
                    }
                    if !explicit_look_accent_ink
                        || !hex_contrast_ok(
                            &look.accent_ink,
                            &look.accent,
                            look.contrast_min.min(4.5),
                        )
                    {
                        look.accent_ink = readable_accent_ink(&look.accent);
                    }
                }
                Some("light") => {
                    polarity = "light".to_owned();
                    look.polarity = "light".to_owned();
                    look.ground = start.look.ground.clone();
                    look.surface = start.look.surface.clone();
                    look.surface_alt = start.look.surface_alt.clone();
                    look.ink = start.look.ink.clone();
                    look.ink_muted = start.look.ink_muted.clone();
                    look.border = start.look.border.clone();
                    if (!explicit_look_accent && brand.accent.is_none())
                        || !hex_contrast_ok(&look.accent, &look.ground, look.contrast_min.min(4.5))
                    {
                        look.accent = start.look.accent.clone();
                    }
                    if !explicit_look_accent_ink
                        || !hex_contrast_ok(
                            &look.accent_ink,
                            &look.accent,
                            look.contrast_min.min(4.5),
                        )
                    {
                        look.accent_ink = readable_accent_ink(&look.accent);
                    }
                }
                _ => {}
            }
            if lower.contains("hero only dark") || lower.contains("dark hero") {
                web.band_polarity = "hero-only-dark".to_owned();
            } else if lower.contains("alternating") {
                web.band_polarity = "alternating".to_owned();
            }
            if lower.contains("no header") {
                web.header_behaviour = "none".to_owned();
                ui.navigation = "none".to_owned();
            } else if lower.contains("sticky header") {
                web.header_behaviour = "sticky".to_owned();
            }
            if lower.contains("no footer") {
                web.footer_layout = "none".to_owned();
            }
            if lower.contains("compact") {
                ui.density = "compact".to_owned();
                web.section_rhythm = "tight".to_owned();
            } else if lower.contains("spacious") {
                ui.density = "spacious".to_owned();
                web.section_rhythm = "spacious".to_owned();
            }
            if lower.contains("zero js") || lower.contains("no javascript") {
                web.script_budget = "zero-js".to_owned();
            }
            if lower.contains("multi-column") || lower.contains("multi column") {
                web.section_flow = "multi-column".to_owned();
            } else if lower.contains("bento") {
                web.section_flow = "bento-grid".to_owned();
            }
            if let Some(px) = extract_px_width(&lower)
                && px >= 320
            {
                web.content_width_px = px;
            }
        }

        // Keep dark_* tokens synchronized with the resolved dark palette when polarity is dark.
        if polarity == "dark" {
            look.dark_ground = look.ground.clone();
            look.dark_surface = look.surface.clone();
            look.dark_surface_alt = look.surface_alt.clone();
            look.dark_ink = look.ink.clone();
            look.dark_ink_muted = look.ink_muted.clone();
            look.dark_border = look.border.clone();
            look.dark_accent = look.accent.clone();
            look.dark_accent_ink = look.accent_ink.clone();
        }

        let description_name = {
            let mut names: BTreeSet<&str> = entries.values().map(|e| e.resolved.as_str()).collect();
            names.retain(|n| !n.is_empty());
            if names.is_empty() {
                NEUTRAL_DESCRIPTION.to_owned()
            } else {
                names.into_iter().collect::<Vec<_>>().join("+")
            }
        };

        ResolvedWebStyle {
            description_name,
            brand,
            content_width_px: web.content_width_px,
            contrast_min: look.contrast_min,
            polarity,
            ground: look.ground.clone(),
            ink: look.ink.clone(),
            accent: look.accent.clone(),
            look,
            web,
            ui,
            motion,
            journey,
            image,
            graphic,
            tone: tone_guidance,
            person_words: person_list,
            used_fields: used,
            not_followed,
        }
    }
}

fn is_safe_css_value(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '{' | '}' | ';'))
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !lower.contains("</style") && !lower.contains("expression(") && !lower.contains("url(")
}

fn hex_contrast_ok(a_hex: &str, b_hex: &str, min_ratio: f64) -> bool {
    let (Ok(a), Ok(b)) = (Rgba::parse(a_hex), Rgba::parse(b_hex)) else {
        return false;
    };
    let to_arr = |c: Rgba| {
        [
            f64::from(c.r) / 255.0,
            f64::from(c.g) / 255.0,
            f64::from(c.b) / 255.0,
        ]
    };
    vary::contrast(to_arr(a), to_arr(b)) >= min_ratio
}

fn readable_accent_ink(accent_hex: &str) -> String {
    if let Ok(rgb) = Rgba::parse(accent_hex) {
        let arr = [
            f64::from(rgb.r) / 255.0,
            f64::from(rgb.g) / 255.0,
            f64::from(rgb.b) / 255.0,
        ];
        vary::hex(vary::readable_on(arr))
    } else {
        "#ffffff".to_owned()
    }
}

fn detect_polarity_override(lower: &str) -> Option<&'static str> {
    if lower.contains("dark mode")
        || lower.contains("dark ground")
        || lower.contains("keep it dark")
    {
        return Some("dark");
    }
    if lower.contains("light mode")
        || lower.contains("light ground")
        || lower.contains("keep it light")
    {
        return Some("light");
    }
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let is_negated = |idx: usize| -> bool {
        idx > 0
            && matches!(
                words[idx - 1],
                "no" | "not" | "avoid" | "without" | "never" | "skip"
            )
    };
    let dark_pos = words
        .iter()
        .enumerate()
        .any(|(i, &w)| w == "dark" && !is_negated(i));
    let light_pos = words
        .iter()
        .enumerate()
        .any(|(i, &w)| w == "light" && !is_negated(i));
    match (dark_pos, light_pos) {
        (true, false) => Some("dark"),
        (false, true) => Some("light"),
        _ => None,
    }
}

fn extract_px_width(lower: &str) -> Option<u32> {
    for tok in lower.split_whitespace() {
        let cleaned = tok.trim_end_matches([',', '.', ';']);
        if let Some(num) = cleaned.strip_suffix("px")
            && let Ok(v) = num.parse::<u32>()
        {
            return Some(v);
        }
    }
    None
}
