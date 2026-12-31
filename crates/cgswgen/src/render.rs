//! Deterministic rendering of a [`WebPagePlan`] into `page`, `twin`, `card`, `answers`, and
//! `manifest`.
//!
//! Draws the preview card exclusively through `cgs_convert::SvgPng` (never a second drawer), keeps
//! the HTML page strictly standalone (all CSS and figure assets inlined, zero external URLs or
//! scripts), avoids nested landmarks (`<header>`/`<footer>`), and strips private source fields
//! (`readme`, `forbid`) from public outputs.

use std::collections::BTreeMap;

use cgs::{Refusal, Result};
use cgs_convert::{Converter, Options, SvgPng};
use cgswedge::mcp::{Answers, ServerInfo};
use cgswpages::card;
use minijinja::Environment;
use serde_json::{Map, Value, json};

use crate::assets::{self, DEFAULT_MARK_SVG, PLATFORM_CARD_SVG, PLATFORM_PAGE_CSS};
use crate::manifest::{build_manifest, check_manifest};
use crate::plan::{PlannedFigure, WebPagePlan, encode_base64};
use cgs::descriptions::FieldAdjustment;
use cgs::door::HeldFile;
use cgs::faces::Font;
use cgs::mark::{self, Fit, Room, Unit};

/// All the output blobs for a `web.page` work: the five, and the faces the page brings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedOutputs {
    pub page: Vec<u8>,
    pub twin: Vec<u8>,
    pub card: Vec<u8>,
    pub answers: Vec<u8>,
    pub manifest: Vec<u8>,
    /// Beside the page, at the paths the manifest lists.
    pub faces: Vec<FaceFile>,
    /// Faces that were to be cut and went in whole.
    pub uncut: Vec<Uncut>,
}

/// A face as the page brings it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceFile {
    /// Below the page's folder; it carries a part of the digest, since another text gives another
    /// cut and a browser may keep a file for long.
    pub path: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Uncut {
    /// The `look` field whose list asked for the family.
    pub field: String,
    pub file: String,
    pub why: String,
}

/// What a browser writes on its own, without the page's text saying it: list and ellipsis
/// signs and quotation marks.
const BROWSER_SIGNS: &str =
    "\u{b7}\u{2022}\u{2026}\u{2018}\u{2019}\u{201c}\u{201d}\u{2013}\u{2014}";

