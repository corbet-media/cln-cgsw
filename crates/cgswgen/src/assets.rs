//! Embedded `cgsw` catalogue, field vocabulary, contacts declaration, and platform assets
//! so `cgsw run` and `cgsw-catalogue` work identically from any sandboxed working directory.

use std::collections::BTreeMap;

use cgs::{Refusal, Result};
use cgswpages::model::{Catalogue, Contacts, Field, Section, SectionDecl};

pub const FIELDS_TOML: &str = include_str!("../../../fields.toml");
pub const CONTACTS_YAML: &str = include_str!(concat!(env!("OUT_DIR"), "/contacts.yaml"));
pub const PLATFORM_PAGE_HTML: &str = include_str!("../../../platform/page.html");
pub const PLATFORM_PAGE_CSS: &str = include_str!("../../../platform/page.css");
pub const PLATFORM_TWIN_MD: &str = include_str!("../../../platform/twin.md");
pub const PLATFORM_CARD_SVG: &str = include_str!("../../../platform/card.svg");

pub const FONT_LIBERATION_REGULAR: &[u8] =
    include_bytes!("../../../platform/fonts/LiberationSans-Regular.ttf");
pub const FONT_LIBERATION_BOLD: &[u8] =
    include_bytes!("../../../platform/fonts/LiberationSans-Bold.ttf");

/// Embedded default brand mark SVG used when no custom mark is supplied by design/inputs.
pub const DEFAULT_MARK_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64"><rect x="4" y="4" width="56" height="56" rx="12" fill="none" stroke="currentColor" stroke-width="5"/><circle cx="32" cy="32" r="12" fill="currentColor"/></svg>"#;

/// Embedded default contact channel icon SVG used when no design icon file is present.
pub const DEFAULT_CONTACT_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="12" cy="12" r="2.5" fill="currentColor"/></svg>"#;

macro_rules! cat_section {
    ($kind:literal, $short:literal, $dir:literal) => {
        (
            concat!($kind, ".", $short),
            include_str!(concat!("../../../catalogue/", $dir, "/section.toml")),
            include_str!(concat!("../../../catalogue/", $dir, "/page.html")),
            include_str!(concat!("../../../catalogue/", $dir, "/section.css")),
        )
    };
}

const RAW_SECTIONS: &[(&str, &str, &str, &str)] = &[
    cat_section!("does", "cards", "does/cards"),
    cat_section!("does", "paragraph", "does/paragraph"),
    cat_section!("does", "points", "does/points"),
    cat_section!("footer", "full", "footer/full"),
    cat_section!("footer", "slim", "footer/slim"),
    cat_section!("header", "banner", "header/banner"),
    cat_section!("header", "minimal", "header/minimal"),
    cat_section!("header", "split", "header/split"),
    cat_section!("header", "statement", "header/statement"),
    cat_section!("nav", "bar", "nav/bar"),
    cat_section!("nav", "plain", "nav/plain"),
    cat_section!("where", "badges", "where/badges"),
    cat_section!("where", "family", "where/family"),
    cat_section!("where", "links", "where/links"),
    cat_section!("who", "card", "who/card"),
    cat_section!("who", "icons", "who/icons"),
    cat_section!("who", "line", "who/line"),
    cat_section!("why", "beforeafter", "why/beforeafter"),
    cat_section!("why", "problem", "why/problem"),
    cat_section!("why", "reasons", "why/reasons"),
];

pub fn embedded_catalogue() -> Result<Catalogue> {
    let fields: BTreeMap<String, Field> = toml::from_str(FIELDS_TOML)
        .map_err(|e| Refusal::unavailable(format!("invalid embedded fields.toml: {e}")))?;
    let contacts: Contacts = serde_saphyr::from_str(CONTACTS_YAML)
        .map_err(|e| Refusal::unavailable(format!("invalid embedded contacts.yaml: {e}")))?;
    let mut sections = BTreeMap::new();
    for &(name, decl_toml, template, css) in RAW_SECTIONS {
        let decl: SectionDecl = toml::from_str(decl_toml)
            .map_err(|e| Refusal::unavailable(format!("invalid embedded {name}: {e}")))?;
        sections.insert(
            name.to_owned(),
            Section {
                name: name.to_owned(),
                decl,
                template: template.to_owned(),
                css: css.to_owned(),
            },
        );
    }
    Ok(Catalogue {
        fields,
        sections,
        skeleton: PLATFORM_PAGE_HTML.to_owned(),
        twin: PLATFORM_TWIN_MD.to_owned(),
        card_svg: PLATFORM_CARD_SVG.to_owned(),
        fonts: vec![
            FONT_LIBERATION_REGULAR.to_vec(),
            FONT_LIBERATION_BOLD.to_vec(),
        ],
        platform_css: PLATFORM_PAGE_CSS.to_owned(),
        contacts,
    })
}

pub fn catalogue_section_names() -> std::collections::BTreeSet<String> {
    RAW_SECTIONS.iter().map(|(n, ..)| (*n).to_owned()).collect()
}