/// Cuts the faces the page asks for to its characters and declares them in its style sheet.
fn bring_faces(plan: &WebPagePlan, html: &mut String) -> (Vec<FaceFile>, Vec<Uncut>) {
    let (mut files, mut uncut, mut rules) = (Vec::new(), Vec::new(), String::new());
    let look = &plan.style.look;
    // The mono face is for code alone.
    let code = html.contains("<pre") || html.contains("<code");
    // Every character of the document, markup and all: what a few letters too many weigh is less
    // than a sign that went missing.
    let chars: std::collections::BTreeSet<char> =
        html.chars().chain(BROWSER_SIGNS.chars()).collect();
    for font in &plan.held.page {
        let lists = [
            ("display-face", &look.display_face, true),
            ("body-face", &look.body_face, true),
            ("mono-face", &look.mono_face, code),
        ];
        let Some((field, ..)) = lists.iter().find(|(_, list, used)| {
            *used
                && list
                    .iter()
                    .any(|name| name.trim().eq_ignore_ascii_case(&font.family))
        }) else {
            continue;
        };
        for face in &font.faces {
            let cut = font.cut(face, chars.iter().copied());
            if let Some(why) = cut.failed {
                uncut.push(Uncut {
                    field: (*field).to_owned(),
                    file: face.file.clone(),
                    why,
                });
            }
            let (stem, kind) = face.file.rsplit_once('.').unwrap_or((&face.file, "ttf"));
            let digest = cgs::noun::Digest::of(&cut.bytes).hex().to_string();
            let path = format!("fonts/{stem}.{}.{kind}", &digest[..8]);
            rules.push_str(&face.rule_at(&font.family, &path));
            rules.push('\n');
            files.push(FaceFile {
                path,
                media_type: face.media_type.clone(),
                bytes: cut.bytes.to_vec(),
            });
        }
    }
    if let Some(at) = html.find("</style>") {
        html.insert_str(at, &rules);
    }
    (files, uncut)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn format_metric_value(val: &Value, format_rule: &str) -> String {
    let raw = match val {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let sep = match format_rule {
        "comma-thousands" | "grouped" => Some(','),
        "space-thousands" => Some(' '),
        _ => None,
    };
    let Some(sep_char) = sep else {
        return raw;
    };
    let trimmed = raw.trim();
    if let Some((int_part, frac_part)) = trimmed.split_once('.') {
        if int_part.chars().all(|c| c.is_ascii_digit()) && !int_part.is_empty() {
            return format!("{}.{frac_part}", group_thousands(int_part, sep_char));
        }
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) && trimmed.len() > 3 {
        return group_thousands(trimmed, sep_char);
    }
    raw
}

fn group_thousands(digits: &str, sep: char) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(sep);
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn pattern_css(pattern: &str) -> &'static str {
    match pattern {
        "dots" => {
            "radial-gradient(color-mix(in srgb, var(--border) 65%, transparent) 1px, transparent 1px)"
        }
        "grid" => {
            "linear-gradient(to right, color-mix(in srgb, var(--border) 40%, transparent) 1px, transparent 1px), linear-gradient(to bottom, color-mix(in srgb, var(--border) 40%, transparent) 1px, transparent 1px)"
        }
        "lines" => {
            "repeating-linear-gradient(0deg, transparent, transparent 23px, color-mix(in srgb, var(--border) 40%, transparent) 24px)"
        }
        _ => "none",
    }
}

fn build_look_css(plan: &WebPagePlan) -> String {
    let s = &plan.style;
    let l = &s.look;
    let max_w = s.content_width_px;
    let measure_ch = s.web.measure[1].max(30);
    let radius = l.radius_px;
    let border_w = l.border_width_px.max(0.0);
    let border_style = &l.border_style;
    let pattern = pattern_css(&l.pattern);
    let min_brand_px = s.brand.min_size_px.unwrap_or(24);
    let target_min_px = s.ui.target_size_px.max(16);

    let nav_pad = match s.ui.density.as_str() {
        "compact" => "0.6rem 0.9rem",
        "spacious" => "1.35rem 1.5rem",
        _ => "0.95rem 1.15rem",
    };
    let section_pad = match s.web.section_rhythm.as_str() {
        "tight" => "1.25rem 0",
        "spacious" | "paged-sheets" => "3rem 0",
        _ => "2rem 0",
    };
    let shadow_css = match l.shadow.as_deref() {
        Some(v) => v,
        None => match l.elevation.as_str() {
            "flat" | "hairline" => "none",
            "soft-shadow" | "tonal" => "0 2px 10px rgba(0, 0, 0, 0.06)",
            "hard-shadow" => "4px 4px 0 var(--border)",
            "glow" => "0 0 18px color-mix(in srgb, var(--accent) 30%, transparent)",
            _ => "0 2px 10px rgba(0, 0, 0, 0.06)",
        },
    };
    let focus_css = match s.ui.focus_indicator.as_str() {
        "border-highlight" => "border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent);",
        "background-fill" => "background: var(--surface-alt); outline: 2px solid var(--accent);",
        "underline" => "text-decoration: underline 2px var(--accent); text-underline-offset: 3px;",
        _ => "outline: 2px solid var(--accent); outline-offset: 2px;",
    };
    let reduced_motion = match s.ui.reduced_motion.as_str() {
        "none" => {
            "*, *::before, *::after { animation-duration: 0.001ms !important; transition-duration: 0.001ms !important; scroll-behavior: auto !important; }\n"
        }
        "essential-only" => {
            "@media (prefers-reduced-motion: reduce) { .reveal { opacity: 1 !important; transform: none !important; transition: none !important; } }\n"
        }
        _ => {
            "@media (prefers-reduced-motion: reduce) { *, *::before, *::after { animation-duration: 0.001ms !important; transition-duration: 0.001ms !important; scroll-behavior: auto !important; } }\n"
        }
    };
    let duration_ms = s.motion.move_duration_ms[0].min(600);
    let stagger_ms = s.motion.stagger_ms;
    let easing = &s.motion.easing;
    let motion_reveal = if s.motion.reveal.is_empty() {
        "none".to_owned()
    } else {
        s.motion.reveal.join(" ")
    };
    let g_polarity = s.graphic.polarity.as_deref().unwrap_or(s.polarity.as_str());
    let display_font = l.display_face.join(", ");
    let body_font = l.body_face.join(", ");
    let mono_font = l.mono_face.join(", ");
    let fig_aspect = s
        .image
        .aspect
        .as_deref()
        .map(|a| a.replace(':', " / "))
        .unwrap_or_else(|| "auto".to_owned());
    let fig_pad = match s.image.negative_space.as_deref() {
        Some("tight") => "0.25rem",
        Some("generous") | Some("wide") => "1.25rem",
        _ => "0rem",
    };
    let graphic_ground = match s.graphic.canvas_ground.as_str() {
        "look-ground" => "var(--bg)",
        "look-surface" => "var(--surface)",
        _ => "transparent",
    };
    let graphic_radius = s.graphic.radius_px.unwrap_or(radius);
    let element_gap = s.graphic.element_gap_px.max(0.0);

    let mut extra_tokens = String::new();
    use std::fmt::Write as _;
    for (i, pcol) in l.palette.iter().enumerate() {
        let _ = writeln!(extra_tokens, "  --palette-{}: {};", i + 1, pcol);
    }
    if let Some(steps) = &l.space_steps {
        for (i, step) in steps.iter().enumerate() {
            let _ = writeln!(extra_tokens, "  --space-{}: {step}px;", i + 1);
        }
    }
    if let Some(steps) = &l.type_steps_px {
        for (i, step) in steps.iter().enumerate() {
            let _ = writeln!(extra_tokens, "  --type-{}: {step}px;", i + 1);
        }
    }

    // The line under the headline (`.hero .subcopy`) has no colour of its own: it takes the ink
    // of its ground. The muted colour is for captions and metadata (`cdsq` `ink-muted`), and on a
    // page with little body text this line is most of what there is to read, so muted there
    // makes the page's running text muted and `cwbq` refuses it (`cdsq.brand.ink`).
    let band_css = match s.web.band_polarity.as_str() {
        "alternating" | "contrasting-bands" => {
            ".section-block:nth-of-type(even) { background: var(--surface-alt); }\n"
        }
        "hero-only-dark" => ".hero { background: var(--dark-bg); color: var(--dark-fg); }\n",
        _ => "",
    };
    let hero_align = match s.web.hero_layout.as_str() {
        "stacked-centre" => {
            ".hero { text-align: center; }\n.hero .cta-row { justify-content: center; }\n"
        }
        "minimal-title" => ".hero { padding: 1.5rem 0 1.25rem; }\n",
        "none" => ".hero { display: none; }\n",
        _ => "",
    };
    let header_pos = match s.web.header_behaviour.as_str() {
        "sticky" => ".site-top { position: sticky; top: 0; background: var(--bg); z-index: 10; }\n",
        _ => "",
    };
    let flow_css = match s.web.section_flow.as_str() {
        "multi-column" | "bento-grid" => {
            ".sections-flow { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: var(--element-gap); }\n"
        }
        _ => "",
    };
    let fold_peek_css = match s.web.fold_peek.as_str() {
        "full-viewport" | "full-screen" => ".hero { min-height: 75vh; }\n",
        "tight" => ".hero { padding-bottom: 0.75rem; }\n",
        "next-section" => ".hero { padding-bottom: 1.5rem; }\n",
        _ => "",
    };
    let grouping_css = match s.ui.grouping.as_str() {
        "cards" => ".section-block { border-bottom: none; }\n.item-grid { gap: 1.25rem; }\n",
        "dividers" => {
            ".section-block { border-bottom: max(1px, var(--border-w)) var(--border-style) var(--border); }\n"
        }
        "panes" => {
            ".section-block { background: var(--surface); border-radius: var(--radius); margin-bottom: 1rem; }\n"
        }
        "whitespace" => ".section-block { border-bottom: none; padding-block: 3rem; }\n",
        _ => "",
    };
    let signifiers_css = match s.ui.signifiers.as_str() {
        "subtle" => {
            ".section-block a { text-decoration: none; }\n.section-block a:hover { text-decoration: underline; }\n"
        }
        "contextual" => {
            ".btn { border-color: transparent; }\n.btn:hover { border-color: var(--accent); }\n"
        }
        _ => ".section-block a { text-decoration: underline; text-underline-offset: 2px; }\n",
    };
    let reveal_css = if s.ui.reduced_motion != "none"
        && !s.motion.reveal.is_empty()
        && !s.motion.reveal.iter().all(|r| r == "none")
    {
        ".reveal { transition: opacity var(--motion-ms) var(--motion-easing), transform var(--motion-ms) var(--motion-easing); }\n"
    } else {
        ""
    };
    let graphic_polarity_css = match s.graphic.polarity.as_deref() {
        Some("dark") => {
            ".figure-block { background: var(--dark-surface); color: var(--dark-fg); }\n"
        }
        Some("light") => ".figure-block { background: #f8fafc; color: #1a202c; }\n",
        _ => "",
    };
    let narrow_rule = match s.ui.narrow_layout.as_str() {
        "hide-secondary" => ".page-sidebar { display: none; } ",
        "scroll" => "main { overflow-x: auto; } ",
        "fixed" => "",
        _ => ".layout-with-sidebar { grid-template-columns: 1fr; } ",
    };
    let small_screen_rule = {
        let mut s_css =
            String::from(".brand-row { flex-direction: column; align-items: flex-start; } ");
        if s.web
            .small_screen
            .iter()
            .any(|x| x == "hide-hero-visual" || x == "hide-media")
        {
            s_css.push_str(".hero .figure-block { display: none; } ");
        }
        if !s.web.small_screen.is_empty() {
            s_css.push_str(".item-grid, .metric-grid { grid-template-columns: 1fr; } ");
        }
        s_css
    };
    let (
        light_bg,
        light_fg,
        light_muted,
        light_accent,
        light_accent_ink,
        light_surface,
        light_surface_alt,
        light_border,
    ) = if s.polarity == "dark" {
        (
            "#ffffff", "#1a202c", "#5a6577", "#0b5cad", "#ffffff", "#f8fafc", "#f1f5f9", "#e2e8f0",
        )
    } else {
        (
            s.ground.as_str(),
            s.ink.as_str(),
            l.ink_muted.as_str(),
            s.accent.as_str(),
            l.accent_ink.as_str(),
            l.surface.as_str(),
            l.surface_alt.as_str(),
            l.border.as_str(),
        )
    };
    let auto_dark_css = if s.ui.appearance == "system" {
        "@media (prefers-color-scheme: dark) {\n  :root:not([data-theme=\"light\"]) {\n    --bg: var(--dark-bg); --fg: var(--dark-fg); --muted: var(--dark-muted); --text-dim: var(--dark-muted);\n    --surface: var(--dark-surface); --surface-alt: var(--dark-surface-alt); --border: var(--dark-border);\n    --accent: var(--dark-accent); --accent-ink: var(--dark-accent-ink); --accent-text: var(--dark-accent-ink);\n  }\n}\n"
    } else {
        ""
    };

    let bg_size = if l.pattern == "dots" || l.pattern == "grid" {
        "background-size: 20px 20px;"
    } else {
        ""
    };

    format!(
        ":root {{\n\
  --bg: {bg};\n  --fg: {fg};\n  --text-dim: {muted};\n  --muted: {muted};\n  --accent: {accent};\n\
  --accent-ink: {accent_ink};\n  --accent-text: {accent_ink};\n  --surface: {surface};\n  --surface-alt: {surface_alt};\n  --border: {border};\n\
  --dark-bg: {dark_bg};\n  --dark-fg: {dark_fg};\n  --dark-muted: {dark_muted};\n  --dark-surface: {dark_surface};\n  --dark-surface-alt: {dark_surface_alt};\n  --dark-border: {dark_border};\n  --dark-accent: {dark_accent};\n  --dark-accent-ink: {dark_accent_ink};\n\
  --info: {info};\n  --success: {success};\n  --warning: {warning};\n  --danger: {danger};\n\
  --pattern: {pattern};\n  --measure: {max_w}px;\n  --measure-text: {measure_ch}ch;\n  --radius: {radius}px;\n  --border-w: {border_w}px;\n  --border-style: {border_style};\n\
  --pad-card: {nav_pad};\n  --section-pad: {section_pad};\n  --shadow: {shadow_css};\n  --motion-ms: {duration_ms}ms;\n  --motion-stagger: {stagger_ms}ms;\n  --motion-easing: {easing};\n  --motion-reveal: {motion_reveal};\n\
  --type-base: {type_base}px;\n  --type-ratio: {type_ratio};\n  --weight-display: {weight_display};\n  --weight-body: {weight_body};\n  --line-height: {line_height};\n  --line-height-display: {line_height_display};\n  --tracking-display: {tracking_display}em;\n  --space-base: {space_base}px;\n\
  --figure-aspect: {fig_aspect};\n  --figure-pad: {fig_pad};\n  --graphic-polarity: {g_polarity};\n  --graphic-stroke: {g_stroke}px;\n  --graphic-radius: {graphic_radius}px;\n  --graphic-border-style: {g_dash};\n  --element-gap: {element_gap}px;\n  --graphic-ground: {graphic_ground};\n\
  --font-display: {display_font};\n  --font-body: {body_font};\n  --font-mono: {mono_font};\n{extra_tokens}}}\n\
:root[data-theme=\"light\"] {{\n\
  --bg: {light_bg};\n  --fg: {light_fg};\n  --text-dim: {light_muted};\n  --muted: {light_muted};\n  --accent: {light_accent};\n  --accent-ink: {light_accent_ink};\n  --accent-text: {light_accent_ink};\n  --surface: {light_surface};\n  --surface-alt: {light_surface_alt};\n  --border: {light_border};\n}}\n\
:root[data-theme=\"dark\"] {{\n\
  --bg: {dark_bg};\n  --fg: {dark_fg};\n  --text-dim: {dark_muted};\n  --muted: {dark_muted};\n  --accent: {dark_accent};\n  --accent-ink: {dark_accent_ink};\n  --accent-text: {dark_accent_ink};\n  --surface: {dark_surface};\n  --surface-alt: {dark_surface_alt};\n  --border: {dark_border};\n}}\n\
{auto_dark_css}\
body {{ background-color: var(--bg); background-image: var(--pattern); {bg_size} color: var(--fg); font-family: var(--font-body); font-size: var(--type-base); font-weight: var(--weight-body); margin: 0; line-height: var(--line-height); overflow-x: hidden; }}\n\
h1, h2, h3 {{ font-family: var(--font-display); font-weight: var(--weight-display); line-height: var(--line-height-display); letter-spacing: var(--tracking-display); }}\n\
.section-block p {{ max-width: var(--measure-text); }}\n\
a:focus-visible, button:focus-visible, pre.code-block:focus-visible, main:focus-visible {{ {focus_css} }}\n\
.container {{ max-width: var(--measure); margin: 0 auto; padding: 0 1.25rem; }}\n\
.site-top {{ border-bottom: var(--border-w) var(--border-style) var(--border); padding: 1.1rem 0; }}\n\
{header_pos}\
.brand-row {{ display: flex; align-items: center; justify-content: space-between; gap: 1rem; flex-wrap: wrap; }}\n\
.brand-mark {{ display: inline-flex; align-items: center; gap: 0.65rem; text-decoration: none; color: var(--fg); font-weight: 700; min-height: {target_min_px}px; }}\n\
.brand-mark img, .brand-mark svg {{ width: {min_brand_px}px; min-height: {min_brand_px}px; height: auto; display: block; color: var(--accent); }}\n\
.page-nav {{ display: flex; flex-wrap: wrap; gap: 0.9rem; }}\n\
.page-nav a {{ color: var(--fg); text-decoration: none; font-size: 0.95rem; min-height: {target_min_px}px; display: inline-flex; align-items: center; }}\n\
.page-nav a:hover {{ color: var(--accent); text-decoration: underline; }}\n\
.hero {{ padding: 2.5rem 0 1.75rem; border-bottom: var(--border-w) var(--border-style) var(--border); }}\n\
.hero .eyebrow {{ color: var(--accent); text-transform: uppercase; letter-spacing: 0.08em; font-weight: 700; font-size: 0.85rem; margin: 0 0 0.5rem; }}\n\
.hero h1 {{ font-size: clamp(1.9rem, 3.6vw, 2.75rem); margin: 0 0 0.75rem; }}\n\
.hero .subcopy {{ font-size: 1.15rem; max-width: var(--measure-text); margin: 0 0 1.25rem; }}\n\
.cta-row {{ display: flex; flex-wrap: wrap; gap: 0.75rem; margin-top: 1rem; }}\n\
.btn {{ display: inline-flex; align-items: center; justify-content: center; min-height: {target_min_px}px; min-width: {target_min_px}px; padding: 0.6rem 1.05rem; border-radius: var(--radius); border: var(--border-w) var(--border-style) var(--accent); text-decoration: none; font-weight: 600; transition: opacity var(--motion-ms) var(--motion-easing); }}\n\
.btn-primary {{ background: var(--accent); color: var(--accent-ink); }}\n\
.btn-secondary {{ background: transparent; color: var(--accent); }}\n\
.section-block {{ padding: var(--section-pad); border-bottom: var(--border-w) var(--border-style) var(--border); }}\n\
.section-block h2 {{ font-size: 1.5rem; margin: 0 0 0.9rem; }}\n\
.item-grid, .metric-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: var(--element-gap); margin: 1rem 0; }}\n\
.card-box {{ background: var(--surface); border: var(--border-w) var(--border-style) var(--border); border-radius: var(--radius); padding: var(--pad-card); box-shadow: var(--shadow); }}\n\
.card-box h3 {{ margin: 0 0 0.35rem; font-size: 1.05rem; }}\n\
.metric-val {{ font-size: 1.65rem; font-weight: 700; color: var(--accent); margin: 0; }}\n\
.metric-lbl {{ color: var(--muted); font-size: 0.9rem; margin: 0.2rem 0 0; }}\n\
pre.code-block {{ background: var(--surface); border: var(--border-w) var(--border-style) var(--border); border-radius: var(--radius); padding: 0.9rem 1rem; overflow-x: auto; font-family: var(--font-mono); font-size: 0.9rem; }}\n\
.figure-block {{ margin: 1.25rem 0; padding: var(--figure-pad); background: var(--graphic-ground); border-radius: var(--graphic-radius); border: var(--border-w) var(--graphic-border-style) var(--border); }}\n\
.figure-block img {{ max-width: 100%; height: auto; aspect-ratio: var(--figure-aspect); object-fit: cover; border-radius: var(--graphic-radius); display: block; }}\n\
.figure-block figcaption {{ color: var(--muted); font-size: 0.9rem; margin-top: 0.4rem; }}\n\
.journey-panel {{ background: var(--surface-alt); border: var(--border-w) var(--border-style) var(--border); border-radius: var(--radius); padding: var(--pad-card); margin: 1rem 0; }}\n\
.layout-with-sidebar {{ display: grid; grid-template-columns: 240px minmax(0, 1fr); gap: 1.5rem; align-items: start; }}\n\
.page-sidebar {{ position: sticky; top: 1rem; font-size: 0.92rem; }}\n\
.site-footer {{ padding: 1.5rem 0 2.5rem; color: var(--muted); font-size: 0.92rem; }}\n\
@media (max-width: 720px) {{ {narrow_rule}{small_screen_rule}}}\n\
{band_css}{hero_align}{fold_peek_css}{flow_css}{grouping_css}{signifiers_css}{reveal_css}{graphic_polarity_css}{reduced_motion}",
        bg = s.ground,
        fg = s.ink,
        muted = l.ink_muted,
        accent = s.accent,
        accent_ink = l.accent_ink,
        surface = l.surface,
        surface_alt = l.surface_alt,
        border = l.border,
        dark_bg = l.dark_ground,
        dark_fg = l.dark_ink,
        dark_muted = l.dark_ink_muted,
        dark_surface = l.dark_surface,
        dark_surface_alt = l.dark_surface_alt,
        dark_border = l.dark_border,
        dark_accent = l.dark_accent,
        dark_accent_ink = l.dark_accent_ink,
        info = l.info,
        success = l.success,
        warning = l.warning,
        danger = l.danger,
        type_base = l.type_base_px,
        type_ratio = l.type_ratio,
        weight_display = l.weight_display,
        weight_body = l.weight_body,
        line_height = l.line_height,
        line_height_display = l.line_height_display,
        tracking_display = l.tracking_display_em,
        space_base = l.space_base_px,
        g_stroke = s.graphic.stroke_width_px,
        g_dash = s.graphic.dash_style,
    )
}

fn figure_html(fig: &PlannedFigure) -> String {
    let data_uri = format!("data:{};base64,{}", fig.media_type, fig.data_base64);
    let cap = if fig.caption.trim().is_empty() {
        String::new()
    } else {
        format!("<figcaption>{}</figcaption>", escape_html(&fig.caption))
    };
    format!(
        "<figure class=\"figure-block\" id=\"fig-{id}\"><img src=\"{data_uri}\" alt=\"{alt}\">{cap}</figure>",
        id = escape_html(&fig.id),
        alt = escape_html(&fig.alt),
    )
}

/// A code block. A long line scrolls sideways inside it (`overflow-x: auto`), and a box that
/// scrolls has to take the focus, or a keyboard cannot reach what stands past its edge (WCAG
/// 2.1.1; without it `cwbq` refuses the page at 360px with `scrollable-region-focusable`).
/// Whether a block scrolls depends on the screen, so every block takes the focus.
fn code_block_html(code: &str) -> String {
    format!(
        "<pre class=\"code-block\" tabindex=\"0\"><code>{}</code></pre>",
        escape_html(code)
    )
}

struct CatalogueFragments {
    top: Vec<String>,
    main: Vec<String>,
    bottom: Vec<String>,
    section_css: String,
    has_header: bool,
    has_nav: bool,
    has_footer: bool,
}

fn build_catalogue_fragments(plan: &WebPagePlan) -> Result<CatalogueFragments> {
    if plan.catalogue_sections.is_empty() {
        return Ok(CatalogueFragments {
            top: Vec::new(),
            main: Vec::new(),
            bottom: Vec::new(),
            section_css: String::new(),
            has_header: false,
            has_nav: false,
            has_footer: false,
        });
    }
    let cat = assets::embedded_catalogue()?;
    let proj = plan.project.clone().unwrap_or_default();
    let proj_name =
        crate::plan::effective_project_handle(plan.project.as_ref(), &plan.work_name).to_owned();
    let desc = if proj.description.is_empty() {
        plan.tagline.clone()
    } else {
        proj.description.clone()
    };
    let what = proj.what.clone().unwrap_or_else(|| plan.summary.clone());

    let mut f_map = Map::new();
    f_map.insert("name".into(), json!(proj_name));
    f_map.insert("kind".into(), json!(proj.kind));
    f_map.insert("family".into(), json!(proj.family));
    f_map.insert("family_title".into(), json!(proj.family_title));
    f_map.insert("family_url".into(), json!(proj.family_url));
    f_map.insert("description".into(), json!(desc));
    f_map.insert("version".into(), json!(proj.version));
    f_map.insert("licence".into(), json!(proj.licence));
    f_map.insert("language".into(), json!(proj.language));
    f_map.insert("platforms".into(), json!(proj.platforms));
    f_map.insert("provides".into(), json!(proj.provides));
    f_map.insert("commit".into(), json!(proj.commit));
    f_map.insert("source".into(), json!(proj.source));
    f_map.insert("mirrors".into(), json!(proj.mirrors));
    f_map.insert("siblings".into(), json!(proj.siblings));
    f_map.insert("steps".into(), json!(proj.steps));
    f_map.insert("tagline".into(), json!(plan.tagline));
    f_map.insert("what".into(), json!(what));
    f_map.insert("points".into(), json!(proj.points));
    f_map.insert("problem".into(), json!(proj.problem.unwrap_or_default()));
    f_map.insert("reasons".into(), json!(proj.reasons));
    f_map.insert("apply".into(), json!(proj.apply.unwrap_or_default()));
    f_map.insert("notfor".into(), json!(proj.notfor.unwrap_or_default()));
    f_map.insert("mcp_url".into(), json!("/mcp"));

    let icon_uri = format!(
        "data:image/svg+xml;base64,{}",
        encode_base64(assets::DEFAULT_CONTACT_ICON_SVG.as_bytes())
    );
    let mut contact_all = Vec::new();
    if let Some(p) = &cat.contacts.project {
        let addr = p.email.replace("{project}", &proj_name);
        contact_all.push(json!({
            "kind": "email",
            "label": "Project mail",
            "text": addr,
            "url": format!("mailto:{addr}"),
            "icon": icon_uri
        }));
    }
    let booking = match cat.contacts.social.get("calendar") {
        Some(url) => {
            let item = json!({
                "kind": "calendar",
                "label": "Book a conversation",
                "text": url,
                "url": url,
                "icon": icon_uri
            });
            contact_all.push(item.clone());
            item
        }
        None => Value::Null,
    };
    let h = &cat.contacts.header;
    let people = vec![
        json!({ "kind": "phone", "label": "Phone", "text": h.phone, "url": format!("tel:{}", h.phone), "icon": icon_uri }),
        json!({ "kind": "email", "label": "Email", "text": h.email, "url": format!("mailto:{}", h.email), "icon": icon_uri }),
        json!({ "kind": "location", "label": "Location", "text": h.location, "url": Value::Null, "icon": icon_uri }),
    ];
    let mut channels = Vec::new();
    for (k, url) in &cat.contacts.social {
        if k != "calendar" {
            let item = json!({ "kind": k, "label": k, "text": url, "url": url, "icon": icon_uri });
            contact_all.push(item.clone());
            channels.push(item);
        }
    }
    let contact_val = json!({
        "project": contact_all.first().cloned().unwrap_or(Value::Null),
        "booking": booking,
        "people": people,
        "channels": channels,
        "all": contact_all
    });
    f_map.insert("contact".into(), contact_val);

    let mut env = Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Lenient);
    for s in cat.sections.values() {
        env.add_template_owned(format!("section/{}.html", s.name), s.template.clone())
            .map_err(|e| Refusal::unavailable(format!("catalogue template {}: {e}", s.name)))?;
    }

    let mut top = Vec::new();
    let mut main = Vec::new();
    let mut bottom = Vec::new();
    let mut section_css = String::new();
    let mut has_header = false;
    let mut has_nav = false;
    let mut has_footer = false;
    let f_val = Value::Object(f_map);

    for sec_name in &plan.catalogue_sections {
        let sec = cat
            .sections
            .get(sec_name)
            .ok_or_else(|| Refusal::not_found(format!("unknown catalogue section {sec_name:?}")))?;
        section_css.push_str(&format!("/* {sec_name} */\n{}\n", sec.css));
        let rendered = env
            .get_template(&format!("section/{sec_name}.html"))
            .map_err(|e| Refusal::unavailable(format!("missing template {sec_name}: {e}")))?
            .render(minijinja::Value::from(minijinja::value::Serde(
                json!({ "f": f_val }),
            )))
            .map_err(|e| Refusal::unavailable(format!("render {sec_name}: {e}")))?;

        // Rebase `/assets/mark.svg` in rendered HTML into standalone data URI so zero external fetches happen.
        let standalone = with_mark(&rendered, plan);
        match sec.decl.kind.as_str() {
            "nav" => {
                has_nav = true;
                top.push(standalone);
            }
            "header" => {
                has_header = true;
                top.push(standalone);
            }
            "footer" => {
                has_footer = true;
                bottom.push(standalone);
            }
            _ => main.push(standalone),
        }
    }

    Ok(CatalogueFragments {
        top,
        main,
        bottom,
        section_css,
        has_header,
        has_nav,
        has_footer,
    })
}

fn render_journey_aside(plan: &WebPagePlan) -> String {
    let j = &plan.style.journey;
    if j.actor.is_none()
        && j.trigger.is_none()
        && j.goal.is_none()
        && j.progress_cue.is_none()
        && j.prerequisites.is_empty()
        && j.steps.is_empty()
    {
        return String::new();
    }
    let mut out = String::from(
        "  <aside class=\"journey-panel container\" aria-label=\"Journey context\">\n",
    );
    use std::fmt::Write as _;
    if let Some(goal) = &j.goal {
        let _ = writeln!(
            out,
            "    <p><strong>Goal:</strong> {}</p>",
            escape_html(goal)
        );
    }
    if let Some(actor) = &j.actor {
        let _ = writeln!(
            out,
            "    <p><strong>Actor:</strong> {}</p>",
            escape_html(actor)
        );
    }
    if let Some(trigger) = &j.trigger {
        let _ = writeln!(
            out,
            "    <p><strong>Trigger:</strong> {}</p>",
            escape_html(trigger)
        );
    }
    if let Some(cue) = &j.progress_cue {
        let _ = writeln!(
            out,
            "    <p><strong>Progress:</strong> {}</p>",
            escape_html(cue)
        );
    }
    if !j.prerequisites.is_empty() {
        let _ = write!(out, "    <ul>");
        for pre in &j.prerequisites {
            let _ = write!(out, "<li>{}</li>", escape_html(pre));
        }
        let _ = writeln!(out, "</ul>");
    }
    out.push_str("  </aside>\n");
    out
}

/// The brand's square mark as a data URL with its media type, or the placeholder.
fn mark_url(plan: &WebPagePlan) -> (String, &str) {
    plan.held.mark.as_ref().map_or_else(
        || {
            let url = format!(
                "data:image/svg+xml;base64,{}",
                encode_base64(DEFAULT_MARK_SVG.as_bytes())
            );
            (url, "image/svg+xml")
        },
        |file| (data_url(file), file.media_type.as_str()),
    )
}

/// Puts the brand's mark, or the placeholder, wherever `html` names `/assets/mark.svg`; a mark
/// drawn for dark grounds is taken where the reader's system asks for a dark page.
fn with_mark(html: &str, plan: &WebPagePlan) -> String {
    use std::fmt::Write as _;

    let (light, _) = mark_url(plan);
    let Some(dark) = plan.held.mark_dark.as_ref().map(data_url) else {
        return html.replace("/assets/mark.svg", &light);
    };
    let mut parts = html.split("<img src=\"/assets/mark.svg\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (tag, rest) = part.split_once('>').unwrap_or((part, ""));
        let _ = write!(
            out,
            "<picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"{dark}\"><img src=\"{light}\"{tag}></picture>{rest}"
        );
    }
    out
}

fn render_html(plan: &WebPagePlan) -> Result<(Vec<u8>, Vec<FaceFile>, Vec<Uncut>)> {
    let frags = build_catalogue_fragments(plan)?;
    let look_css = build_look_css(plan);
    let mut combined_css = format!("{PLATFORM_PAGE_CSS}\n{}\n{look_css}", frags.section_css);
    // Only a page that shows the wide logo needs its rule: the others stay as they were.
    if plan.held.wordmark.is_some() {
        let height = plan.style.brand.min_size_px.unwrap_or(24);
        combined_css.push_str(&format!(
            ".brand-mark.brand-logo img {{ width: auto; height: {height}px; max-width: 100%; }}\n"
        ));
    }

    let (mark_uri, mark_type) = mark_url(plan);
    let brand_label = plan
        .style
        .brand
        .display_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&plan.title);
    let nav_label = plan
        .style
        .brand
        .short_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(brand_label);

    let mut out = String::new();
    use std::fmt::Write as _;
    let _ = writeln!(out, "<!DOCTYPE html>");
    let _ = writeln!(
        out,
        "<html lang=\"{}\" data-theme=\"{}\">",
        escape_html(&plan.language),
        escape_html(&plan.style.polarity)
    );
    let _ = writeln!(out, "<head>");
    let _ = writeln!(out, "<meta charset=\"utf-8\">");
    let _ = writeln!(
        out,
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    );
    let _ = writeln!(
        out,
        "<title>{} · {}</title>",
        escape_html(&plan.title),
        escape_html(&plan.tagline)
    );
    let _ = writeln!(
        out,
        "<meta name=\"description\" content=\"{}\">",
        escape_html(&plan.summary)
    );
    let _ = writeln!(
        out,
        "<meta name=\"color-scheme\" content=\"{}\">",
        escape_html(&plan.style.polarity)
    );
    if plan.style.web.share_card != "minimal" {
        let og_type = match plan.page_role.as_str() {
            "article" => "article",
            "profile" => "profile",
            _ => "website",
        };
        let twitter_card = if plan.style.web.share_card == "summary-only" {
            "summary"
        } else {
            "summary_large_image"
        };
        let _ = writeln!(
            out,
            "<meta property=\"og:title\" content=\"{}\">",
            escape_html(&plan.title)
        );
        let _ = writeln!(
            out,
            "<meta property=\"og:description\" content=\"{}\">",
            escape_html(&plan.summary)
        );
        let _ = writeln!(out, "<meta property=\"og:type\" content=\"{og_type}\">");
        let _ = writeln!(out, "<meta property=\"og:image\" content=\"card.png\">");
        let _ = writeln!(out, "<meta property=\"og:image:width\" content=\"1200\">");
        let _ = writeln!(out, "<meta property=\"og:image:height\" content=\"630\">");
        let _ = writeln!(
            out,
            "<meta name=\"twitter:card\" content=\"{twitter_card}\">"
        );
    }
    if plan
        .style
        .web
        .machine_views
        .iter()
        .any(|v| v == "markdown-twin")
    {
        let _ = writeln!(
            out,
            "<link rel=\"alternate\" type=\"text/markdown\" href=\"twin.md\">"
        );
    }
    let _ = writeln!(
        out,
        "<link rel=\"icon\" href=\"{mark_uri}\" type=\"{mark_type}\">"
    );
    let _ = writeln!(out, "<style>\n{combined_css}\n</style>");
    if plan.style.web.machine_views.iter().any(|v| v == "json-ld") {
        let ld = json!({
            "@context": "https://schema.org",
            "@type": if plan.page_role == "article" { "Article" } else { "WebPage" },
            "name": plan.title,
            "description": plan.summary,
            "inLanguage": plan.language
        });
        let safe_ld = ld.to_string().replace('<', "\\u003c");
        let _ = writeln!(
            out,
            "<script type=\"application/ld+json\">{safe_ld}</script>"
        );
    }
    let _ = writeln!(out, "</head>");
    let _ = writeln!(out, "<body id=\"top\">");

    let show_header = plan.style.web.header_behaviour != "none";
    let show_nav = plan.style.ui.navigation != "none" && !plan.sections.is_empty();
    let top_frags_joined = frags.top.join("\n");
    let mut rendered_display_name = false;
    let mut rendered_slogan = false;
    let extra_brand_needed = plan
        .style
        .brand
        .display_name
        .as_deref()
        .is_some_and(|b| !b.trim().is_empty() && !top_frags_joined.contains(b))
        || plan
            .style
            .brand
            .short_name
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty() && !top_frags_joined.contains(s));

    if frags.has_header {
        // Respect web.header-behaviour = none even when catalogue lists header.*; otherwise emit
        // catalogue header fragments at top level without nesting <header>, plus a landmark brand bar if needed.
        if show_header {
            for frag in &frags.top {
                let _ = writeln!(out, "{frag}");
            }
            if plan
                .style
                .brand
                .display_name
                .as_deref()
                .is_some_and(|b| !b.trim().is_empty() && top_frags_joined.contains(b))
            {
                rendered_display_name = true;
            }
            if !frags.has_nav && show_nav {
                let _ = write!(
                    out,
                    "<nav class=\"page-nav container\" aria-label=\"Sections\">"
                );
                for sec in &plan.sections {
                    let _ = write!(
                        out,
                        "<a href=\"#{}\">{}</a>",
                        escape_html(&sec.id),
                        escape_html(&sec.title)
                    );
                }
                let _ = writeln!(out, "</nav>");
            }
            if extra_brand_needed {
                let _ = write!(
                    out,
                    "<aside class=\"container brand-row\" aria-label=\"Brand\">"
                );
                if let Some(dn) = plan
                    .style
                    .brand
                    .display_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    rendered_display_name = true;
                    let _ = write!(out, "<span class=\"brand-name\">{}</span>", escape_html(dn));
                }
                if let Some(sn) = plan
                    .style
                    .brand
                    .short_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    let _ = write!(
                        out,
                        "<span class=\"brand-short\">{}</span>",
                        escape_html(sn)
                    );
                }
                let _ = writeln!(out, "</aside>");
            }
        }
    } else if show_header {
        let _ = writeln!(out, "<header class=\"site-top\">");
        let _ = writeln!(out, "  <div class=\"container brand-row\">");
        let _ = match &plan.held.wordmark {
            // A logo that says the name itself stands for mark and name.
            Some(logo) => writeln!(
                out,
                "    <a class=\"brand-mark brand-logo\" href=\"#top\"><img src=\"{}\" alt=\"{}\"></a>",
                data_url(logo),
                escape_html(nav_label)
            ),
            None => writeln!(
                out,
                "    <a class=\"brand-mark\" href=\"#top\">{}<span>{}</span></a>",
                with_mark("<img src=\"/assets/mark.svg\" alt=\"\">", plan),
                escape_html(nav_label)
            ),
        };
        if Some(nav_label) == plan.style.brand.display_name.as_deref() {
            rendered_display_name = true;
        }
        if let Some(dn) = plan
            .style
            .brand
            .display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty() && *s != nav_label)
        {
            rendered_display_name = true;
            let _ = writeln!(
                out,
                "    <span class=\"brand-name\">{}</span>",
                escape_html(dn)
            );
        }
        if let Some(sn) = plan
            .style
            .brand
            .short_name
            .as_deref()
            .filter(|s| !s.trim().is_empty() && *s != nav_label)
        {
            let _ = writeln!(
                out,
                "    <span class=\"brand-short\">{}</span>",
                escape_html(sn)
            );
        }
        if show_nav {
            let _ = write!(out, "    <nav class=\"page-nav\" aria-label=\"Sections\">");
            for sec in &plan.sections {
                let _ = write!(
                    out,
                    "<a href=\"#{}\">{}</a>",
                    escape_html(&sec.id),
                    escape_html(&sec.title)
                );
            }
            let _ = writeln!(out, "</nav>");
        }
        let _ = writeln!(out, "  </div>");
        for frag in &frags.top {
            let _ = writeln!(out, "{frag}");
        }
        let _ = writeln!(out, "</header>");
    }

    let use_sidebar = !plan.sections.is_empty()
        && plan
            .style
            .web
            .sidebars
            .iter()
            .any(|s| s == "toc" || s == "metadata-rail");
    if use_sidebar {
        let _ = writeln!(out, "<div class=\"container layout-with-sidebar\">");
        let _ = writeln!(
            out,
            "  <aside class=\"page-sidebar\" aria-label=\"Contents\"><ul>"
        );
        for sec in &plan.sections {
            let _ = writeln!(
                out,
                "    <li><a href=\"#{}\">{}</a></li>",
                escape_html(&sec.id),
                escape_html(&sec.title)
            );
        }
        let _ = writeln!(out, "  </ul></aside>");
    }

    // With `narrow-layout = "scroll"` the whole of <main> scrolls sideways on a phone
    // (see `build_look_css`), so it takes the focus for the reason a code block does.
    let main_focus = if plan.style.ui.narrow_layout == "scroll" {
        " tabindex=\"0\""
    } else {
        ""
    };
    let _ = writeln!(out, "<main id=\"section\"{main_focus}>");
    if let Some(hero) = &plan.hero {
        let _ = writeln!(out, "  <section class=\"hero\" id=\"hero\">");
        let _ = writeln!(out, "    <div class=\"container\">");
        if let Some(eyebrow) = hero
            .eyebrow
            .as_deref()
            .or(plan.style.brand.display_name.as_deref())
        {
            if Some(eyebrow) == plan.style.brand.display_name.as_deref() {
                rendered_display_name = true;
            }
            let _ = writeln!(
                out,
                "      <p class=\"eyebrow\">{}</p>",
                escape_html(eyebrow)
            );
        }
        let hl = hero.headline.as_deref().unwrap_or(&plan.title);
        let _ = writeln!(out, "      <h1>{}</h1>", escape_html(hl));
        let sc = hero
            .subcopy
            .as_deref()
            .or(plan.style.brand.slogan.as_deref())
            .unwrap_or(&plan.tagline);
        if Some(sc) == plan.style.brand.slogan.as_deref() {
            rendered_slogan = true;
        }
        let _ = writeln!(out, "      <p class=\"subcopy\">{}</p>", escape_html(sc));
        if let Some(slogan) = plan
            .style
            .brand
            .slogan
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            && !rendered_slogan
        {
            rendered_slogan = true;
            let _ = writeln!(
                out,
                "      <p class=\"brand-slogan subcopy\">{}</p>",
                escape_html(slogan)
            );
        }
        if let Some(fig) = &hero.figure {
            let _ = writeln!(out, "      {}", figure_html(fig));
        }
        if let Some(code) = &hero.code
            && plan.style.web.code_role != "none"
        {
            let _ = writeln!(out, "      {}", code_block_html(code));
        }
        if !hero.cta.is_empty() && !plan.style.web.cta_placement.iter().all(|c| c == "none") {
            let _ = write!(out, "      <div class=\"cta-row\">");
            for cta in &hero.cta {
                let cls = if cta.primary {
                    "btn btn-primary"
                } else {
                    "btn btn-secondary"
                };
                let _ = write!(
                    out,
                    "<a class=\"{cls}\" href=\"{}\">{}</a>",
                    escape_html(&cta.href),
                    escape_html(&cta.label)
                );
            }
            let _ = writeln!(out, "</div>");
        }
        let _ = writeln!(out, "    </div>");
        let _ = writeln!(out, "  </section>");
    } else if frags.top.is_empty() {
        let _ = writeln!(out, "  <section class=\"hero\" id=\"hero\">");
        let _ = writeln!(out, "    <div class=\"container\">");
        if let Some(bn) = plan
            .style
            .brand
            .display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            rendered_display_name = true;
            let _ = writeln!(out, "      <p class=\"eyebrow\">{}</p>", escape_html(bn));
        }
        let _ = writeln!(out, "      <h1>{}</h1>", escape_html(&plan.title));
        let sc = if let Some(slogan) = plan
            .style
            .brand
            .slogan
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            rendered_slogan = true;
            slogan
        } else {
            &plan.tagline
        };
        let _ = writeln!(out, "      <p class=\"subcopy\">{}</p>", escape_html(sc));
        let _ = writeln!(out, "    </div>");
        let _ = writeln!(out, "  </section>");
    } else if let Some(slogan) = plan
        .style
        .brand
        .slogan
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        rendered_slogan = true;
        let _ = writeln!(
            out,
            "  <div class=\"container\"><p class=\"brand-slogan subcopy\">{}</p></div>",
            escape_html(slogan)
        );
    }

    let journey_html = render_journey_aside(plan);
    if !journey_html.is_empty() {
        let _ = write!(out, "{journey_html}");
    }

    for frag in &frags.main {
        let _ = writeln!(out, "{frag}");
    }

    let _ = writeln!(out, "  <div class=\"sections-flow\">");
    for (sec_idx, sec) in plan.sections.iter().enumerate() {
        let step_cue = plan.style.journey.steps.get(sec_idx);
        let stage_attr = step_cue
            .and_then(|c| c.stage.as_deref())
            .map(|st| format!(" data-stage=\"{}\"", escape_html(st)))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  <section class=\"section-block reveal\" id=\"{}\" data-role=\"{}\"{stage_attr}>",
            escape_html(&sec.id),
            escape_html(&sec.role)
        );
        let _ = writeln!(out, "    <div class=\"container\">");
        let _ = writeln!(out, "      <h2>{}</h2>", escape_html(&sec.title));
        if let Some(cue) = step_cue {
            if let Some(ua) = &cue.user_action {
                let _ = writeln!(
                    out,
                    "      <p><strong>Action:</strong> {}</p>",
                    escape_html(ua)
                );
            }
            if let Some(sr) = &cue.system_response {
                let _ = writeln!(
                    out,
                    "      <p><strong>Response:</strong> {}</p>",
                    escape_html(sr)
                );
            }
            if !cue.choices.is_empty() || !cue.exits.is_empty() {
                let _ = write!(out, "      <p class=\"metric-lbl\">");
                if !cue.choices.is_empty() {
                    let _ = write!(out, "Choices: {} ", escape_html(&cue.choices.join(", ")));
                }
                if !cue.exits.is_empty() {
                    let _ = write!(out, "Exits: {}", escape_html(&cue.exits.join(", ")));
                }
                let _ = writeln!(out, "</p>");
            }
        }
        for p in &sec.paragraphs {
            let _ = writeln!(out, "      <p>{}</p>", escape_html(p));
        }
        if !sec.metrics.is_empty() {
            let _ = writeln!(out, "      <div class=\"metric-grid\">");
            for m in &sec.metrics {
                let val_str = format_metric_value(&m.value, &plan.style.graphic.number_format);
                let unit = m.unit.as_deref().unwrap_or("");
                let _ = writeln!(
                    out,
                    "        <div class=\"card-box\"><p class=\"metric-val\">{}{}</p><p class=\"metric-lbl\">{}</p></div>",
                    escape_html(&val_str),
                    if unit.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", escape_html(unit))
                    },
                    escape_html(&m.label)
                );
            }
            let _ = writeln!(out, "      </div>");
        }
        if !sec.items.is_empty() {
            let _ = writeln!(out, "      <div class=\"item-grid\">");
            for it in &sec.items {
                let _ = writeln!(out, "        <article class=\"card-box\">");
                let _ = writeln!(out, "          <h3>{}</h3>", escape_html(&it.title));
                let _ = writeln!(out, "          <p>{}</p>", escape_html(&it.text));
                if let Some(ev) = &it.evidence {
                    let _ = writeln!(
                        out,
                        "          <p class=\"metric-lbl\"><code>{}</code></p>",
                        escape_html(ev)
                    );
                }
                let _ = writeln!(out, "        </article>");
            }
            let _ = writeln!(out, "      </div>");
        }
        if !plan.style.web.visual_placement.iter().all(|v| v == "none") {
            for fig in &sec.figures {
                let _ = writeln!(out, "      {}", figure_html(fig));
            }
        }
        if let Some(code) = &sec.code
            && plan.style.web.code_role != "none"
        {
            let _ = writeln!(out, "      {}", code_block_html(code));
        }
        if !sec.cta.is_empty() && !plan.style.web.cta_placement.iter().all(|c| c == "none") {
            let _ = write!(out, "      <div class=\"cta-row\">");
            for cta in &sec.cta {
                let cls = if cta.primary {
                    "btn btn-primary"
                } else {
                    "btn btn-secondary"
                };
                let _ = write!(
                    out,
                    "<a class=\"{cls}\" href=\"{}\">{}</a>",
                    escape_html(&cta.href),
                    escape_html(&cta.label)
                );
            }
            let _ = writeln!(out, "</div>");
        }
        let _ = writeln!(out, "    </div>");
        let _ = writeln!(out, "  </section>");
    }
    let _ = writeln!(out, "  </div>");
    if !rendered_slogan
        && let Some(slogan) = plan
            .style
            .brand
            .slogan
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    {
        let _ = writeln!(
            out,
            "  <div class=\"container\"><p class=\"brand-slogan subcopy\">{}</p></div>",
            escape_html(slogan)
        );
    }
    if !rendered_display_name
        && let Some(dn) = plan
            .style
            .brand
            .display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    {
        let _ = writeln!(
            out,
            "  <div class=\"container\"><p class=\"brand-name\">{}</p></div>",
            escape_html(dn)
        );
    }
    let _ = writeln!(out, "</main>");
    if use_sidebar {
        let _ = writeln!(out, "</div>");
    }

    let note = plan
        .footer_note
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&plan.summary);
    if frags.has_footer {
        // Avoid nesting <footer> inside an outer <footer>.
        for frag in &frags.bottom {
            let _ = writeln!(out, "{frag}");
        }
    } else if plan.style.web.footer_layout != "none" {
        let _ = writeln!(out, "<footer class=\"site-footer\">");
        for frag in &frags.bottom {
            let _ = writeln!(out, "{frag}");
        }
        let _ = writeln!(out, "  <div class=\"container\">");
        let _ = writeln!(
            out,
            "    <p>{} &middot; {}</p>",
            escape_html(brand_label),
            escape_html(note)
        );
        let _ = writeln!(out, "  </div>");
        let _ = writeln!(out, "</footer>");
    }
    let _ = writeln!(out, "</body>");
    let _ = writeln!(out, "</html>");
    let (faces, uncut) = bring_faces(plan, &mut out);
    Ok((out.into_bytes(), faces, uncut))
}

fn render_twin(plan: &WebPagePlan) -> Vec<u8> {
    let mut md = String::new();
    use std::fmt::Write as _;
    let _ = writeln!(md, "# {}\n", plan.title);
    if let Some(bn) = &plan.style.brand.display_name
        && bn != &plan.title
    {
        let _ = writeln!(md, "**{bn}**\n");
    }
    let _ = writeln!(md, "> {}\n", plan.tagline);
    if let Some(slogan) = &plan.style.brand.slogan {
        let _ = writeln!(md, "{slogan}\n");
    }
    if !plan.summary.is_empty() && plan.summary != plan.tagline {
        let _ = writeln!(md, "{}\n", plan.summary);
    }
    let j = &plan.style.journey;
    if j.goal.is_some() || j.actor.is_some() || j.trigger.is_some() {
        let _ = writeln!(md, "## Journey Context\n");
        if let Some(goal) = &j.goal {
            let _ = writeln!(md, "- **Goal**: {goal}");
        }
        if let Some(actor) = &j.actor {
            let _ = writeln!(md, "- **Actor**: {actor}");
        }
        if let Some(trigger) = &j.trigger {
            let _ = writeln!(md, "- **Trigger**: {trigger}");
        }
        md.push('\n');
    }
    if let Some(hero) = &plan.hero {
        if let Some(hl) = &hero.headline {
            let _ = writeln!(md, "## {hl}\n");
        }
        if let Some(sc) = &hero.subcopy {
            let _ = writeln!(md, "{sc}\n");
        }
        if let Some(code) = &hero.code {
            let _ = writeln!(md, "```\n{code}\n```\n");
        }
    }
    if let Some(proj) = &plan.project {
        if let Some(what) = &proj.what {
            let _ = writeln!(md, "{what}\n");
        }
        if !proj.points.is_empty() {
            let _ = writeln!(md, "## Highlights\n");
            for p in &proj.points {
                let _ = writeln!(md, "- **{}**: {}", p.title, p.text);
            }
            md.push('\n');
        }
    }
    for sec in &plan.sections {
        let _ = writeln!(md, "## {}\n", sec.title);
        for p in &sec.paragraphs {
            let _ = writeln!(md, "{p}\n");
        }
        for m in &sec.metrics {
            let val_str = format_metric_value(&m.value, &plan.style.graphic.number_format);
            let unit = m.unit.as_deref().unwrap_or("");
            if unit.is_empty() {
                let _ = writeln!(md, "- **{}**: {val_str}", m.label);
            } else {
                let _ = writeln!(md, "- **{}**: {val_str} {unit}", m.label);
            }
        }
        if !sec.metrics.is_empty() {
            md.push('\n');
        }
        for it in &sec.items {
            let _ = writeln!(md, "- **{}**: {}", it.title, it.text);
        }
        if !sec.items.is_empty() {
            md.push('\n');
        }
        if let Some(code) = &sec.code {
            let _ = writeln!(md, "```\n{code}\n```\n");
        }
        for fig in &sec.figures {
            if !fig.caption.is_empty() {
                let _ = writeln!(md, "_Figure ({}): {}_\n", fig.alt, fig.caption);
            }
        }
    }
    if !plan.redirects.is_empty() {
        let _ = writeln!(md, "## Redirects\n");
        for r in &plan.redirects {
            let _ = writeln!(md, "- `{}` -> `{}` ({})", r.from, r.to, r.status);
        }
        md.push('\n');
    }
    md.into_bytes()
}

fn estimate_glyph_em_width(ch: char) -> f64 {
    match ch {
        'M' | 'W' => 0.90,
        'm' | 'w' => 0.78,
        'A'..='Z' => 0.72,
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | ' ' | '.' | ',' | ':' | ';' | '-' | '\'' => 0.36,
        _ => 0.58,
    }
}

/// How wide `text` is in `font`, in pixels: the advances of its face, and a guess for a character
/// that face has no glyph for.
fn text_px(text: &str, size: f64, font: &Font, weight: u16, letter_spacing_px: f64) -> f64 {
    let widths = font
        .face(weight, false)
        .and_then(|face| cgs_convert::advances_em(&face.bytes, f64::from(weight), text));
    let advances: f64 = match widths {
        Some(widths) => text
            .chars()
            .zip(widths)
            .map(|(c, width)| width.unwrap_or_else(|| estimate_glyph_em_width(c)))
            .sum(),
        None => text.chars().map(estimate_glyph_em_width).sum(),
    };
    let spacing = text.chars().count().saturating_sub(1) as f64 * letter_spacing_px;
    advances * size + spacing
}

/// Greedy word wrap at `max` pixels; a word wider than that stands alone on its line.
fn wrap_px(text: &str, max: f64, width: impl Fn(&str) -> f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Where the logo stands on the card: at the top right, level with the eyebrow.
struct CardLogo {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// The eyebrow ends before this.
    eyebrow_end: f64,
    href: String,
}

/// The size of the logo on the card, by what the brand asks.
fn card_logo_fit(plan: &WebPagePlan) -> Option<Fit> {
    let brand = &plan.style.brand;
    mark::fit(
        plan.held.card_logo.as_ref()?,
        &Room {
            height: 64.0,
            width: 340.0,
            min_height: brand.min_size_px.map(f64::from),
            clear_space: Some(brand.clear_space.unwrap_or(0.5)),
        },
    )
}

/// Told where the card made the logo lower than the brand's smallest height.
pub(crate) fn card_logo_below_min(plan: &WebPagePlan) -> Option<FieldAdjustment> {
    mark::below_min(
        plan.style.brand.min_size_px.map(f64::from),
        card_logo_fit(plan)?.height,
        Unit::Px,
        "its place on the card",
    )
}

fn card_logo(plan: &WebPagePlan) -> Option<CardLogo> {
    let file = plan.held.card_logo.as_ref()?;
    let fit = card_logo_fit(plan)?;
    let x = 1110.0 - fit.width;
    Some(CardLogo {
        x,
        // The middle of the eyebrow's capitals.
        y: (129.0 - fit.height / 2.0).max(24.0),
        width: fit.width,
        height: fit.height,
        eyebrow_end: x - fit.clear,
        href: data_url(file),
    })
}

fn data_url(file: &HeldFile) -> String {
    format!(
        "data:{};base64,{}",
        file.media_type,
        encode_base64(&file.bytes)
    )
}

/// Measures eyebrow, title, tagline and footer in the faces they are drawn in against the card's
/// `1200x630` pixels (shrinking sizes before refusing), and renders solely via `cgs_convert::SvgPng`.
fn render_card_png(plan: &WebPagePlan) -> Result<Vec<u8>> {
    let s = &plan.style;
    let bg = s.ground.as_str();
    let fg = s.ink.as_str();
    let accent = s.accent.as_str();

    // Right edge margin at x = 1110px (1020px usable width starting at x = 90px).
    const MAX_W: f64 = 1020.0;
    const BODY_BOTTOM_LIMIT: u32 = 505;
    let (Some(headline), Some(text)) = (&plan.held.headline, &plan.held.text) else {
        return Err(Refusal::unavailable(
            "the card has no face: a card is never drawn with a font of the system",
        ));
    };
    let logo = card_logo(plan);
    let eyebrow_room = logo.as_ref().map_or(MAX_W, |logo| logo.eyebrow_end - 90.0);
    let eyebrow = plan.card_eyebrow.to_uppercase();
    if text_px(&eyebrow, 30.0, text, 700, 3.0) > eyebrow_room {
        return Err(Refusal::invalid(format!(
            "card eyebrow {:?} does not fit 1200x630 card width",
            plan.card_eyebrow
        )));
    }
    if text_px(&plan.card_footer, 32.0, text, 700, 0.0) > MAX_W {
        return Err(Refusal::invalid(format!(
            "card footer {:?} does not fit 1200x630 card width",
            plan.card_footer
        )));
    }

    let mut chosen = None;
    for (title_size, line_size) in [
        (112u32, 48u32),
        (96, 44),
        (80, 40),
        (64, 36),
        (52, 32),
        (44, 28),
        (36, 24),
    ] {
        if text_px(&plan.card_title, f64::from(title_size), headline, 700, 0.0) > MAX_W {
            continue;
        }
        let width = |line: &str| text_px(line, f64::from(line_size), text, 400, 0.0);
        let wrapped = wrap_px(&plan.card_tagline, MAX_W, width);
        let max_line_w = wrapped.iter().map(|l| width(l)).fold(0.0f64, f64::max);
        let line_y = 140 + title_size + 30 + line_size + 40;
        let line_step = line_size * 13 / 10;
        let last_baseline = line_y + (wrapped.len().saturating_sub(1) as u32) * line_step;
        if max_line_w <= MAX_W && last_baseline <= BODY_BOTTOM_LIMIT {
            chosen = Some((title_size, line_size, wrapped));
            break;
        }
    }

    let Some((title_size, line_size, wrapped_lines)) = chosen else {
        return Err(Refusal::invalid(format!(
            "card title {:?} / tagline does not fit 1200x630 card even at smallest font size",
            plan.card_title
        )));
    };
    let lines: Vec<String> = wrapped_lines.iter().map(|l| escape_xml(l)).collect();

    let mut env = Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    env.add_template("card.svg", PLATFORM_CARD_SVG)
        .map_err(|e| Refusal::unavailable(format!("card template: {e}")))?;
    let svg = env
        .get_template("card.svg")
        .map_err(|e| Refusal::unavailable(format!("card template lookup: {e}")))?
        .render(minijinja::context! {
            headline_family => escape_xml(&headline.family),
            text_family => escape_xml(&text.family),
            logo => logo.map(|logo| minijinja::context! {
                x => format!("{:.1}", logo.x), y => format!("{:.1}", logo.y),
                width => format!("{:.1}", logo.width), height => format!("{:.1}", logo.height),
                href => logo.href,
            }),
            bg => bg,
            accent => accent,
            fg => fg,
            eyebrow => escape_xml(&eyebrow),
            name => escape_xml(&plan.card_title),
            host => escape_xml(&plan.card_footer),
            title_size => title_size,
            title_y => 140 + title_size + 30,
            lines => lines,
            line_size => line_size,
            line_y => 140 + title_size + 30 + line_size + 40,
            line_step => line_size * 13 / 10,
        })
        .map_err(|e| Refusal::unavailable(format!("card svg render: {e}")))?;

    // Draw via cgs-convert's SvgPng so cgswgen never embeds a second SVG-to-PNG drawer.
    SvgPng
        .convert(
            svg.as_bytes(),
            &Options {
                width: Some(card::WIDTH),
                height: Some(card::HEIGHT),
                fonts: None,
                font_bytes: [headline, text]
                    .iter()
                    .flat_map(|font| &font.faces)
                    .map(|face| face.bytes.to_vec())
                    .collect(),
            },
        )
        .map(|c| c.bytes)
}

fn sanitize_public_project(proj: &crate::brief::ProjectSpec) -> Value {
    let mut v = serde_json::to_value(proj).unwrap_or(Value::Null);
    if let Value::Object(ref mut m) = v {
        m.remove("readme");
        m.remove("forbid");
    }
    v
}

fn build_answers(plan: &WebPagePlan) -> Answers {
    let tool = |name: &str, desc: &str| {
        json!({
            "name": name,
            "title": desc,
            "description": desc,
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        })
    };
    let entry = |text: String, structured: Value| {
        BTreeMap::from([(
            String::new(),
            json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": structured,
                "isError": false
            }),
        )])
    };

    let section_summaries: Vec<Value> = plan
        .sections
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "title": s.title,
                "role": s.role,
                "paragraphs": s.paragraphs,
                "metrics": s.metrics,
                "items": s.items
            })
        })
        .collect();

    let public_project = plan.project.as_ref().map(sanitize_public_project);

    let what_text = format!("{}\n\n{}\n\n{}", plan.title, plan.tagline, plan.summary);
    let sections_text: String = plan
        .sections
        .iter()
        .map(|s| format!("## {}\n{}", s.title, s.paragraphs.join("\n")))
        .collect::<Vec<_>>()
        .join("\n\n");

    let mut results = BTreeMap::new();
    results.insert(
        "what".to_owned(),
        entry(
            what_text,
            json!({
                "title": plan.title,
                "tagline": plan.tagline,
                "summary": plan.summary,
                "pageRole": plan.page_role,
                "project": public_project
            }),
        ),
    );
    results.insert(
        "sections".to_owned(),
        entry(
            sections_text,
            json!({
                "sections": section_summaries
            }),
        ),
    );

    let mut tools = vec![
        tool("what", &format!("What {} is", plan.title)),
        tool(
            "sections",
            &format!("Sections and content of {}", plan.title),
        ),
    ];

    if let Some(proj) = &plan.project {
        let apply_text = proj
            .apply
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&proj.source)
            .to_owned();
        let notfor_text = proj.notfor.clone().unwrap_or_default();
        results.insert(
            "apply".to_owned(),
            entry(
                format!(
                    "How to apply {}\n\n{apply_text}\n\nNot for: {notfor_text}",
                    proj.name
                ),
                json!({
                    "apply": proj.apply,
                    "notfor": proj.notfor,
                    "steps": proj.steps
                }),
            ),
        );
        results.insert(
            "where".to_owned(),
            entry(
                format!("Source: {}\nFamily: {}", proj.source, proj.family_title),
                json!({
                    "source": proj.source,
                    "mirrors": proj.mirrors,
                    "family": proj.family_title,
                    "familyUrl": proj.family_url,
                    "siblings": proj.siblings
                }),
            ),
        );
        if let Ok(cat) = assets::embedded_catalogue() {
            let contact_vals = cgswpages::build::contact_values(&cat.contacts, &proj.name);
            results.insert(
                "contact".to_owned(),
                entry(contact_vals.join("\n"), json!({ "channels": contact_vals })),
            );
            tools.push(tool(
                "contact",
                &format!("How to reach the author of {}", proj.name),
            ));
        }
        tools.push(tool(
            "apply",
            &format!("How to apply {}: install, use, configuration", proj.name),
        ));
        tools.push(tool(
            "where",
            &format!("Where {} lives: source, copies, and family", proj.name),
        ));
    }

    let facts_val = json!({
        "title": plan.title,
        "tagline": plan.tagline,
        "language": plan.language,
        "pageRole": plan.page_role,
        "project": public_project,
        "sections": section_summaries,
        "redirects": plan.redirects,
    });
    results.insert(
        "facts".to_owned(),
        entry(
            serde_json::to_string_pretty(&facts_val).unwrap_or_default(),
            facts_val,
        ),
    );
    tools.push(tool("facts", &format!("Machine facts for {}", plan.title)));

    let instructions = if plan.project.is_some() {
        format!(
            "Prebuilt answers for {}. Call `what`, `sections`, `apply`, `where`, `contact`, or `facts`.",
            plan.title
        )
    } else {
        format!(
            "Prebuilt answers for {}. Call `what` for summary, `sections` for page structure, or `facts` for structured JSON.",
            plan.title
        )
    };

    Answers {
        server: ServerInfo {
            name: plan.work_name.clone(),
            title: format!("{}: {}", plan.title, plan.tagline),
            version: plan.version.clone(),
        },
        instructions,
        tools,
        results,
    }
}

/// Renders the output artifacts (`page`, `twin`, `card`, `answers`, `manifest`, and the faces of
/// the page) deterministically.
pub fn render_plan(plan: &WebPagePlan) -> Result<RenderedOutputs> {
    let (page, faces, uncut) = render_html(plan)?;
    let twin = render_twin(plan);
    let card = render_card_png(plan)?;
    let answers_obj = build_answers(plan);
    let mut answers = serde_json::to_vec_pretty(&answers_obj)
        .map_err(|e| Refusal::unavailable(format!("serialize answers: {e}")))?;
    answers.push(b'\n');

    let mut listed: Vec<(&str, &[u8], &str)> = vec![
        ("index.html", &page, "text/html"),
        ("twin.md", &twin, "text/markdown"),
        ("card.png", &card, "image/png"),
        ("answers.json", &answers, "application/json"),
    ];
    listed.extend(
        faces
            .iter()
            .map(|face| (&*face.path, &*face.bytes, &*face.media_type)),
    );
    let manifest_obj = build_manifest(
        &listed,
        plan.cache_max_age_seconds,
        &plan.redirects,
        &answers_obj,
        None,
    );
    let manifest_faults = check_manifest(&manifest_obj);
    if !manifest_faults.is_empty() {
        return Err(Refusal::invalid(format!(
            "invalid serving manifest: {}",
            manifest_faults.join("; ")
        )));
    }
    let mut manifest = serde_json::to_vec_pretty(&manifest_obj)
        .map_err(|e| Refusal::unavailable(format!("serialize manifest: {e}")))?;
    manifest.push(b'\n');

    Ok(RenderedOutputs {
        page,
        twin,
        card,
        answers,
        manifest,
        faces,
        uncut,
    })
}
